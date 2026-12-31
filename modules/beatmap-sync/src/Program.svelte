<script lang="ts">
  import { tick, untrack } from 'svelte';
  import {
    AppShell,
    Button,
    Dialog,
    Icon,
    Layout,
    LabelValue,
    Note,
    PageHeader,
    Pager,
    RailGroup,
    RailItem,
    Select,
    StateView,
    playback,
    screenHistory,
  } from '@osu-toolbox/ui';
  import GlobalSettings from '@osu-toolbox/api-bridge/global';
  import Plan from './Plan.svelte';
  import Results from './Results.svelte';
  import type { BeatmapSync, Direction, Inventory, Page, Query, Source, Summary } from './desktop';

  let {
    visible = true,
    backToToolbox,
    sync,
  }: {
    visible?: boolean;
    backToToolbox?: string;
    sync: BeatmapSync;
  } = $props();

  const preference = 'beatmap-sync.view.v1';
  const clock = new Intl.DateTimeFormat(undefined, { hour: '2-digit', minute: '2-digit' });
  const coverage = {
    ready: 'Indexed',
    unavailable: 'Unavailable · Check folder access',
    unindexed: 'No index · Refresh library',
    partial: 'Partial index · Refresh library',
    overlap: 'Overlapping folders · Check Global Settings',
  };
  const directions = [
    { value: 'both', label: 'Both directions' },
    { value: 'toLazer', label: 'stable → lazer' },
    { value: 'toStable', label: 'lazer → stable' },
  ];
  type Job = 'refresh' | 'compare' | 'check' | 'retry';
  const jobs = {
    refresh: 'Refreshing the shared library',
    compare: 'Comparing indexed difficulties',
    check: 'Checking source files',
    retry: 'Retrying failed sets',
  };

  let settings = $state(false);
  let preferenceError = $state(false);
  function tablePreference() {
    try {
      return localStorage.getItem(preference) === 'table';
    } catch {
      preferenceError = true;
      return false;
    }
  }
  let table = $state(tablePreference());
  let inventory = $state.raw<Inventory>();
  let stable = $state('');
  let lazer = $state('');
  let direction = $state<Direction>('both');
  let report = $state.raw<Summary>();
  let results = $state.raw<Page>();
  let page = $state(0);
  let size = $state(4);
  let selected = $state('');
  let difficulty = $state('');
  let search = $state('');
  let finding = $state<Query['finding']>('differences');
  let job = $state<Job>();
  let stopping = $state(false);
  let progress = $state('');
  let message = $state('');
  let failure = $state('');
  let retry = $state<Job>();
  let pending = $state(false);

  let verifying = $state(false);
  let generation = 0;
  let request = 0;
  let restore = false;
  let top = 0;
  let sources = $derived(inventory?.sources ?? []);
  let ready = $derived(
    !!inventory?.token &&
      [stable, lazer].every((id) => sources.some((s) => s.id === id && s.status === 'ready')),
  );
  let invalid = $derived(
    new TextEncoder().encode(search).length > 1024 || (search.match(/\S+/g)?.length ?? 0) > 32,
  );
  let description = $derived(
    report && inventory && !verifying
      ? `Read-only preview · ${report.sets} sets compared at ${clock.format(report.time)} · ${report.matched} match`
      : 'Read-only preview · Compare indexed beatmaps without changing game files.',
  );

  function discard() {
    request++;
    report = undefined;
    results = undefined;
    selected = difficulty = search = failure = message = '';
    finding = 'differences';
    page = 0;
    retry = undefined;
    pending = false;
  }

  function pick(kind: Source['kind'], id: string) {
    if (kind === 'stable') stable = id;
    else lazer = id;
    discard();
  }

  async function load(index = page) {
    const id = ++request;
    if (!report || invalid || !visible || settings || verifying || job) {
      results = undefined;
      pending = false;
      return;
    }
    pending = true;
    const run = report.run;
    try {
      const next = await sync.page({
        run,
        direction,
        finding,
        search,
        offset: index * size,
        limit: size,
      });
      if (request !== id || run !== report?.run) return;
      if (index && index * size >= next.total) {
        await load(Math.max(0, Math.ceil(next.total / size) - 1));
        return;
      }
      results = next;
      page = index;
      if (!next.items.some((item) => item.key === selected)) {
        selected = !table ? (next.items[0]?.key ?? '') : '';
        difficulty = '';
      }
    } catch {
      if (request !== id) return;
      report = undefined;
      results = undefined;
      failure = 'The comparison could not be read. Check both installations and compare again.';
      retry = 'compare';
    } finally {
      if (request === id) pending = false;
    }
  }

  // The route stays mounted while hidden. Revalidate the exact pair before restoring a plan.
  async function resume() {
    if (!visible || settings || job) return;
    const id = ++generation;
    verifying = true;
    try {
      const current = await sync.state();
      if (id !== generation) return;
      const choose = (kind: Source['kind'], previous: string) => {
        const options = current.sources.filter((s) => s.kind === kind);
        if (options.some((s) => s.id === previous)) return previous;
        const eligible = options.filter((s) => s.status === 'ready');
        return eligible.length === 1 ? eligible[0]!.id : '';
      };
      stable = choose('stable', stable);
      lazer = choose('lazer', lazer);
      if (!inventory) failure = '';
      inventory = current;
      if (
        report &&
        (!ready ||
          report.token !== current.token ||
          report.stable !== stable ||
          report.lazer !== lazer)
      ) {
        discard();
        message = 'The shared index or folder access changed. Compare libraries again.';
      }
      verifying = false;
      if (report) await load();
      if (id !== generation || !restore) return;
      await tick();
      if (id !== generation) return;
      restore = false;
      window.scrollTo(0, top);
      const anchor = document.getElementById('sync-set-' + selected);
      anchor?.focus({ preventScroll: true });
      if (anchor && size > 4) anchor.scrollIntoView({ block: 'nearest' });
    } catch {
      if (id !== generation) return;
      inventory = undefined;
      retry = undefined;
      request++;
      pending = false;
      failure = 'The shared library is unavailable. Check folder access and reload.';
      verifying = false;
    }
  }

  const pop = screenHistory({
    active: () => visible,
    read: () => ({
      page: settings ? 'settings' : table ? 'table' : 'inspector',
      run: report?.run,
      selected,
      difficulty,
      search,
      finding,
      direction,
      index: page,
      size,
    }),
    restore: (entry) => {
      settings = entry.page === 'settings';
      if (settings) return;
      table = entry.page === 'table';
      if (report && entry.run === report.run) {
        ({ selected, difficulty, search, finding, direction, index: page, size } = entry);
      }
      if (visible && !job && !verifying) void resume();
    },
    focus: () => document.getElementById('sync-set-' + selected),
  });
  $effect(() => {
    if (!visible || settings || !sync) return;
    untrack(() => void resume());
    return () => {
      generation++;
      request++;
      verifying = true;
      top = window.scrollY;
      restore = true;
    };
  });

  async function navigate(value: boolean) {
    if (settings === value) return;
    settings = value;
    await tick();
    if (visible) {
      document.getElementById('main')?.focus();
      window.scrollTo(0, 0);
    }
  }

  async function changeView(next: boolean) {
    if (table === next) return;
    if (!selected && results) {
      const anchor = results.items.find((item) => {
        const rect = document.getElementById('sync-set-' + item.key)?.getBoundingClientRect();
        return rect && rect.bottom > 0 && rect.top < window.innerHeight;
      });
      selected = anchor?.key ?? results.items[0]?.key ?? '';
    }
    table = next;
    try {
      localStorage.setItem(preference, table ? 'table' : 'inspector');
      preferenceError = false;
    } catch {
      preferenceError = true;
    }
    await tick();
    document.getElementById('sync-set-' + selected)?.focus();
  }

  async function cancel() {
    if (stopping || !job) return;
    stopping = true;
    try {
      await (job === 'refresh' ? sync.cancelRefresh() : sync.cancel());
    } catch {
      stopping = false;
      message = 'Unable to stop this operation. Try again.';
    }
  }

  async function execute(target: Job) {
    if (job || verifying || !inventory) return;
    const refresh = target === 'refresh';
    const previous = report;
    if (!refresh && (!ready || (target !== 'compare' && !previous))) return;
    generation++;
    request++;
    pending = false;
    job = target;
    retry = undefined;
    failure = message = progress = '';
    stopping = false;
    const operation = generation;
    let reading = false;
    const timer = setInterval(async () => {
      if (reading) return;
      reading = true;
      try {
        const stats = refresh ? await sync.refreshProgress() : await sync.progress();
        if (generation === operation && job === target && stats) {
          progress =
            stats.length === 3
              ? `${stats[0]} · ${stats[1]} / ${stats[2]}`
              : stats[1]
                ? `${stats[0]} / ${stats[1]}`
                : 'Preparing…';
        }
      } catch {
        // The operation itself reports completion and errors.
      } finally {
        reading = false;
      }
    }, 350);
    try {
      if (refresh) {
        const { warnings } = await sync.refresh();
        playback.invalidate();
        discard();
        message = warnings
          ? `Library refreshed with ${warnings} warnings. Review installation coverage before comparing.`
          : 'Library refreshed. Compare libraries to review the updated index.';
      } else {
        const next =
          target === 'compare'
            ? await sync.compare(inventory.token, stable, lazer)
            : await sync.check(previous!.run, target === 'retry');
        if (target === 'compare') discard();
        else results = undefined;
        report = next;
        if (next.checked && !next.toStable.failed && !next.toLazer.failed && finding === 'failed') {
          finding = 'differences';
          page = 0;
        }
      }
    } catch {
      if (stopping)
        message = 'Canceled.' + (report ? ' Showing the last completed comparison.' : '');
      else {
        retry = target;
        failure = jobs[target] + ' failed. Check folder access and try again.';
      }
    } finally {
      clearInterval(timer);
      stopping = false;
      job = undefined;
      if (visible && !settings) {
        await resume();
        await tick();
        if (visible && !settings && document.activeElement === document.body) {
          document.getElementById('sync-compare')?.focus({ preventScroll: true });
        }
      }
    }
  }

  async function revalidate() {
    if (!visible || settings || job || verifying || !inventory) return;
    const id = generation;
    try {
      const next = await sync.state();
      if (id !== generation || job) return;
      if (
        next.token === inventory.token &&
        JSON.stringify(next.sources) === JSON.stringify(sources)
      )
        return;
    } catch {
      // Repeat via the route's normal recovery path, which hides the prior plan.
    }
    if (id === generation && !job) await resume();
  }

  function filter() {
    results = undefined;
    page = 0;
    void load();
  }
