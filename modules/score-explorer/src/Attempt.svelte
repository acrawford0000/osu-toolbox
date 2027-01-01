<script lang="ts">
  import { songTitle } from '@osu-toolbox/ui';
  import { onMount, tick, getContext } from 'svelte';
  import {
    BeatmapStats,
    Button,
    CopyAction,
    Icon,
    Layout,
    LabelValue as Text,
    MediaCover,
    Metrics,
    Note,
    Pager,
    Select,
    Table,
    playback,
  } from '@osu-toolbox/ui';
  import {
    playedDifficulty,
    formatDelta,
    formatMetric,
    gainLabel,
    modDescription,
    scoreMods,
    scoreTime,
    comparisonModes,
    hitBreakdown,
    tagLabel,
    type PatternEntry,
    type Score,
  } from '@osu-toolbox/score-queries';
  import type { Workspace } from './workspace.svelte';
  import { pp, acc, sources, day, reason } from './play';
  import { illustration } from './preview';

  let {
    view,
    s,
    play,
    showAttempt,
  }: {
    view: Workspace;
    s: Score;
    play: (score: Score) => Promise<boolean>;
    showAttempt: (score: Score) => void;
  } = $props();

  const watchReplay = getContext<
    (() => ((id: string, online?: boolean) => void) | undefined) | undefined
  >('score-replay-viewer');
  let history = $derived(view.history);
  let ref = $derived(view.referenceScore);
  let labels = $derived([
    ...(history?.references.previous ? [{ value: 'previous', label: 'Previous attempt' }] : []),
    ...(history?.references.bestPP ? [{ value: 'bestPP', label: 'Best other PP' }] : []),
    ...(history?.references.bestAccuracy
      ? [{ value: 'bestAccuracy', label: 'Best accuracy' }]
      : []),
    ...(view.chosen ? [{ value: 'chosen', label: 'Chosen attempt' }] : []),
  ]);
  const metrics = [
    ['PP', 'pp', 1, ''],
    ['Accuracy', 'accuracy', 2, '%'],
    ['Misses', 'misses', 0, ''],
    ['Combo', 'combo', 0, '×'],
    ['PP if FC', 'fcPp', 1, ''],
  ] as const;
  const headingId = $props.id();
  let onPage = $derived(
    (!!view.nearbyPage || view.section === 'scores') &&
      view.playPage?.rows.some((row) => row.id === s.id),
  );
  let extraArtwork = $state<string>();
  let extraReplay = $state<{ available: string[]; warning: boolean }>();
  let available = $derived((onPage ? view.local : extraReplay?.available)?.includes(s.id) ?? false);
  let checking = $derived(onPage ? view.checking : !extraReplay);
  let warning = $derived(onPage ? view.replayWarning : extraReplay?.warning);
  let remote = $derived(view.remote?.id === s.id ? view.remote.check : undefined);
  let trackId = $derived(view.sample ? 'sample:' + s.mapHash : s.mapHash || s.id);
  let playing = $derived(playback.track?.id === trackId && playback.playing);
  let pending = $state(false);
  let linkAction = $state<'copy' | 'open'>();
  let linkStatus = $state('');
  let failure = $state('');
  let active = true;
  let pattern = $state.raw<PatternEntry>();
  async function loadTags() {
    if (!(await view.patterns.prepare()) || !active) return;
    const item = await view.client.request('patternFor', s.id).catch(() => undefined);
    if (active) pattern = item;
  }

  // This component is keyed by score. An attempt outside the filters owns
  // just its own media and never replaces the page's replay or artwork data.
  onMount(() => {
    const desktop = view.desktop;
    if (desktop?.patterns && s.mapHash) void loadTags();
    if (!onPage && desktop) {
      void desktop.replays([s.id]).then(
        (result) => {
          if (active) extraReplay = result;
        },
        () => {
          if (active) extraReplay = { available: [], warning: true };
        },
      );
      if (s.hasArtwork && !view.artwork[s.id]) {
        void desktop
          .artwork(s.id)
          .then((bytes) => {
            if (active && bytes.byteLength) extraArtwork = URL.createObjectURL(new Blob([bytes]));
          })
          .catch(() => {
            /* Use the themed fallback. */
          });
      }
    }
    return () => {
      active = false;
      if (extraArtwork) URL.revokeObjectURL(extraArtwork);
    };
  });

  async function scoreLink(action: 'copy' | 'open') {
    const desktop = view.desktop;
    const id = s.id;
    if (!desktop || linkAction || !active || view.details?.id !== id) return;
    linkAction = action;
    linkStatus = action === 'open' ? 'Opening score page…' : 'Finding link…';
    try {
      const url = await desktop.scoreLink(id, action);
      if (!active || view.details?.id !== id) return;
      if (action === 'open') {
        linkStatus = 'Score link sent to your browser.';
        return;
      }
      try {
        await navigator.clipboard.writeText(url);
        linkStatus = 'Score link copied.';
      } catch {
        linkStatus = 'Clipboard unavailable. Copy this link manually. ' + url;
      }
    } catch (e) {
      if (active && view.details?.id === id) linkStatus = reason(e);
    } finally {
      linkAction = undefined;
    }
  }

  async function playSong() {
    if (pending) return;
    pending = true;
    failure = '';
    try {
      if (playing) {
        await playback.toggle();
        return;
      }
      const started = await play(s);
      if (active && started) view.showDetails();
    } catch (e) {
      if (active) failure = e instanceof Error ? e.message : 'This track could not be played.';
    } finally {
      pending = false;
    }
  }
  function scope(value: string) {
    view.anyMods = value === 'all';
    view.history = undefined;
    view.chosen = '';
    view.reference = 'previous';
    void view.attempts(0, '');
  }
  function choose(value: string) {
    if (value !== 'chosen') {
      view.reference = value;
      view.chosen = '';
    }
  }
  async function compare(id: string) {
    await view.attempts(view.historyPage, id);
    await tick();
    if (active && ref?.id === id) {
      const comparison = document.getElementById(headingId);
      comparison?.focus({ preventScroll: true });
      comparison?.scrollIntoView({ block: 'start' });
    }
  }
