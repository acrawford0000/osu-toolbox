<script lang="ts">
  import { onMount, tick, untrack, type Snippet } from 'svelte';
  import {
    BeatmapStats,
    songTitle,
    type BeatmapDetails,
    Button,
    ComparisonFields,
    PlayedFilters,
    FilterPanel,
    CopyAction,
    copyPin,
    Checkbox,
    Icon,
    Layout,
    MediaRow,
    LabelValue as Text,
    Note,
    LibrarySearch,
    ClientSelect,
    SearchPicker,
    profileTask,
    Select,
  } from '@osu-toolbox/ui';
  import {
    distinctNames,
    formatMetric,
    hitCounts,
    playedDifficulty,
    numericInput,
    modOptions,
    recordingFields,
  } from '@osu-toolbox/score-queries';
  import type { Viewer, SearchPage, Attempt, MapChoice } from './model';
  import { message, type Player } from './player.svelte';
  import { modes } from './review';
  import { ReplayCovers, ReplayFilters, replaySortLabels } from './library.svelte';
  const covers = new ReplayCovers();
  let {
    viewer,
    p,
    filters: root,
    compare = false,
    quick = false,
    allowCompare = false,
    targetLabel = 'B',
    compareAction,
    aside,
  }: {
    viewer: Viewer;
    p: Player;
    filters: ReplayFilters;
    compare?: boolean;
    quick?: boolean;
    allowCompare?: boolean;
    targetLabel?: string;
    compareAction?: (mode: number | null) => string;
    aside?: Snippet;
  } = $props();
  let detail = $derived(root.detail);
  let filters = $derived(detail?.list ?? root);
  let keep = $state(true);
  const across = $derived(compare && !quick && root.scope === 'song');
  const broaden = $derived(compare && !quick && root.scope === 'set');
  const exact = $derived(compare && !across && !broaden);
  const comparingStats = $derived(filters.parsed.comparisons.length > 0);
  const recordingScope = $derived(!!(filters.player || filters.origin || filters.hasMods));
  const playedOnly = $derived(comparingStats && filters.auto !== 'only');
  const recordingsOnly = $derived(recordingScope || playedOnly);
  const auto = $derived(
    detail || quick || recordingsOnly ? 'off' : (filters.auto ?? (compare ? 'include' : 'off')),
  );
  const playerOptions = $derived.by(() => {
    // Prefer the library's current spelling. Retain a filter temporarily while
    // the source list is changing, without offering a second casing of it.
    const names = distinctNames([...filters.players, filters.player]);
    return [
      { label: 'All players', value: '' },
      ...names.map((name) => ({ label: name, value: name })),
    ];
  });
  function changeAuto(choice: 'include' | 'only' | 'off') {
    filters.auto = choice;
    filters.first();
  }
  function scope(value: string) {
    if (value === 'song' && !root.query) root.query = p.map?.title ?? '';
    if (value !== 'song' && root.query === p.map?.title) root.query = '';
    root.update('scope', value);
  }
  const criteria = $derived({
    request: {
      ...filters.request(
        detail?.map.revision ?? (exact ? p.replay?.hash : undefined),
        quick ? p.replay?.mode : undefined,
        root.choices,
      ),
      mapset: broaden && !detail ? p.replay?.hash : undefined,
    },
    maps: auto !== 'off' ? filters.cursor.maps : null,
    recordings: auto !== 'only' ? filters.cursor.recordings : null,
    missing:
      !!filters.collection &&
      !copyPin(filters.collection) &&
      !root.choices?.some((c) => c.id === filters.collection),
  });
  const signature = $derived(JSON.stringify(criteria));
  const page = $derived(filters.response?.key === signature ? filters.response : undefined);
  const result = $derived(page?.result);
  const items = $derived.by(() => {
    const rows: (Attempt | MapChoice)[] = [];
    if (!result) return rows;
    const maps = result.maps ?? [];
    let next = 0;
    for (const row of result.rows) {
      rows.push(row);
      if (rows.length % 4 === 3 && next < maps.length) rows.push(maps[next++]!);
    }
    return rows.concat(maps.slice(next));
  });
  let forceRefresh = false;
  let lastRefresh = 0;
  let container = $state<HTMLElement>();
  let input = $state<HTMLInputElement | null>(null);
  $effect(() => {
    if (compare && !quick && targetLabel && input) {
      input.focus();
      input.select();
    }
  });

  onMount(() => {
    if (quick) return;
    if (compare) {
      filters.anchor = undefined;
      root.suggestSong(p.map?.title);
    }
    if (!compare && !filters.anchor) {
      input?.focus();
      input?.select();
    }
    void root.collections(viewer);
  });

  $effect(() => {
    const current = filters;
    if (!result || !current.anchor || !container) return;
    const { id, scroll } = current.anchor;
    current.anchor = undefined;
    let active = true;
    void tick().then(() => {
      if (!active || !container) return;
      const target = Array.from(container.querySelectorAll<HTMLElement>('[data-watch]')).find(
        (el) => el.dataset.watch === id,
      );
      if (target) {
        target.focus({ preventScroll: true });
        window.scrollTo(0, scroll);
      } else input?.focus({ preventScroll: true });
    });
    return () => {
      active = false;
    };
  });

  $effect(() => {
    const current = filters;
    // Identical metadata from a background collection refresh must not cancel a
    // requested inventory refresh or discard an in-flight page.
    const key = signature;
    const { request, maps, recordings, missing } = untrack(() => criteria);
    const refresh = current.refresh;
    if (missing) return;
    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    let catalog: ReturnType<Viewer['maps']> | undefined;
    async function load(retries: number) {
      try {
        const manual = forceRefresh && retries === 0;
        forceRefresh = false;
        if (refresh !== lastRefresh) {
          lastRefresh = refresh;
          covers.refresh(viewer);
        }
        if (maps !== null)
          catalog ??= profileTask('Beatmap search', () =>
            viewer.maps({ ...request, offset: maps }),
          );
        const [plays, choices] = await Promise.allSettled([
          recordings === null
            ? undefined
            : profileTask('Replay search', () => viewer.search({ ...request, refresh: manual })),
          catalog,
        ]);
        if (!active) return;
        // Keep usable recordings available if the map catalog fails and vice versa.
        const history = plays.status === 'fulfilled' ? plays.value : undefined;
        const library = choices.status === 'fulfilled' ? choices.value : undefined;
        if (!history && !library) {
          if (plays.status === 'rejected') throw plays.reason;
          if (choices.status === 'rejected') throw choices.reason;
        }
        if (
          (recordings && history && current.revision !== history.revision) ||
          (maps && library && maps >= library.total)
        ) {
          current.first();
          return;
        }
        const result: SearchPage = history ?? { rows: [], next: null, unavailable: false };
        if (history) {
          current.revision = history.revision;
          current.players = history.players ?? history.rows.map((row) => row.player);
          if (current.player) {
            const selected =
              history.selectedPlayer ??
              current.players.find((name) => name.toLowerCase() === current.player.toLowerCase());
            if (selected && selected !== current.player) {
              current.player = selected;
              return;
            }
          }
        }
        if (library) {
          result.maps = library.items;
          result.total = library.total;
          result.unknown = library.unknown;
          const next = (maps ?? 0) + library.items.length;
          result.mapNext = library.items.length && next < library.total ? next : null;
        }
        current.response = {
          key,
          result,
          warning:
            plays.status === 'rejected'
              ? 'Recordings unavailable. ' + message(plays.reason)
              : choices.status === 'rejected'
                ? 'Auto maps unavailable. ' + message(choices.reason)
                : undefined,
        };
        if (result.indexing && retries < 16)
          timer = setTimeout(() => void load(retries + 1), Math.min(5000, 1000 * (retries + 1)));
      } catch (error) {
        if (active) current.response = { key, error: message(error) };
      }
    }
    timer = setTimeout(
      () => void load(0),
      (request.query || request.comparisons?.length) &&
        !untrack(() => current.response?.key === key)
        ? 220
        : 0,
    );
    return () => {
      active = false;
      clearTimeout(timer);
    };
  });

  function pick(row: Attempt) {
    if (!p.replay) return;
    if (!compare) filters.remember('compare-' + row.id);
    const sibling =
      compare && !quick
        ? { anchor: p.replay.hash, revision: row.hash, across: !broaden }
        : undefined;
    void p.load(() => viewer.open(row.id, row.source), true, undefined, sibling);
  }
  function date(row: Attempt, short: boolean) {
    const t = new Date(row.date);
    return Number.isFinite(t.valueOf())
      ? t.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: short ? undefined : 'short' })
      : '';
  }
  function caption(row: Attempt, short = false) {
    return [
      row.player,
      row.modsDisplay,
      date(row, short),
      'osu!' + row.source,
      row.filename ? 'Exported file' : 'Score history',
    ]
      .filter(Boolean)
      .join(' · ');
  }
  function duration(ms: number | null | undefined, rate: number | null) {
    if (ms == null || !rate) return '—';
    const seconds = Math.floor(ms / rate / 1000);
    return Math.floor(seconds / 60) + ':' + String(seconds % 60).padStart(2, '0');
  }
  const number = new Intl.NumberFormat(undefined, { maximumFractionDigits: 2 });
  function bpm(details: BeatmapDetails, rate: number | null) {
    if (details.bpmMin == null || details.bpmMax == null || !rate) return '—';
    const min = number.format(details.bpmMin * rate);
    const max = number.format(details.bpmMax * rate);
    return min === max ? min : min + '–' + max;
  }
  function results(row: Attempt) {
    const { counts, labels } = hitCounts(row);
    return [
      ...labels.map((grade, i) => ({ grade, count: counts[i] })),
      { grade: 'Miss', count: row.misses },
    ];
  }
  function summary(row: Attempt) {
    return [
      ...(row.pp != null ? [formatMetric(row.pp, 1, ' pp')] : []),
      ...(row.accuracy != null ? [formatMetric(row.accuracy, 2, '%')] : []),
      ...results(row).map(({ grade, count }) => (count ?? '–') + '× ' + grade),
      'Highest combo ' + row.combo + '×',
      ...(row.rawScore != null ? ['Score ' + row.rawScore.toLocaleString()] : []),
    ].join(' · ');
  }