</script>

<svelte:window onpopstate={pop} onfocus={revalidate} />

{#snippet rail()}
  <RailGroup label="Workspace">
    <RailItem icon="List" current={!settings} onclick={() => navigate(false)}>Comparison</RailItem>
  </RailGroup>
  <RailGroup label="Related apps">
    <RailItem icon="Layers" href="#collection-manager">Collection Manager</RailItem>
  </RailGroup>
{/snippet}

{#snippet installation(kind: Source['kind'], value: string)}
  {@const choices = sources.filter((s) => s.kind === kind)}
  {@const source = choices.find((s) => s.id === value)}
  <Layout kind="tight">
    <Select
      label={kind + ' installation'}
      disabled={!!job || !choices.length || verifying}
      options={[
        { value: '', label: choices.length ? 'Choose an installation' : 'No installation' },
        ...choices.map((s) => ({ value: s.id, label: s.name })),
      ]}
      bind:value={() => value, (v) => pick(kind, v)}
    />
    <LabelValue size="tiny" tone="muted">
      {source
        ? coverage[!inventory?.token && source.status === 'ready' ? 'unindexed' : source.status]
        : choices.length
          ? 'Choose a source'
          : 'Add in Global Settings'}
    </LabelValue>
  </Layout>
{/snippet}

{#if visible}
  <AppShell
    name="Beatmap Sync"
    {rail}
    {backToToolbox}
    settings={{ label: 'Global Settings', current: settings, onclick: () => navigate(true) }}
  >
    {#if settings}
      <PageHeader title="Global Settings">
        {#snippet actions()}
          <Button variant="outline" onclick={() => navigate(false)}>
            <Icon name="ArrowLeft" />Back to comparison
          </Button>
        {/snippet}
      </PageHeader>
      <GlobalSettings />
    {:else}
      <Layout>
        <PageHeader title="Beatmap Sync" {description}>
          {#snippet actions()}
            <Layout kind="row">
              <Layout kind="group">
                <Button
                  size="sm"
                  variant={table ? 'ghost' : 'default'}
                  aria-pressed={!table}
                  onclick={() => changeView(false)}
                >
                  <Icon name="PanelRightOpen" />Inspector
                </Button>
                <Button
                  size="sm"
                  variant={table ? 'default' : 'ghost'}
                  aria-pressed={table}
                  onclick={() => changeView(true)}
                >
                  <Icon name="Table2" />Table
                </Button>
              </Layout>
              {#if sources.length}
                <Dialog
                  trigger="Refresh library"
                  variant="outline"
                  icon="RefreshCw"
                  title="Refresh the shared library?"
                  description="Update the Toolbox index from approved folders. Missing entries may disappear from the index. Game files stay untouched."
                  confirm="Refresh library"
                  disabled={!!job || verifying}
                  onconfirm={() => execute('refresh')}
                />
              {/if}
              {#if job}
                <Button disabled={stopping} onclick={cancel}>
                  <Icon name="Square" />{stopping ? 'Stopping…' : 'Cancel'}
                </Button>
              {:else}
                <Button
                  id="sync-compare"
                  disabled={!ready || verifying}
                  onclick={() => execute('compare')}
                >
                  <Icon name="Repeat2" />Compare libraries
                </Button>
              {/if}
            </Layout>
          {/snippet}
        </PageHeader>
        {#if preferenceError}<Note live>
            View preference unavailable. Your choice lasts for this session.
          </Note>{/if}
        {#if job}<Note live>
            {jobs[job]}… {progress}
            {report && job !== 'refresh' ? 'Showing previous results.' : ''}
          </Note>{/if}
        {#if message}<Note live>{message}</Note>{/if}
        {#if failure}
          <Layout kind="review">
            <Note live>{failure}</Note>
            <Button
              disabled={!!job || verifying}
              onclick={() => (retry ? execute(retry) : resume())}
            >
              {retry ? 'Retry' : 'Reload'}
            </Button>
          </Layout>
        {/if}
        {#if verifying || !inventory}
          {#if !failure}<StateView kind="loading" title="Checking installations…" />{/if}
        {:else}
          <Layout kind="filter-grid">
            {@render installation('stable', stable)}
            {@render installation('lazer', lazer)}
            <Layout kind="tight">
              <Select
                label="Direction"
                options={directions}
                disabled={!!job}
                bind:value={
                  () => direction,
                  (v) => {
                    direction = v as Direction;
                    filter();
                  }
                }
              />
              <LabelValue size="tiny" tone="muted">Applies to proposed additions only</LabelValue>
            </Layout>
          </Layout>
          {#if !sources.some((s) => s.kind === 'stable') || !sources.some((s) => s.kind === 'lazer')}
            <StateView
              title="Add both installations"
              description="Choose a stable folder and a lazer folder in Global Settings."
            >
              {#snippet action()}<Button onclick={() => navigate(true)}>
                  Open Global Settings
                </Button>{/snippet}
            </StateView>
          {:else if !inventory.token}
            <StateView
              title="Refresh the library first"
              description="Refresh library indexes available folders without importing scores."
            />
          {:else if !stable || !lazer}
            <StateView
              title="Choose both installations"
              description="Select one stable and one lazer installation to compare."
            />
          {:else if !ready}
            <StateView
              title="Coverage incomplete"
              description="Check folder access and overlapping paths in Global Settings, then refresh the library. Incomplete sources cannot confirm missing difficulties."
            >
              {#snippet action()}<Button onclick={() => navigate(true)}>
                  Open Global Settings
                </Button>{/snippet}
            </StateView>
          {:else if report && job !== 'refresh'}
            <Plan {report} {direction} busy={!!job} check={execute} />
            {#if report.sets}
              <Results
                {table}
                {direction}
                {report}
                {results}
                {pending}
                {invalid}
                busy={!!job}
                bind:selected
                bind:difficulty
                bind:search
                bind:finding
                {filter}
                stableName={sources.find((s) => s.id === stable)?.name ?? ''}
                lazerName={sources.find((s) => s.id === lazer)?.name ?? ''}
              />
              {#if !job && results?.items.length}
                <Pager
                  {page}
                  {size}
                  total={results.total}
                  noun="sets"
                  change={async (n) => {
                    selected = difficulty = '';
                    await load(n);
                  }}
                  pageSize={{
                    choices: [4, 8, 16, 32],
                    change: (n) => {
                      const anchor =
                        page * size +
                        Math.max(0, results?.items.findIndex((i) => i.key === selected) ?? 0);
                      size = n;
                      void load(Math.floor(anchor / n));
                    },
                  }}
                />
              {/if}
            {:else}
              <StateView
                title="Both indexes are empty"
                description="Check the selected folders and refresh after adding beatmaps."
              />
            {/if}
          {:else if !job && !failure}
            <StateView
              title="Compare indexed beatmaps"
              description="Compare libraries to review matching revisions, missing difficulties, duplicates and conflicts. Check files separately for source sizes."
            />
          {/if}
        {/if}
      </Layout>
    {/if}
  </AppShell>
{/if}
