<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import {
    Button,
    Checkbox,
    Icon,
    Layout,
    MediaRow,
    Note,
    SearchField,
    LibrarySearch,
    Select,
  } from '@osu-toolbox/ui';
  import type { Viewer, SearchPage, Attempt } from './model';
  import { message, type Player } from './player.svelte';
  import { modes } from './review';
  import { ReplayFilters } from './library.svelte';
  let {
    viewer,
    p,
    filters: root,
    compare = false,
  }: { viewer: Viewer; p: Player; filters: ReplayFilters; compare?: boolean } = $props();
  let detail = $derived(root.detail);
  let filters = $derived(detail?.list ?? root);
  let keep = $state(true);
  let attempt = $state('');
  const criteria = $derived({
    request: filters.request(
      compare ? p.replay?.hash : detail?.map.revision,
      compare ? p.replay?.mode : undefined,
      root.choices,
    ),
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
    if (!compare) void root.collections(viewer);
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
          const { total, items } = await viewer.maps(request);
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
          result = await viewer.search({ ...request, refresh: manual });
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

  function pick(id: string) {
    const choice = result?.rows.find((r) => r.id === id);
    if (choice) void p.load(() => viewer.open(id, choice.source), true);
    attempt = '';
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
</script>

{#if compare}
  <strong>Attempts on this map</strong>
  <SearchField
    label="Search attempts"
    compact
    quick
    placeholder="Player, mods…"
    bind:value={() => filters.query, (v) => filters.update('query', v)}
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
      <Select
        label="Mode"
        options={[
          { label: 'All modes', value: '' },
          ...modes.map((label, i) => ({ label, value: String(i) })),
        ]}
        bind:value={() => filters.mode, (v) => filters.update('mode', v)}
      />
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
            <MediaRow
              compact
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
                  aria-label={'Watch Auto ' + label}
                  onclick={() => {
                    filters.remember(map.revision);
                    void p.preview(map.revision);
                  }}
                >
                  <Icon name="CirclePlay" />Watch Auto
                </Button>
              {/snippet}
            </MediaRow>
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
      {:else if compare}
        <Select
          label="Compare with"
          options={[
            { label: 'Choose second replay', value: '' },
            ...result.rows.map((a) => ({ label: caption(a), value: a.id })),
          ]}
          bind:value={() => attempt, pick}
        />
        <Checkbox label="Keep map time when switching" bind:checked={keep} />
        {#each result.rows as row (row.id)}
          <Button
            variant="row"
            disabled={p.pending}
            onclick={() => p.load(() => viewer.open(row.id, row.source), false, keep)}
          >
            <Icon name="Play" />Watch as A · {caption(row)} · {row.misses} misses
          </Button>
        {/each}
      {:else}
        <Layout kind="tight">
          {#each result.rows as row (row.id)}
            {@const title =
              [row.artist, row.title].filter(Boolean).join(' – ') || row.filename || 'Local replay'}
            <MediaRow
              compact
              heading={title}
              tag={row.difficulty || undefined}
              byline={caption(row)}
            >
              {#snippet metrics()}
                <Note>osu!{row.source} · {modes[row.mode]}{row.filename ? ' · Export' : ''}</Note>
              {/snippet}
              {#snippet actions()}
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
              {/snippet}
            </MediaRow>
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
