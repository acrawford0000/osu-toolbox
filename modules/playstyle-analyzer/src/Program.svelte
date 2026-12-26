<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import {
    AppShell,
    Button,
    Dialog,
    Icon,
    Layout,
    Metrics,
    Note,
    PageHeader,
    Panel,
    RailGroup,
    RailItem,
    SearchPicker,
    Select,
    StateView,
    screenHistory,
  } from '@osu-toolbox/ui';
  import GlobalSettings from '@osu-toolbox/api-bridge/global';
  import type { PlayerChoice, PatternEntry } from '@osu-toolbox/score-queries';
  import type { Desktop } from './desktop';
  import type { Report, Scope } from './analysis';
  import { belongs, measure, validate, type Period, type Evidence } from './aim';
  import Skills from './Skills.svelte';
  import Aim from './Aim.svelte';
  import Tablet from './Tablet.svelte';
  let {
    visible = true,
    backToToolbox,
    desktop,
    watchReplay,
  }: {
    visible?: boolean;
    backToToolbox?: string;
    desktop?: Desktop;
    watchReplay?: (id: string, client: 'stable' | 'lazer') => void;
  } = $props();
  const modes = ['osu!', 'osu!taiko', 'osu!catch', 'osu!mania'].map((label, i) => ({
    label,
    value: String(i),
  }));
  const samples = [
    { value: 'recent', label: 'Recent · latest 200' },
    { value: 'best', label: 'Local best · up to 200' },
    { value: 'all', label: 'All history' },
  ];
  type View = 'Skills' | 'Aim' | 'Tablet history' | 'Settings';
  let view = $state<View>('Skills'),
    started = false;
  let scope = $state.raw<Scope>({ player: '', mode: '0', sample: 'recent' });
  let report = $state.raw<Report>(),
    players = $state.raw<PlayerChoice[]>([]);
  let worker: Worker | undefined,
    generation = 0,
    run = 0;
  let busy = $state(''),
    error = $state(''),
    notice = $state(''),
    tagging = $state(false);
  let selected = $state(''),
    page = $state(0),
    list = $state(0),
    compare = $state(false),
    filter = $state('');
  let rows = $state.raw<Evidence[]>([]),
    running = $state(false),
    checked = $state(0),
    missing = $state(0),
    stopped = $state(false);
  let periods = $state.raw<Period[]>([]),
    storageError = $state(''),
    choice = $state(''),
    against = $state(''),
    aimPage = $state(0);
  const matched = $derived(rows.filter((r) => periods.some((p) => belongs(r.score, p))).length);
  let scanSize = $state(0),
    scanLabel = $state('');
  const focusPeriods = $derived(
    periods.filter((p) => [choice, against].includes(String(p.start) + p.client)),
  );
  const candidates = $derived.by(() => {
    const all = report?.plays ?? [];
    if (!focusPeriods.length) return all.slice(0, 200);
    return focusPeriods.flatMap((p) =>
      all.filter((s) => belongs(s, p)).slice(0, 200 / focusPeriods.length),
    );
  });
  let saveError = $state('');
  const drafts = new Map<string, import('./Tablet.svelte').Draft>();
  const prefix = 'playstyle-analyzer.areas.v1.';
  function localPlayers() {
    try {
      return Object.keys(localStorage)
        .filter((k) => k.startsWith(prefix))
        .map((k) => k.slice(prefix.length));
    } catch {
      return [];
    }
  }
  let stored = $state<string[]>(localPlayers());
  const areaChoices = $derived([
    ...players,
    ...stored
      .filter((key) => !players.some((p) => p.value === key))
      .map((value) => ({ value, label: value + ' · saved setup' })),
  ]);
  function storageKey() {
    return prefix + scope.player;
  }
  function loadAreas() {
    saveError = '';
    periods = [];
    storageError = '';
    choice = against = '';
    try {
      const value = JSON.parse(localStorage.getItem(storageKey()) ?? '[]');
      if (!validate(value)) throw Error();
      periods = value;
    } catch {
      storageError = 'Tablet history is unavailable or damaged. Clear it to start again.';
    }
  }
  function save(next: Period[]) {
    try {
      if (next.length) localStorage.setItem(storageKey(), JSON.stringify(next));
      else localStorage.removeItem(storageKey());
      saveError = '';
      stored = localPlayers();
      periods = next;
      choice = against = '';
      storageError = '';
      return true;
    } catch {
      saveError = 'Could not save tablet history. Check local storage and retry.';
      return false;
    }
  }
  function stop() {
    if (running) void desktop?.cancelAim().catch(() => {});
    run++;
    running = false;
    stopped = true;
  }
  function reset() {
    stop();
    rows = [];
    checked = missing = aimPage = scanSize = 0;
    scanLabel = '';
    stopped = false;
  }
  function fail() {
    busy = '';
    tagging = false;
    error = 'Could not read saved history. Check Score Explorer and retry.';
  }
  let refocus = '';
  function query(snapshot?: ArrayBuffer, tags?: PatternEntry[]) {
    busy = 'Comparing saved plays…';
    error = '';
    if (!worker) {
      worker = new Worker(new URL('./analysis.worker.ts', import.meta.url), { type: 'module' });
      worker.onerror = () => {
        worker?.terminate();
        worker = undefined;
        fail();
      };
      worker.onmessage = ({ data }) => {
        if (data.id !== generation) return;
        if (data.error) {
          fail();
          return;
        }
        scope = data.scope;
        players = data.players;
        report = data.report;
        busy = '';
        tagging = false;
        loadAreas();
        if (refocus) {
          const field = refocus;
          refocus = '';
          void tick().then(() => {
            if (!visible) return;
            const input =
              field === 'Player'
                ? document.querySelector<HTMLElement>('#main button[aria-label="Player"]')
                : [...document.querySelectorAll('#main select')].find(
                    (el) => (el as HTMLSelectElement).labels?.[0]?.textContent === field,
                  );
            if (input instanceof HTMLElement) input.focus();
          });
        }
      };
    }
    worker.postMessage({ id: ++generation, scope, snapshot, tags }, snapshot ? [snapshot] : []);
  }
  function change(next: Partial<Scope>) {
    if ('sample' in next) refocus = 'Sample';
    else if ('mode' in next && !('player' in next)) refocus = 'Ruleset';
    else if ('player' in next) refocus = 'Player';
    scope = { ...scope, ...next };
    selected = filter = '';
    list = page = 0;
    reset();
    report = undefined;
    query();
  }
  async function refresh() {
    if (!desktop) return;
    const id = ++generation;
    busy = 'Reading saved history…';
    error = notice = '';
    reset();
    report = undefined;
    try {
      const state = await desktop.storage();
      if (id !== generation) return;
      if (!state.ready && state.choices.length) {
        busy = '';
        error = 'Choose a shared history in Score Explorer, then refresh.';
        return;
      }
      const snapshot = await desktop.snapshot();
      if (id !== generation) return;
      let tags: PatternEntry[] = [];
      try {
        tags = (await desktop.patterns(false, () => {})).items;
      } catch {
        if (id === generation) notice = 'Cached tags unavailable. Retry with Analyze tags.';
      }
      if (id === generation) query(snapshot, tags);
    } catch {
      if (id === generation) fail();
    }
  }
  async function analyzeTags() {
    if (!desktop) return;
    const id = ++generation;
    busy = 'Analyzing installed maps…';
    tagging = true;
    notice = '';
    try {
      const tags = await desktop.patterns(true, (n, total) => {
        if (id === generation) busy = 'Analyzing maps · ' + n + ' / ' + total;
      });
      if (id !== generation) return;
      if (!tags.cancelled) {
        query(undefined, tags.items);
        return;
      }
      notice = 'Analysis cancelled. Previous tags retained.';
    } catch {
      if (id === generation) notice = 'Could not analyze tags. Check installed maps and retry.';
    }
    if (id === generation) {
      busy = '';
      tagging = false;
    }
  }
  function cancel() {
    refocus = '';
    generation++;
    if (tagging) {
      void desktop?.cancelPatterns().catch(() => {});
      tagging = false;
      busy = '';
      notice = 'Analysis cancelled. Previous tags retained.';
      return;
    }
    worker?.terminate();
    worker = undefined;
    tagging = false;
    busy = '';
    notice = 'Cancelled. Refresh to reload.';
    report = undefined;
  }
  async function scan() {
    if (!desktop || running) return;
    reset();
    scanSize = candidates.length;
    scanLabel = focusPeriods.length ? 'Selected period scan' : 'Sample scan';
    const id = run;
    running = true;
    for (const s of candidates) {
      let result: Evidence | null = null;
      try {
        const pair = await desktop.pair(s.id, s.source);
        if (id !== run) return;
        result = measure(s, pair);
      } catch {
        if (id === run) missing++;
      }
      if (id !== run) return;
      if (result) rows = [...rows, result];
      checked++;
    }
    running = false;
  }
  async function navigate(to: View) {
    if (to === 'Tablet history' && scope.mode !== '0' && report && worker && !busy)
      change({ mode: '0' });
    if (to === 'Tablet history' && !scope.player && stored[0]) {
      scope = { ...scope, player: stored[0] };
      loadAreas();
    }
    if (to !== 'Tablet history' && !busy && !report && !error && players.length) void refresh();
    view = to;
    await tick();
    if (visible) {
      document.getElementById('main')?.focus();
      window.scrollTo(0, 0);
    }
  }
  const restore = screenHistory({
    active: () => visible,
    read: () => ({
      page: view + (compare && view === 'Skills' ? '-table' : ''),
      view,
      compare,
      selected,
      list,
      detail: page,
      filter,
      choice,
      against,
      aimPage,
      scope,
    }),
    restore: (s) => {
      view = s.view;
      compare = s.compare;
      if (
        s.scope.player !== scope.player ||
        s.scope.mode !== scope.mode ||
        s.scope.sample !== scope.sample
      ) {
        if (worker && !busy && players.some((p) => p.value === s.scope.player)) change(s.scope);
      }
      selected = s.selected;
      list = s.list;
      page = s.detail;
      filter = s.filter;
      choice = s.choice;
      against = s.against;
      aimPage = s.aimPage;
    },
  });
  $effect(() => {
    if (visible && !started) {
      started = true;
      untrack(() => void refresh());
    } else if (!visible && running) untrack(stop);
  });
  onDestroy(() => {
    stop();
    generation++;
    worker?.terminate();
  });