</script>

<MediaCover
  src={view.artwork[s.id] ?? extraArtwork ?? (view.sample ? illustration(s) : undefined)}
  heading={songTitle(s)}
  byline={s.artist}
  detail={s.difficulty + ' · mapped by ' + (s.mapper || 'unknown')}
  rating={s.stars?.toFixed(2) ?? '—'}
  tag={scoreMods(s)}
  size="hero"
/>
<Layout kind="inset">
  <Layout kind="between">
    <Layout kind="row">
      {#if !view.sample}<CopyAction
          hash={s.mapHash ?? ''}
          label={songTitle(s) + ' [' + s.difficulty + ']'}
        />{/if}
      {#if view.desktop || view.sample}
        <Button size="sm" onclick={playSong} disabled={pending}>
          <Icon name={playing ? 'Pause' : 'Play'} />{pending
            ? 'Finding audio…'
            : playing
              ? 'Pause song'
              : 'Play song'}
        </Button>
      {/if}
      {#if view.desktop}
        <Button
          variant="secondary"
          size="sm"
          aria-disabled={!!linkAction}
          onclick={() => scoreLink('copy')}
        >
          <Icon name="Copy" />Copy score link
        </Button>
        <Button
          variant="secondary"
          size="sm"
          aria-disabled={!!linkAction}
          onclick={() => scoreLink('open')}
        >
          <Icon name="ExternalLink" />Open score page
        </Button>
        {#if watchReplay?.()}
          <Button
            size="sm"
            variant="secondary"
            disabled={view.busy || (!available && remote?.state !== 'available')}
            onclick={() => watchReplay?.()?.(s.id, !available)}
          >
            <Icon name="CirclePlay" />View Replay
          </Button>
        {/if}
        {#if available || remote?.state === 'available'}
          <Button
            variant="secondary"
            size="sm"
            disabled={view.busy}
            onclick={() => view.replay(s.id, !available)}
          >
            <Icon name="Download" />{available ? 'Export replay' : 'Download replay'}
          </Button>
        {:else}
          <Button
            size="sm"
            variant="secondary"
            disabled={checking || view.busy}
            onclick={() => view.replay(s.id, true, true)}
          >
            <Icon name="Search" />{checking ? 'Checking…' : 'Check online'}
          </Button>
        {/if}
      {/if}
      <Button
        variant="outline"
        size="sm"
        aria-pressed={view.pinned(s)}
        onclick={() => view.togglePin(s)}
      >
        <Icon name={view.pinned(s) ? 'Check' : 'ListPlus'} />{view.pinned(s)
          ? 'Pinned'
          : 'Pin for retry'}
      </Button>
    </Layout>
    {#if !view.desktop}
      <Text size="tiny" tone="muted">Sample audio · no replay</Text>
    {:else if !available && !checking && !remote}
      <Text size="tiny" tone="muted">{warning ? 'Local status unknown' : 'No local replay'}</Text>
    {/if}
  </Layout>
  {#if linkStatus}<Note live><Text>{linkStatus}</Text></Note>{/if}
  {#if remote && remote.state !== 'available'}
    <Note live>
      {remote.state === 'unavailable'
        ? 'No online replay.'
        : remote.state === 'rate-limited'
          ? 'Rate limited. Retry later.'
          : remote.state === 'mismatch'
            ? 'Online score did not match.'
            : 'No online score ID.'}
    </Note>
  {/if}
  {#if failure}<p role="alert"><Text tone="negative">{failure}</Text></p>{/if}
  {#if view.detailError}<p role="alert"><Text tone="negative">{view.detailError}</Text></p>{/if}
  {#if view.detailNotice}<Note live>{view.detailNotice}</Note>{/if}

  <Metrics
    items={[
      { label: 'Calculated PP', value: pp(s.pp) },
      {
        label: 'PP if FC',
        value: pp(s.fcPp),
        note: s.fcPp !== null && s.pp !== null ? gainLabel(s) + ' pp' : undefined,
      },
      { label: 'Accuracy', value: acc(s.accuracy) },
      { label: 'Combo', value: s.combo + '×', note: s.maxCombo ? s.maxCombo + '× max' : undefined },
    ]}
  />
  {#if view.desktop || s.mapStats}
    <BeatmapStats
      revision={s.mapHash}
      load={async (revision) =>
        (await view.desktop?.details(revision)) ??
        (s.mapStats
          ? { ...s.mapStats, mode: s.mode, bpmMin: null, bpmMax: null, stars: null, ssPp: null }
          : null)}
      adjust={(base) => playedDifficulty(base, s)}
      play={{
        mods: scoreMods(s),
        stars: s.stars,
        calculator: s.calculationVersion?.startsWith('lazer-2026')
          ? 'lazer'
          : s.calculationVersion?.startsWith('rosu-pp')
            ? 'rosu-pp'
            : undefined,
      }}
    />
  {/if}
  <Layout kind="tight">
    <Layout kind="split">
      <strong>{s.playerGroup?.label ?? s.player} · {comparisonModes[s.mode]} · {sources(s)}</strong>
      <Text size="small" tone="muted">{day(s)} · {scoreTime(s)} UTC</Text>
    </Layout>
    {#if s.playerGroup && s.player !== s.playerGroup.label}
      <Text size="small" tone="muted">Played as <bdi>{s.player}</bdi></Text>
    {/if}
    <Layout kind="split">
      <Text size="small">{modDescription(s)} · {s.rawScore.toLocaleString()} score</Text>
      {#if s.ss || s.fc}
        <Text size="small" tone="positive">{s.ss ? 'SS' : 'Full combo'}</Text>
      {/if}
    </Layout>
    <Text size="small"><strong>Hit judgments</strong> · {hitBreakdown(s).label}</Text>
    {#if pattern}
      <Text size="small" title={pattern.tags.join(', ')}>
        <strong>{pattern.source === 'community' ? 'Community tags' : 'Estimated tags'}</strong> · {pattern.tags
          .map(tagLabel)
          .join(', ')}
      </Text>
    {/if}
  </Layout>
  <hr />
  <Layout kind="between">
    <h3 tabindex="-1" id={headingId}><strong>Attempt history</strong></h3>
    <Layout kind="row">
      {#if labels.length}
        <Select
          compact
          label="Compare against"
          options={labels}
          bind:value={() => (view.chosen ? 'chosen' : view.reference), choose}
        />
      {/if}
      <Select
        compact
        label="Mod settings"
        options={[
          { value: 'same', label: 'Same mods' },
          { value: 'all', label: 'Any mods' },
        ]}
        bind:value={() => (view.anyMods ? 'all' : 'same'), scope}
      />
    </Layout>
  </Layout>
  {#if !s.mapHash}
    <Note>This play has no map revision to match.</Note>
  {:else if view.historyError}
    <Layout kind="row">
      <p role="alert">Could not read the attempt history.</p>
      <Button variant="outline" size="sm" onclick={() => view.attempts()}>Try again</Button>
    </Layout>
  {:else if !history}
    <Note live>Loading attempts…</Note>
  {:else if history.total <= 1}
    <Note>
      {view.anyMods
        ? 'No other attempts on this map revision.'
        : 'No other attempts with the same settings. Try Any mods.'}
    </Note>
  {:else}
    {#if ref}
      <Note live>
        {view.reference === 'previous' && !view.chosen ? 'Previous attempt' : 'Reference'}
        · {day(ref)} · {scoreTime(ref)} UTC · {modDescription(ref)}
      </Note>
      <Table.Root density="compact" aria-label="Attempt comparison">
        <Table.Header>
          <Table.Row>
            <Table.Head scope="col">Metric</Table.Head>
            <Table.Head scope="col">This play</Table.Head>
            <Table.Head scope="col">
              {view.reference === 'previous' && !view.chosen ? 'Previous' : 'Reference'}
            </Table.Head>
            <Table.Head scope="col">Change</Table.Head>
          </Table.Row>
        </Table.Header>
        <Table.Body>
          {#each metrics as [label, key, digits, unit] (key)}
            {@const current = s[key]}
            {@const previous = ref[key]}
            {@const improved =
              current !== null &&
              previous !== null &&
              (key === 'misses' ? current < previous : current > previous)}
            <Table.Row>
              <Table.Cell>{label}</Table.Cell>
              <Table.Cell numeric>
                <strong>{formatMetric(current, digits, unit)}</strong>
              </Table.Cell>
              <Table.Cell numeric>{formatMetric(previous, digits, unit)}</Table.Cell>
              <Table.Cell numeric>
                <Text
                  tone={previous === null || current === null || previous === current
                    ? 'muted'
                    : improved
                      ? 'positive'
                      : 'negative'}
                >
                  {formatDelta(current, previous, digits, key === 'accuracy' ? ' pts' : unit)}
                </Text>
              </Table.Cell>
            </Table.Row>
          {/each}
        </Table.Body>
      </Table.Root>
    {/if}
    <Note>
      {history.total.toLocaleString()} attempts by this player on the same map revision and mode, including
      plays outside the current search.
    </Note>
    <Table.Root density="compact" aria-label="Attempt history">
      <Table.Header>
        <Table.Row>
          {#each ['Played · UTC', 'Mods', 'PP', 'Accuracy', 'Misses', 'Actions'] as name (name)}
            <Table.Head scope="col">{name}</Table.Head>
          {/each}
        </Table.Row>
      </Table.Header>
      <Table.Body>
        {#each history.rows as row (row.id)}
          <Table.Row data-state={row.id === s.id ? 'selected' : undefined}>
            <Table.Cell>{day(row)} · {scoreTime(row)}</Table.Cell>
            <Table.Cell wrap>{modDescription(row)}</Table.Cell>
            <Table.Cell numeric>{pp(row.pp)}</Table.Cell>
            <Table.Cell numeric>{acc(row.accuracy)}</Table.Cell>
            <Table.Cell numeric>{row.misses}</Table.Cell>
            <Table.Cell>
              {#if s.id === row.id}This play{:else}
                <Layout kind="line">
                  <Button
                    size="sm"
                    variant={ref?.id === row.id ? 'secondary' : 'outline'}
                    aria-pressed={ref?.id === row.id}
                    onclick={() => compare(row.id)}
                  >
                    Compare
                  </Button>
                  <Button
                    size="sm"
                    variant="ghost"
                    aria-label={'Open attempt ' + day(row) + ' ' + scoreTime(row)}
                    onclick={() => showAttempt(row)}
                  >
                    Open
                  </Button>
                </Layout>
              {/if}
            </Table.Cell>
          </Table.Row>
        {/each}
      </Table.Body>
    </Table.Root>
    {#if history.total > 8}
      <Pager
        page={view.historyPage}
        size={8}
        total={history.total}
        noun="attempts"
        change={(p) => view.attempts(p)}
      />
    {/if}
  {/if}
  <Layout kind="tight">
    <Text size="tiny" tone="muted">Status · {s.status}</Text>
    {#if s.mapHash}<Text size="tiny" tone="muted">Map revision · {s.mapHash}</Text>{/if}
  </Layout>
</Layout>
