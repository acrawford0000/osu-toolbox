<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import {
    Button,
    Checkbox,
    Icon,
    Layout,
    MediaRow,
    LabelValue as Text,
    Note,
    LibrarySearch,
    profileTask,
    Select,
  } from '@osu-toolbox/ui';
  import { formatMetric, hitCounts } from '@osu-toolbox/score-queries';
  import type { Viewer, SearchPage, Attempt } from './model';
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
  }: {
    viewer: Viewer;
    p: Player;
    filters: ReplayFilters;
    compare?: boolean;
    quick?: boolean;
    allowCompare?: boolean;
  } = $props();
  let detail = $derived(root.detail);
  let filters = $derived(detail?.list ?? root);
  let keep = $state(true);
  const across = $derived(compare && root.scope === 'song');
  const broaden = $derived(compare && root.scope === 'set');
  function scope(value: string) {
    if (value === 'song' && !root.query) root.query = p.map?.title ?? '';
    if (value !== 'song' && root.query === p.map?.title) root.query = '';
    root.mode = '';
    root.maps = false;
    root.detail = undefined;
    root.update('scope', value);
  }
  const criteria = $derived({
    request: {
      ...filters.request(
        compare && !broaden && !across ? p.replay?.hash : detail?.map.revision,
        compare && !across && (!broaden || !filters.mode) ? p.replay?.mode : undefined,
        root.choices,
      ),
      mapset: broaden ? p.replay?.hash : undefined,
    },
    maps: filters.maps,
    missing: !!filters.collection && !root.choices?.some((c) => c.id === filters.collection),
  });
  const signature = $derived(JSON.stringify(criteria));
  const page = $derived(filters.response?.key === signature ? filters.response : undefined);
  const result = $derived(page?.result);
  let forceRefresh = false;
  let container = $state<HTMLElement>();
  let input = $state<HTMLInputElement | null>(null);

  onMount(() => {
    if (!quick) void root.collections(viewer);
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
    const { request, maps, missing } = untrack(() => criteria);
    void current.refresh;
    if (missing) return;
    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    async function load(retries: number) {
      const { offset } = request;
      try {
        let result: SearchPage;
        if (maps) {
          const { total, items } = await profileTask('Beatmap search', () => viewer.maps(request));
          if (!active) return;
          if (offset && offset >= total) {
            current.first();
            return;
          }
          const next = offset + items.length;
          result = {
            maps: items,
            total,
            rows: [],
            next: items.length && next < total ? next : null,
            unavailable: false,
          };
        } else {
          const manual = forceRefresh && retries === 0;
          forceRefresh = false;
          result = await profileTask('Replay search', () =>
            viewer.search({ ...request, refresh: manual }),
          );
          if (!active) return;
          if (offset && current.revision !== result.revision) {
            current.first();
            return;
          }
          current.revision = result.revision;
        }
        current.response = { key, result };
        if (result.indexing && retries < 16)
          timer = setTimeout(() => void load(retries + 1), Math.min(5000, 1000 * (retries + 1)));
      } catch (error) {
        if (active) current.response = { key, error: message(error) };
      }
    }
    timer = setTimeout(
      () => void load(0),
      request.query && !untrack(() => current.response?.key === key) ? 220 : 0,
    );
    return () => {
      active = false;
      clearTimeout(timer);
    };
  });

  function pick(row: Attempt) {
    if (!p.replay) return;
    const sibling =
      broaden || across ? { anchor: p.replay.hash, revision: row.hash, across } : undefined;
    void p.load(() => viewer.open(row.id, row.source), true, undefined, sibling);
  }
  function date(row: Attempt) {
    const t = new Date(row.date);
    return Number.isFinite(t.valueOf())
      ? t.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })
      : '';
  }
  function caption(row: Attempt) {
    return [row.player, row.modsDisplay, date(row)].filter(Boolean).join(' · ');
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
        label: caption(row) + ' · ' + summary(row) + ' · osu!' + row.source,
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
      <strong>{detail.map.title} [{detail.map.difficulty}] · Recordings</strong>
      <Button variant="outline" onclick={() => (root.detail = undefined)}>
        <Icon name="ArrowLeft" />Back to beatmaps
      </Button>
    </Layout>
  {/if}
  <LibrarySearch
    label={detail ? 'Search attempts' : filters.maps ? 'Search beatmaps' : 'Search replays'}
    placeholder={filters.maps
      ? 'Song, artist, difficulty, mapper or checksum…'
      : 'Song, artist, difficulty, player, mods or file name…'}
    quick
    bind:ref={input}
    bind:value={() => filters.query, (value) => filters.update('query', value)}
    collections={root.choices}
    bind:collection={() => filters.collection, (v) => filters.update('collection', v)}
  >
    {#snippet controls()}
      <Select
        label="Game client"
        options={[
          { label: 'All installations', value: '' },
          { label: 'osu!stable', value: 'stable' },
          { label: 'osu!lazer', value: 'lazer' },
        ]}
        bind:value={() => filters.source, (v) => filters.update('source', v)}
      />
      {#if compare && !detail}
        <Select
          label="Difficulty"
          options={[
            { label: 'This difficulty', value: 'exact' },
            { label: 'Entire mapset', value: 'set' },
            { label: 'Across mapsets · align audio', value: 'song' },
          ]}
          bind:value={() => root.scope, scope}
        />
      {/if}
      {#if !compare || across || broaden}
        <Select
          label="Mode"
          options={[
            { label: broaden ? 'Same as A' : 'All modes', value: '' },
            ...modes.map((label, i) => ({ label, value: String(i) })),
          ]}
          bind:value={() => filters.mode, (v) => filters.update('mode', v)}
        />
      {/if}
    {/snippet}
  </LibrarySearch>
  <Layout kind="between">
    <Layout kind="row">
      {#if !detail}
        <Checkbox
          label="Show maps without replays"
          bind:checked={
            () => filters.maps,
            (v) => {
              if (v && compare && !across) scope('song');
              filters.maps = v;
              filters.first();
            }
          }
        />
      {/if}
      {#if !filters.maps}
        <Select
          label="Recordings"
          compact
          options={[
            { label: 'All recordings', value: '' },
            { label: 'Score history', value: 'history' },
            { label: 'Exported files', value: 'exports' },
          ]}
          bind:value={() => filters.origin, (v) => filters.update('origin', v)}
        />
        <Layout kind="pair">
          <Select
            label="Sort by"
            compact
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
        <Note>
          Browse all installed difficulties. Auto generates a preview without saving a score.
        </Note>
      {/if}
    </Layout>
    <Layout kind="row">
      <Button variant="ghost" onclick={() => filters.reset()}>Reset filters</Button>
      <Button
        variant="outline"
        disabled={root.scanning}
        onclick={() => {
          if (filters.maps) void root.scan(viewer);
          else {
            forceRefresh = true;
            filters.first();
            filters.refresh++;
            void root.collections(viewer);
          }
        }}
      >
        <Icon name="RefreshCw" />{root.scanning
          ? 'Refreshing…'
          : filters.maps
            ? 'Refresh beatmaps'
            : 'Refresh'}
      </Button>
    </Layout>
  </Layout>
  {#if root.issue}<Note live>{root.issue}</Note>{/if}
  {#if compare}
    {#if across}<Note>
        Search any installed song or mode. Different audio opens a waveform check before replacing
        B. A supplies the music. A single offset can’t fix a different arrangement or tempo.
      </Note>
    {:else if broaden}<Note>
        Other installed difficulties open in split view and follow A’s music. Both need the same
        audio file and offset.
      </Note>
    {:else}<Checkbox label="Keep map time when switching A" bind:checked={keep} />{/if}
  {/if}
  <section aria-label={compare ? 'Matching attempts' : 'Search results'} bind:this={container}>
    <Layout kind="stack">
      {#if criteria.missing}
        <Note live>Choose an available collection to search.</Note>
      {:else if !page}
        <Note live>{filters.maps ? 'Searching beatmaps…' : 'Searching local replays…'}</Note>
      {:else if page.error}
        <Note live>{page.error}</Note>
        {#if filters.maps}<Note>
            Add game folders in Global Settings and choose Refresh beatmaps to index them here.
          </Note>{/if}
        <Button
          variant="outline"
          onclick={() => {
            filters.refresh++;
            if (!compare) void root.collections(viewer);
          }}
        >
          Try again
        </Button>
      {:else if result}
        {#if result.indexing}<Note live>
            Finding exported files in the background. Results will update as they become available.
          </Note>{/if}
        {#if result.unavailable}
          <Note live>
            Some recordings may be missing. Check your game folders and rescan scores in Score
            Explorer.
          </Note>
        {/if}
        {#if result.maps}
          <Note live>{result.total?.toLocaleString()} difficulties</Note>
          <Layout kind="tight">
            {#each result.maps as map (map.revision)}
              {@const title = [map.artist, map.title].filter(Boolean).join(' – ') || 'Untitled'}
              {@const label = title + ' [' + map.difficulty + ']'}
              <div {@attach covers.observe(viewer, map.revision)}>
                <MediaRow
                  compact
                  src={covers.images[map.revision]}
                  heading={title}
                  tag={map.difficulty || undefined}
                  byline={map.mapper ? 'Mapped by ' + map.mapper : 'Unknown mapper'}
                >
                  {#snippet metrics()}
                    <Note>
                      {[...new Set(map.installations.map((i) => 'osu!' + i.split('-')[0]))].join(
                        ' · ',
                      )}{map.mode != null ? ' · ' + modes[map.mode] : ''}
                    </Note>
                  {/snippet}
                  {#snippet actions()}
                    <Button
                      size="sm"
                      variant="ghost"
                      data-watch={'list-' + map.revision}
                      aria-label={'Find recordings for ' + label}
                      onclick={() => filters.recordings(map)}
                    >
                      Recordings
                    </Button>
                    <Button
                      size="sm"
                      variant="outline"
                      data-watch={map.revision}
                      disabled={p.pending}
                      aria-label={(compare ? 'Watch Auto as B · ' : 'Watch Auto ') + label}
                      onclick={() => {
                        filters.remember(map.revision);
                        void p.preview(map.revision, compare, compare);
                      }}
                    >
                      <Icon name="CirclePlay" />{compare ? 'Watch Auto as B' : 'Watch Auto'}
                    </Button>
                  {/snippet}
                </MediaRow>
              </div>
            {:else}
              <Note live>
                {filters.query || filters.collection || filters.mode || filters.source
                  ? 'No matching beatmaps. Try resetting the filters.'
                  : 'Add a game folder in Global Settings, then refresh beatmaps. No score import is needed.'}
              </Note>
            {/each}
          </Layout>
        {:else if !result.rows.length}
          {#if !result.indexing}<Note live>
              {result.next !== null
                ? 'No playable files in this group. Continue to the next group.'
                : filters.query ||
                    filters.source ||
                    filters.mode ||
                    filters.origin ||
                    filters.collection ||
                    detail ||
                    compare ||
                    filters.pages.length > 1
                  ? 'No matching local replays.'
                  : 'No local replays found. Add your game folders in Global Settings and scan your scores in Score Explorer, or open an .osr file.'}
            </Note>{/if}
        {:else}
          <Layout kind="tight">
            {#each result.rows as row (row.id)}
              {@const title =
                [row.artist, row.title].filter(Boolean).join(' – ') ||
                row.filename ||
                'Local replay'}
              <div {@attach covers.observe(viewer, row.hash)}>
                <MediaRow
                  compact
                  spacedMetrics="wide"
                  src={covers.images[row.hash]}
                  heading={row.title && row.artist ? row.title + ' – ' + row.artist : title}
                  tag={row.difficulty || undefined}
                  byline={caption(row)}
                >
                  <Layout kind="row">
                    {#if row.stars != null}
                      <Text size="tiny" tone="accent" title="Star rating with this play’s mods">
                        ★ {formatMetric(row.stars, 2, '')}
                      </Text>
                    {/if}
                    <Text size="tiny" tone="muted" title={row.filename ?? undefined}>
                      osu!{row.source} · {modes[row.mode]} · {row.filename
                        ? 'Exported file'
                        : 'Score history'}
                    </Text>
                  </Layout>
                  {#snippet metrics()}
                    <Layout kind="tight">
                      <Layout kind="row">
                        {#if row.rawScore != null}
                          <Text size="small">
                            <Text size="small" tone="muted">Score</Text>
                            <strong>{row.rawScore.toLocaleString()}</strong>
                          </Text>
                        {/if}
                        <Text size="small">
                          <Text size="small" tone="muted">Highest combo</Text>
                          <strong>{row.combo}×</strong>
                        </Text>
                      </Layout>
                      <Layout kind="row">
                        {#each results(row) as stat (stat.grade)}
                          {@const miss = stat.grade === 'Miss' && stat.count}
                          <Text size="small" tone={miss ? 'negative' : undefined}>
                            <strong>{stat.count ?? '–'}×</strong>
                            <Text size="tiny" tone={miss ? 'negative' : 'muted'}>{stat.grade}</Text>
                          </Text>
                        {/each}
                      </Layout>
                    </Layout>
                    <Layout kind="tight">
                      <Text size="tiny" tone="muted">Accuracy</Text>
                      <Text
                        size={row.accuracy == null ? 'small' : 'large'}
                        tone={row.accuracy == null ? 'muted' : undefined}
                        title={row.accuracy == null
                          ? 'Accuracy unavailable for this recording'
                          : undefined}
                      >
                        {row.accuracy == null ? 'Unavailable' : formatMetric(row.accuracy, 2, '%')}
                      </Text>
                    </Layout>
                    <Layout kind="tight">
                      <Text size="tiny" tone="muted">Performance</Text>
                      <Text
                        size={row.pp == null ? 'small' : 'large'}
                        tone={row.pp == null ? 'muted' : 'accent'}
                        title={row.pp == null
                          ? 'PP unavailable. No matching score with a current calculation.'
                          : 'Play PP from the selected Score Explorer calculator'}
                      >
                        {row.pp == null ? 'PP unavailable' : formatMetric(row.pp, 1, ' pp')}
                      </Text>
                    </Layout>
                  {/snippet}
                  {#snippet actions()}
                    {#if compare}
                      {#if !broaden && !across}
                        <Button
                          variant="ghost"
                          size="sm"
                          disabled={p.pending}
                          aria-label={'Watch as A · ' + caption(row)}
                          onclick={() => p.load(() => viewer.open(row.id, row.source), false, keep)}
                        >
                          Watch as A
                        </Button>
                      {/if}
                      <Button
                        size="sm"
                        disabled={p.pending}
                        aria-label={'Use as B · ' + row.difficulty + ' · ' + caption(row)}
                        onclick={() => pick(row)}
                      >
                        Use as B
                      </Button>
                    {:else}
                      {#if allowCompare && p.replay && p.map && p.replay.mode === row.mode && p.replay.hash.toLowerCase() === row.hash.toLowerCase()}
                        <Button
                          size="sm"
                          variant="ghost"
                          disabled={p.pending}
                          aria-label={'Use as B · ' + caption(row)}
                          onclick={() => pick(row)}
                        >
                          Use as B
                        </Button>
                      {/if}
                      <Button
                        variant="outline"
                        size="sm"
                        aria-label={'Watch ' + title + ' ' + caption(row)}
                        disabled={p.pending}
                        data-watch={row.id}
                        onclick={() => {
                          filters.remember(row.id);
                          void p.load(() => viewer.open(row.id, row.source));
                        }}
                      >
                        <Icon name="CirclePlay" />Watch
                      </Button>
                    {/if}
                  {/snippet}
                </MediaRow>
              </div>
            {/each}
          </Layout>
        {/if}
        {#if filters.pages.length > 1 || result.next !== null}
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
                disabled={result.next === null}
                onclick={() => {
                  if (result?.next != null) filters.pages.push(result.next);
                }}
              >
                Next
              </Button>
            </Layout>
          </Layout>
        {/if}
      {/if}
    </Layout>
  </section>
{/if}