</script>

{#snippet metadata(
  details: BeatmapDetails | null | undefined,
  mode: number | null,
  mapper?: string,
  row?: Attempt,
)}
  {@const stars = row ? row.stars : details?.stars}
  {@const rate = !row
    ? 1
    : row.rate === undefined
      ? row.mods & (64 | 512)
        ? 1.5
        : row.mods & 256
          ? 0.75
          : 1
      : row.rate}
  <Layout kind="row">
    {#if stars != null}
      <Text
        size="tiny"
        tone="accent"
        title={row ? 'Star rating with this play’s mods' : 'No-mod star rating'}
      >
        ★ {formatMetric(stars, 2, '')}
      </Text>
    {/if}
    {#if details}
      <Text
        size="tiny"
        tone="muted"
        title={rate
          ? 'Length at ' +
            number.format(rate) +
            '× speed · Base ' +
            duration(details.lengthMs, 1) +
            ' · ' +
            bpm(details, 1) +
            ' BPM'
          : 'Fixed speed unavailable · Base ' +
            duration(details.lengthMs, 1) +
            ' · ' +
            bpm(details, 1) +
            ' BPM'}
      >
        {duration(details.lengthMs, rate)} · {bpm(details, rate)} BPM
      </Text>
    {/if}
    <Text size="tiny" tone="muted" title={row?.filename ?? undefined}>
      {[mode == null ? undefined : modes[mode], mapper].filter(Boolean).join(' · ')}
    </Text>
  </Layout>
{/snippet}

{#if quick}
  <Select
    label="Compare with"
    compact
    disabled={p.pending || !result?.rows.length}
    options={[
      {
        value: '',
        label: page?.error
          ? 'Open search to retry'
          : !result
            ? 'Finding replays…'
            : !result.rows.length
              ? 'No replays on this difficulty'
              : p.secondary
                ? 'Replace second replay'
                : 'Choose second replay',
      },
      ...(result?.rows ?? []).map((row) => ({
        label: caption(row) + ' · ' + summary(row),
        value: row.id,
      })),
    ]}
    bind:value={
      () => '',
      (id) => {
        const row = result?.rows.find((r) => r.id === id);
        if (row) pick(row);
      }
    }
  />
{:else}
  {#if detail}
    <Layout kind="between">
      <strong>{songTitle(detail.map)} [{detail.map.difficulty}] · Recordings</strong>
      <Button variant="outline" onclick={() => (root.detail = undefined)}>
        <Icon name="ArrowLeft" />Back to beatmaps
      </Button>
    </Layout>
  {/if}
  <LibrarySearch
    compact
    label={detail ? 'Search attempts' : auto === 'only' ? 'Search beatmaps' : 'Search replays'}
    placeholder={auto === 'only' ? 'Song, artist or mapper…' : 'Song, player or mod…'}
    quick
    bind:ref={input}
    bind:value={() => filters.query, (value) => filters.update('query', value)}
    copies
    collections={root.choices}
    bind:collection={() => filters.collection, (v) => filters.update('collection', v)}
  >
    {#snippet controls()}
      <SearchPicker
        compact
        label="Player"
        searchLabel="Search players"
        placeholder="Player name…"
        options={playerOptions}
        disabled={auto === 'only'}
        bind:value={() => filters.player, (v) => filters.update('player', v)}
      />
      <Select
        compact
        label="Mode"
        options={[
          { label: 'All modes', value: '' },
          ...modes.map((label, i) => ({ label, value: String(i) })),
        ]}
        bind:value={() => filters.mode, (v) => filters.update('mode', v)}
      />
      <ClientSelect compact bind:value={() => filters.source, (v) => filters.update('source', v)} />
      {#if auto !== 'only'}
        <Layout kind="field-action">
          <Select
            compact
            label="Sort by"
            options={Object.entries(replaySortLabels).map(([value, labels]) => ({
              value,
              label:
                labels[
                  (value === filters.order.by ? filters.order.ascending : value === 'misses')
                    ? 1
                    : 0
                ],
            }))}
            bind:value={() => filters.order.by, (by) => filters.sort(by)}
          />
          <Button
            variant="outline"
            aria-label={filters.order.ascending ? 'Sort descending' : 'Sort ascending'}
            onclick={() => filters.sort(filters.order.by, !filters.order.ascending)}
          >
            <Icon name={filters.order.ascending ? 'ArrowUp' : 'ArrowDown'} />
          </Button>
        </Layout>
      {:else}
        <Note>Auto generates inputs without saving a score.</Note>
      {/if}
    {/snippet}
    {#snippet additional(collectionPicker)}
      <FilterPanel
        variant="outline"
        size="sm"
        bind:open={filters.more}
        active={!!(
          comparingStats ||
          filters.hasMods ||
          filters.collection ||
          filters.origin ||
          (compare && !across && !detail)
        )}
      >
        {#snippet toolbar(toggle)}
          <Layout kind="between">
            <Layout kind="row">
              {#if !detail}
                <Checkbox
                  label="Include Auto maps"
                  disabled={recordingsOnly}
                  bind:checked={() => auto !== 'off', (v) => changeAuto(v ? 'include' : 'off')}
                />
                <Checkbox
                  label="Auto only"
                  disabled={recordingScope}
                  bind:checked={() => auto === 'only', (v) => changeAuto(v ? 'only' : 'include')}
                />
              {/if}
              {@render toggle()}
              {#if auto === 'only' && comparingStats}
                <Text size="tiny" tone="muted">Base difficulty · Native mode, no mods</Text>
              {:else if filters.hasMods && !detail}
                <Text size="tiny" tone="muted">Mod filters limit results to recordings.</Text>
              {:else if playedOnly && !detail && !recordingScope}
                <Text size="tiny" tone="muted">
                  Played difficulty · Choose Auto only for base values.
                </Text>
              {:else if recordingsOnly && !detail}
                <Text size="tiny" tone="muted">
                  Choose All players and All recordings to include Auto.
                </Text>
              {/if}
            </Layout>
            <Button
              size="sm"
              variant="ghost"
              onclick={() => {
                filters.reset();
                input?.focus();
              }}
            >
              <Icon name="RotateCcw" />Reset filters
            </Button>
          </Layout>
        {/snippet}
        {#snippet children(close)}
          <Layout kind="row">
            {@render collectionPicker()}
            {#if compare && !detail}
              <Select
                label="Difficulty"
                options={[
                  { label: 'Across mapsets · align audio', value: 'song' },
                  { label: 'Entire mapset', value: 'set' },
                  { label: 'This difficulty', value: 'exact' },
                ]}
                bind:value={() => root.scope, scope}
              />
            {/if}
            {#if auto !== 'only'}
              <Select
                label="Recordings"
                options={[
                  { label: 'All recordings', value: '' },
                  { label: 'Score history', value: 'history' },
                  { label: 'Exported files', value: 'exports' },
                ]}
                bind:value={() => filters.origin, (v) => filters.update('origin', v)}
              />
              <Button
                size="sm"
                variant="outline"
                onclick={() => {
                  forceRefresh = true;
                  filters.first();
                  filters.refresh++;
                  window.dispatchEvent(new Event('toolbox-copies-changed'));
                  void root.collections(viewer);
                }}
              >
                <Icon name="RefreshCw" />Refresh
              </Button>
            {/if}
            {#if auto !== 'off'}
              <Button
                size="sm"
                variant="outline"
                disabled={root.scanning}
                onclick={() => root.scan(viewer)}
              >
                <Icon name="RefreshCw" />{root.scanning ? 'Refreshing…' : 'Refresh beatmaps'}
              </Button>
            {/if}
          </Layout>
          {#if compare && !detail}
            {#if across}
              <Note>Different audio opens a waveform check. A supplies the music.</Note>
            {:else if broaden}
              <Note>Other difficulties in this set need the same audio file and offset.</Note>
            {:else}
              <Checkbox label="Keep map time when switching A" bind:checked={keep} />
            {/if}
          {/if}
          {#if auto === 'only'}
            <Note>Search base difficulty without mods. Try ar&gt;9 or stars&gt;5.</Note>
            <ComparisonFields
              fields={recordingFields}
              model={numericInput}
              bind:query={() => filters.query, (value) => filters.update('query', value)}
            />
          {:else}
            <PlayedFilters
              mods={modOptions(
                [],
                filters.mods.anyFun
                  ? () => {
                      filters.mods = { ...filters.mods, anyFun: false };
                      filters.first();
                    }
                  : undefined,
              )}
              bind:selection={
                () => filters.mods,
                (value) => {
                  filters.mods = value;
                  filters.first();
                }
              }
              fields={recordingFields}
              model={numericInput}
              bind:query={() => filters.query, (value) => filters.update('query', value)}
            />
          {/if}
          <Layout kind="actions"><Button variant="outline" onclick={close}>Done</Button></Layout>
        {/snippet}
      </FilterPanel>
    {/snippet}
  </LibrarySearch>
  {#if root.issue}<Note live>{root.issue}</Note>{/if}
  {#snippet resultsList()}
    <section aria-label={compare ? 'Matching attempts' : 'Search results'} bind:this={container}>
      <Layout kind="stack">
        {#if criteria.missing}
          <Note live>Choose an available collection to search.</Note>
        {:else if !page}
          <Note live>{auto === 'only' ? 'Searching beatmaps…' : 'Searching local replays…'}</Note>
        {:else if page.error}
          <Note live>{page.error}</Note>
          {#if auto !== 'off'}<Note>
              Add game folders in Global Settings. Choose More filters, then Refresh beatmaps.
            </Note>{/if}
          <Button
            variant="outline"
            onclick={() => {
              filters.refresh++;
              void root.collections(viewer);
            }}
          >
            Try again
          </Button>
        {:else if result}
          {#if page.warning}<Note live>{page.warning}</Note>{/if}
          {#if auto === 'only' && result.unknown}
            <Note live>
              {result.unknown.toLocaleString()} skipped for missing base values. In Beatmap Explorer,
              choose Filters → Index base difficulty.
            </Note>
          {/if}
          {#if result.indexing}<Note live>
              Finding exported files in the background. Results will update as they become
              available.
            </Note>{/if}
          {#if result.unavailable}
            <Note live>
              Some recordings may be missing. Check your game folders and rescan scores in Score
              Explorer.
            </Note>
          {/if}
          {#if !items.length}
            {#if !result.indexing}
              <Note live>
                {result.next !== null
                  ? 'No playable files in this group. Continue to the next group.'
                  : auto === 'only'
                    ? filters.query || filters.collection || filters.mode || filters.source
                      ? 'No matching beatmaps. Try resetting the filters.'
                      : 'Add a game folder in Global Settings. Choose More filters, then Refresh beatmaps. No score import is needed.'
                    : filters.query ||
                        filters.source ||
                        filters.mode ||
                        filters.origin ||
                        filters.player ||
                        filters.collection ||
                        detail ||
                        compare ||
                        filters.pages.length > 1
                      ? auto === 'include'
                        ? 'No matching recordings or Auto maps.'
                        : 'No matching local replays.'
                      : 'No local replays found. Add your game folders in Global Settings and scan your scores in Score Explorer, or open an .osr file.'}
              </Note>
            {/if}
          {:else}
            <Layout kind="between">
              <Note live>
                <strong>{items.length} {items.length === 1 ? 'result' : 'results'}</strong>
                {#if filters.pages.length > 1 || result.next != null || result.mapNext != null}
                  on this page{/if}
                {#if auto === 'only' && result.total != null}
                  · {result.total.toLocaleString()} difficulties{/if}
                {#if compare && !detail}
                  · {across ? 'All mapsets' : broaden ? 'Entire mapset' : 'This difficulty'}{/if}
              </Note>
              {#if compare}
                <Text size="small" tone="muted">
                  Choosing for <Text tone="accent">{targetLabel}</Text>
                </Text>
              {/if}
            </Layout>
            <Layout kind="tight">
              {#each items as row ('revision' in row ? 'auto-' + row.revision : row.id)}
                {@const map = 'revision' in row ? row : undefined}
                {@const play = 'id' in row ? row : undefined}
                {@const hash = 'revision' in row ? row.revision : row.hash}
                {@const title =
                  [row.artist, songTitle(row)].filter(Boolean).join(' – ') ||
                  play?.filename ||
                  (map ? 'Untitled' : 'Local replay')}
                {@const label = title + ' [' + row.difficulty + ']'}
                {@const action = compareAction?.(row.mode) ?? 'Use as ' + targetLabel}
                <div {@attach covers.observe(viewer, hash)}>
                  <MediaRow
                    compact
                    spacedMetrics="scores"
                    src={covers.images[hash]}
                    heading={title}
                    tag={row.difficulty || undefined}
                    byline={play
                      ? caption(play, true)
                      : [
                          'Auto',
                          row.mapper ? 'Mapped by ' + row.mapper : '',
                          ...new Set(map?.installations.map((i) => 'osu!' + i.split('-')[0])),
                        ]
                          .filter(Boolean)
                          .join(' · ')}
                  >
                    {@render metadata(covers.details[hash], row.mode, play?.mapper, play)}
                    {#snippet metrics()}
                      <BeatmapStats
                        compact={covers.details[hash]}
                        adjust={play ? (base) => playedDifficulty(base, play) : undefined}
                      />
                      {#if play}
                        <Layout kind="tight">
                          <Layout kind="row">
                            {#if play.rawScore != null}
                              <Text size="tiny">
                                <Text size="tiny" tone="muted">Score</Text>
                                <strong>{play.rawScore.toLocaleString()}</strong>
                              </Text>
                            {/if}
                            <Text size="tiny">
                              <Text size="tiny" tone="muted">Highest combo</Text>
                              <strong>{play.combo}×</strong>
                            </Text>
                          </Layout>
                          <Layout kind="row">
                            {#each results(play) as stat (stat.grade)}
                              {@const miss = stat.grade === 'Miss' && stat.count}
                              <Text size="tiny" tone={miss ? 'negative' : undefined}>
                                <strong>{stat.count ?? '–'}×</strong>
                                <Text size="tiny" tone={miss ? 'negative' : 'muted'}>
                                  {stat.grade}
                                </Text>
                              </Text>
                            {/each}
                          </Layout>
                        </Layout>
                        <Layout kind="tight">
                          <Text size="tiny" tone="muted">Accuracy</Text>
                          <Text
                            size={play.accuracy == null ? 'small' : 'large'}
                            tone={play.accuracy == null ? 'muted' : undefined}
                            title={play.accuracy == null
                              ? 'Accuracy unavailable for this recording'
                              : undefined}
                          >
                            {play.accuracy == null
                              ? 'Unavailable'
                              : formatMetric(play.accuracy, 2, '%')}
                          </Text>
                        </Layout>
                        <Layout kind="tight">
                          <Text size="tiny" tone="muted">Performance</Text>
                          <Text
                            size={play.pp == null ? 'small' : 'large'}
                            tone={play.pp == null ? 'muted' : 'accent'}
                            title={play.pp == null
                              ? 'PP unavailable. No matching score with a current calculation.'
                              : 'Play PP from the selected Score Explorer calculator'}
                          >
                            {play.pp == null ? 'PP unavailable' : formatMetric(play.pp, 1, ' pp')}
                          </Text>
                        </Layout>
                      {:else if map}
                        <Text size="small" tone="muted">Auto · Generated inputs</Text>
                        <Button
                          size="sm"
                          variant="ghost"
                          data-watch={'list-' + hash}
                          aria-label={'Find recordings for ' + label}
                          onclick={() => {
                            filters.recordings(map);
                            input?.focus();
                          }}
                        >
                          Recordings
                        </Button>
                      {/if}
                    {/snippet}
                    {#snippet actions()}
                      <CopyAction {hash} {label} />
                      {#if map}
                        <Button
                          size="sm"
                          variant="outline"
                          data-watch={hash}
                          disabled={p.pending}
                          aria-label={(compare
                            ? 'Watch Auto as ' + targetLabel + ' · '
                            : 'Watch Auto ') + label}
                          onclick={() => {
                            if (!compare) filters.remember(hash);
                            void p.preview(hash, compare, compare);
                          }}
                        >
                          <Icon name="CirclePlay" />{compare
                            ? 'Auto as ' + targetLabel
                            : 'Watch Auto'}
                        </Button>
                      {:else if play}
                        {#if exact && p.replay?.mode === play.mode}
                          <Button
                            variant="ghost"
                            size="sm"
                            disabled={p.pending}
                            aria-label={'Watch as A · ' + caption(play)}
                            onclick={() =>
                              p.load(() => viewer.open(play.id, play.source), false, keep)}
                          >
                            Watch as A
                          </Button>
                        {/if}
                        {#if compare || (allowCompare && p.replay && p.map && p.replay.mode === play.mode && p.replay.hash.toLowerCase() === play.hash.toLowerCase())}
                          <Button
                            variant={compare ? 'outline' : 'ghost'}
                            size="sm"
                            disabled={p.pending}
                            data-watch={'compare-' + play.id}
                            aria-label={action + ' · ' + play.difficulty + ' · ' + caption(play)}
                            onclick={() => pick(play)}
                          >
                            <Icon
                              name={action.startsWith('Pop out') ? 'ArrowUpRight' : 'Plus'}
                            />{action}
                          </Button>
                        {/if}
                        {#if !compare}
                          <Button
                            variant="outline"
                            size="sm"
                            aria-label={'Watch ' + title + ' ' + caption(play)}
                            disabled={p.pending}
                            data-watch={play.id}
                            onclick={() => {
                              filters.remember(play.id);
                              void p.load(() => viewer.open(play.id, play.source));
                            }}
                          >
                            <Icon name="CirclePlay" />Watch
                          </Button>
                        {/if}
                      {/if}
                    {/snippet}
                  </MediaRow>
                </div>
              {/each}
            </Layout>
          {/if}
          {#if filters.pages.length > 1 || result.next != null || result.mapNext != null}
            <Layout kind="between">
              <Note live>Page {filters.pages.length}</Note>
              <Layout kind="row">
                <Button
                  variant="outline"
                  size="sm"
                  disabled={filters.pages.length === 1}
                  onclick={() => filters.pages.pop()}
                >
                  Previous
                </Button>
                <Button
                  variant="outline"
                  size="sm"
                  disabled={result.next == null && result.mapNext == null}
                  onclick={() => filters.next(result)}
                >
                  Next
                </Button>
              </Layout>
            </Layout>
          {/if}
        {/if}
      </Layout>
    </section>
  {/snippet}
  {#if aside && p.replay && p.map}
    <Layout kind="inspector">
      {@render resultsList()}
      {@render aside()}
    </Layout>
  {:else}
    {@render resultsList()}
  {/if}
{/if}