</script>

<svelte:window onpopstate={restore} />
{#snippet rail()}
  <RailGroup label="Analysis">
    <RailItem
      icon="ChartNoAxesCombined"
      current={view === 'Skills'}
      onclick={() => navigate('Skills')}
    >
      Skills
    </RailItem>
    <RailItem icon="Crosshair" current={view === 'Aim'} onclick={() => navigate('Aim')}>
      Aim
    </RailItem>
    <RailItem
      icon="History"
      current={view === 'Tablet history'}
      onclick={() => navigate('Tablet history')}
    >
      Tablet history
    </RailItem>
  </RailGroup>
{/snippet}
{#if visible}
  <AppShell
    name="Playstyle Analyzer"
    {rail}
    {backToToolbox}
    settings={{ current: view === 'Settings', onclick: () => navigate('Settings') }}
  >
    {#if view === 'Settings'}<PageHeader title="Settings" /><GlobalSettings />
    {:else}
      <PageHeader title={view}>
        {#snippet actions()}
          {#if desktop && !busy}<Layout kind="row">
              {#if view === 'Skills' && report?.plays.length}<Button
                  variant="secondary"
                  onclick={analyzeTags}
                >
                  Analyze tags
                </Button>{/if}
              <Button variant="outline" onclick={refresh}><Icon name="RefreshCw" />Refresh</Button>
            </Layout>
          {/if}
        {/snippet}
      </PageHeader>
      {#if notice}<Note live>{notice}</Note>{/if}
      {#if view === 'Tablet history' && desktop && areaChoices.length}
        <Layout kind="row">
          <SearchPicker
            label="Player"
            searchLabel="Find player"
            options={areaChoices}
            bind:value={
              () => scope.player,
              (player) => {
                if (worker && players.some((p) => p.value === player))
                  change({ player, mode: '0' });
                else {
                  reset();
                  scope = { ...scope, player, mode: '0' };
                  report = undefined;
                  loadAreas();
                }
              }
            }
            disabled={!!busy}
          />
        </Layout>
        {#if busy}<Note live>{busy}</Note>
        {:else if !scope.player}<Note>Choose a player to manage saved periods.</Note>
        {:else}
          {#if saveError}<Note live>{saveError}</Note>{/if}
          {#key scope.player}
            {#if storageError}<Note live>{storageError}</Note><Dialog
                trigger="Clear damaged history"
                title="Clear tablet history?"
                description="This removes all tablet periods for the selected player in this app."
                destructive
                confirm="Clear history"
                onconfirm={() => save([])}
              />
            {:else}<Tablet
                {desktop}
                player={scope.player}
                {drafts}
                {periods}
                {save}
                rows={scope.mode === '0' ? rows : []}
                inspect={(id) => {
                  choice = id;
                  against = '';
                  aimPage = 0;
                  void navigate('Aim');
                }}
              />{/if}
          {/key}
        {/if}
      {:else if busy}<StateView kind="loading" title={busy}>
          {#snippet action()}<Button variant="outline" onclick={cancel}>Cancel</Button>{/snippet}
        </StateView>
      {:else if error}<StateView kind="error" title="History unavailable" description={error} />
      {:else if !desktop || !report || !players.length}<StateView
          title="No saved scores loaded"
          description="Open Score Explorer → Import scores → Scan scores, then refresh here. This app uses your local history offline."
        />
      {:else}
        <Layout kind="row">
          <SearchPicker
            label="Player"
            searchLabel="Find player"
            options={players}
            bind:value={() => scope.player, (player) => change({ player })}
          />
          <Select
            label="Ruleset"
            options={modes}
            bind:value={() => scope.mode, (mode) => change({ mode })}
          />
          <Select
            label="Sample"
            options={samples}
            bind:value={() => scope.sample, (sample) => change({ sample })}
          />
        </Layout>
        {#if !report.plays.length}
          <StateView
            title="No plays in this sample"
            description={scope.sample === 'best'
              ? 'Local best needs calculated PP and an exact revision. Choose All history.'
              : 'Try another player or ruleset.'}
          />
        {:else}
          <Metrics
            items={[
              {
                label: 'Saved plays',
                value: String(report.plays.length),
                note: report.dates.join(' – '),
              },
              {
                label: 'Exact maps',
                value: String(report.maps),
                note: report.unknown + ' untagged plays',
              },
              {
                label: 'Usable recordings',
                value: checked ? String(rows.length) : '—',
                note: checked
                  ? checked + ' checked'
                  : scope.mode === '0'
                    ? 'Analyze in Aim'
                    : 'Standard only',
              },
              {
                label: 'Matched to area',
                value: checked ? String(matched) : '—',
                note: periods.length + ' confirmed periods',
              },
            ]}
          />
          {#if scope.sample === 'best'}<Note>
              Highest saved PP per exact revision, up to 200. Missing PP is excluded. This favors
              strong results and cannot show progress.
            </Note>{/if}
        {/if}
        {#if view === 'Skills' && report.plays.length}
          <Skills {report} bind:selected bind:page bind:list bind:compare bind:filter />
          {#if scope.mode === '0'}<Panel title="Jump aim" compact>
              {#snippet action()}<Button onclick={() => navigate('Aim')}>
                  Review aim
                </Button>{/snippet}
              <Note>
                Check over- and undershooting on local recordings. A tablet area is optional.
              </Note>
            </Panel>{/if}
        {:else if view !== 'Skills' && scope.mode !== '0'}
          <StateView
            title="Jump aim requires osu!standard"
            description="Other rulesets support score analysis in Skills."
          />
        {:else if view === 'Aim' && report.plays.length}
          <Layout kind="between">
            <Note live>
              {scanLabel}
              {checked} / {scanSize || candidates.length} checked · {missing} unavailable · {checked -
                missing -
                rows.length} unsupported or no eligible jumps{stopped ? ' · Cancelled' : ''}
            </Note>
            {#if running}<Button variant="outline" onclick={stop}>Cancel</Button>{:else}<Button
                onclick={scan}
              >
                {focusPeriods.length
                  ? 'Analyze selected periods'
                  : checked
                    ? 'Retry analysis'
                    : 'Analyze local replays'}
              </Button>{/if}
          </Layout>
          <Note>
            Choose a period below to limit the next scan (up to 100 per side when comparing). Choose
            All history for older plays. Checks up to 200 {scope.sample === 'best'
              ? 'highest PP'
              : 'most recent'} saved plays in this sample. Needs the exact installed map and recording.
            Assisted and unsupported mods are skipped.
          </Note>
          <Aim
            {watchReplay}
            {rows}
            {periods}
            history={() => navigate('Tablet history')}
            bind:choice
            bind:against
            bind:page={aimPage}
            allowTrial={!!checked && !running && !stopped && scope.sample !== 'best'}
          />
        {/if}
      {/if}
    {/if}
  </AppShell>
{/if}
