<script lang="ts">
  import {
    Button,
    Checkbox,
    Icon,
    Layout,
    MediaRow,
    Note,
    SearchField,
    Select,
  } from '@osu-toolbox/ui';
  import type { Viewer, SearchPage, Attempt } from './model';
  import { message, type Player } from './player.svelte';
  import { modes } from './review';
  import { ReplayFilters } from './library.svelte';
  let {
    viewer,
    p,
    filters,
    compare = false,
  }: { viewer: Viewer; p: Player; filters: ReplayFilters; compare?: boolean } = $props();
  let keep = $state(true);
  let attempt = $state('');
  let criteria = $derived({
    ...filters.request(compare ? p.replay?.hash : undefined, compare ? p.replay?.mode : undefined),
    refresh: filters.refresh,
  });
  let response = $state.raw<{ key: typeof criteria; result?: SearchPage; error?: string }>();
  let page = $derived(response?.key === criteria ? response : undefined);
  let result = $derived(page?.result);

  let forceRefresh = false;

  $effect(() => {
    const key = criteria;
    const manual = forceRefresh;
    forceRefresh = false;
    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    async function load(retries: number) {
      const { query, kind, hash, mode, origin, offset } = key;
      try {
        const result = await viewer.search({
          query,
          kind,
          hash,
          mode,
          origin,
          offset,
          refresh: manual && retries === 0,
        });
        if (!active) return;
        // Completed exports can change all subsequent offsets. Never append
        // results from the old inventory to pages calculated against a new one.
        if (offset && filters.revision !== result.revision) {
          filters.pages = [0];
          return;
        }
        filters.revision = result.revision;
        response = { key, result };
        if (result.indexing && retries < 16)
          timer = setTimeout(() => void load(retries + 1), Math.min(5000, 1000 * (retries + 1)));
      } catch (error) {
        if (active) response = { key, error: message(error) };
      }
    }
    timer = setTimeout(() => void load(0), key.query ? 220 : 0);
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

{#snippet search()}
  <SearchField
    label={compare ? 'Search attempts' : 'Search replays'}
    compact={compare}
    quick
    placeholder={compare ? 'Player, mods…' : 'Song, artist, difficulty, player, mods or file name…'}
    bind:value={() => filters.query, (v) => filters.update('query', v)}
  />
{/snippet}
{#if compare}
  <strong>Attempts on this map</strong>
  {@render search()}
{:else}
  <Layout kind="atlas-controls">
    {@render search()}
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
      label="Recordings"
      options={[
        { label: 'All recordings', value: '' },
        { label: 'Score history', value: 'history' },
        { label: 'Exported files', value: 'exports' },
      ]}
      bind:value={() => filters.origin, (v) => filters.update('origin', v)}
    />
    <Layout kind="field-action">
      <Select
        label="Mode"
        options={[
          { label: 'All modes', value: '' },
          ...modes.map((label, i) => ({ label, value: String(i) })),
        ]}
        bind:value={() => filters.mode, (v) => filters.update('mode', v)}
      />
      <Button
        variant="outline"
        onclick={() => {
          forceRefresh = true;
          filters.pages = [0];
          filters.refresh++;
        }}
      >
        <Icon name="RefreshCw" />Refresh
      </Button>
    </Layout>
  </Layout>
{/if}
{#if !page}
  <Note live>Searching local replays…</Note>
{:else if page.error}
  <Note live>{page.error}</Note>
  <Button variant="outline" onclick={() => filters.refresh++}>Try again</Button>
{:else if result}
  {#if result.indexing}<Note live>
      Finding exported files in the background. Results will update as they become available.
    </Note>{/if}
  {#if result.unavailable}
    <Note live>
      Some recordings may be missing. Check your game folders and rescan scores in Score Explorer.
    </Note>
  {/if}
  {#if !result.rows.length}
    {#if !result.indexing}<Note live>
        {result.next !== null
          ? 'No playable files in this group. Continue to the next group.'
          : filters.query ||
              filters.source ||
              filters.mode ||
              filters.origin ||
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
        <MediaRow compact heading={title} tag={row.difficulty || undefined} byline={caption(row)}>
          {#snippet metrics()}
            <Note>osu!{row.source} · {modes[row.mode]}{row.filename ? ' · Export' : ''}</Note>
          {/snippet}
          {#snippet actions()}
            <Button
              variant="outline"
              size="sm"
              aria-label={'Watch ' + title + ' ' + caption(row)}
              disabled={p.pending}
              onclick={() => p.load(() => viewer.open(row.id, row.source))}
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
