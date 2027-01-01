<script lang="ts" module>
  // Remember the last view across shell changes, separately from the playing queue.
  const filter = $state({ search: '', collection: '', client: '', page: 0 });
  const pageSize = 12;
</script>

<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import {
    type CollectionInfo,
    type MusicFolders,
    type MusicLibrary,
    type SongPage,
  } from '../music';
  import { Button } from './ui/button';
  import LibrarySearch from './LibrarySearch.svelte';
  import Icon from './Icon.svelte';
  import Note from './Note.svelte';
  import Pager from './Pager.svelte';
  import StateView from './StateView.svelte';
  import { playback } from './playback.svelte';
  import { songTitle } from '../song-titles.svelte';

  let { library, done }: { library: MusicLibrary; done: () => void } = $props();
  let collections = $state.raw<CollectionInfo[]>();
  let results = $state.raw<SongPage>();
  let selected = $derived(collections?.find((item) => item.id === filter.collection));
  let loading = $state(true);
  let folders = $state.raw<MusicFolders>();
  let readingFolders = $state(false);
  let busy = $derived(playback.scanning);
  let filtered = $derived(!!(filter.search.trim() || filter.collection));
  let folderRequest = 0;
  let message = $state('');
  let failure = $state('');
  let search = $state<HTMLInputElement | null>(null);
  let sequence = 0;
  let debounce: ReturnType<typeof setTimeout> | undefined;
  let active = true;

  // A scan can finish in another view. Drop stale pages and resolve the selection again.
  function syncLibrary() {
    playback.revision;
    untrack(() => {
      void readFolders();
      void load(true);
    });
  }
  $effect(syncLibrary);

  onDestroy(() => {
    active = false;
    clearTimeout(debounce);
    sequence++;
  });

  // Fetch counts once per open or library change, independently of song paging.
  async function readFolders() {
    if (!library.folders) return;
    const request = ++folderRequest;
    readingFolders = true;
    try {
      const next = await library.folders();
      if (active && request === folderRequest) folders = next;
    } catch {
      if (active && request === folderRequest) folders = undefined;
    } finally {
      if (active && request === folderRequest) readingFolders = false;
    }
  }

  async function load(reloadCollections = false) {
    const token = ++sequence;
    clearTimeout(debounce);
    loading = true;
    failure = '';
    try {
      if (reloadCollections || !collections) {
        const next = await library.collections();
        if (token !== sequence) return;
        collections = next;
        if (
          filter.collection &&
          (!selected || (filter.client && selected.client !== filter.client))
        ) {
          filter.collection = '';
          filter.page = 0;
          message = 'This collection is no longer available. Showing all songs.';
        }
      }
      const page = await library.songs({
        search: filter.search.trim(),
        collection: filter.collection,
        offset: filter.page * pageSize,
        limit: pageSize,
        seed: 0,
      });
      if (token !== sequence) return;
      if (filter.page && !page.tracks.length) {
        filter.page = 0;
        return load();
      }
      results = page;
    } catch {
      if (token !== sequence) return;
      results = undefined;
      failure = 'Couldn’t read the music library.';
    } finally {
      if (token === sequence) loading = false;
    }
  }

  function update(search: string, collection: string, delay = false) {
    filter.search = search;
    filter.collection = collection;
    filter.page = 0;
    sequence++;
    clearTimeout(debounce);
    results = undefined;
    loading = true;
    message = failure = '';
    if (delay) debounce = setTimeout(() => void load(), 180);
    else void load();
  }

  async function play(shuffle: boolean, row?: number) {
    if (!results?.total || loading) return;
    const { search, collection, page } = filter;
    const title = selected?.name || 'All songs';
    const label = search.trim() ? title + ' · ' + search.trim() : title;
    failure = '';
    try {
      const success = await playback.playSelection(
        {
          search: search.trim(),
          collection,
          label,
          total: results.total,
          revision: results.revision,
        },
        shuffle,
        row === undefined ? 0 : page * pageSize + row,
        row === undefined ? undefined : results.tracks[row],
      );
      if (success && active) done();
    } catch {
      failure = playback.problem || 'This song could not be played.';
    }
  }
</script>

<div class="grid min-w-0 grid-cols-1 gap-4 p-3 sm:p-5">
  {#if busy && (filtered || results?.total)}
    <Note live>Scanning game folders…</Note>
  {:else if message && !busy}
    <Note live>{message}</Note>
  {/if}
  <LibrarySearch
    label="Search songs"
    quick
    bind:client={filter.client}
    placeholder="Search titles or artists…"
    bind:ref={search}
    bind:value={() => filter.search, (value) => update(value, filter.collection, true)}
    collections={collections ?? []}
    all="All songs"
    bind:collection={() => filter.collection, (value) => update(filter.search, value)}
  />
  {#if library.demo}
    <Note>Sample songs and collections. Open the desktop app to browse your own music.</Note>
  {/if}
  {#if failure && (!busy || results?.total)}
    <div class="flex flex-wrap items-center gap-2">
      <span role="alert" class="text-destructive">{failure}</span>
      {#if !results}
        <Button variant="outline" size="sm" onclick={() => load(true)}>Try again</Button>
      {/if}
    </div>
  {/if}
  {#if results?.total}
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div class="flex flex-wrap gap-2">
        <Button size="sm" disabled={loading || playback.loading} onclick={() => play(false)}>
          <Icon name="Play" />Play all
        </Button>
        <Button
          variant="outline"
          size="sm"
          disabled={loading || playback.loading || results.total < 2}
          onclick={() => play(true)}
        >
          <Icon name="Shuffle" />Shuffle
        </Button>
      </div>
      <Pager
        page={filter.page}
        size={pageSize}
        total={results.total}
        noun={results.total === 1 ? 'song' : 'songs'}
        change={async (page) => {
          filter.page = page;
          await load();
        }}
      />
    </div>
    <ul class="grid min-w-0 grid-cols-1 divide-y" aria-label="Songs" aria-busy={loading}>
      {#each results.tracks as song, i (song.id)}
        {@const current = playback.track?.id === song.id}
        <li>
          <Button
            class="h-auto w-full justify-start gap-3 px-2 py-2 text-left aria-current:bg-accent aria-current:text-accent-foreground"
            variant="ghost"
            aria-current={current ? 'true' : undefined}
            aria-label={'Play ' + songTitle(song) + ' by ' + song.artist}
            disabled={loading || playback.loading}
            onclick={() => play(false, i)}
          >
            <Icon name={current && playback.playing ? 'Headphones' : 'Play'} />
            <span class="grid min-w-0 gap-0.5">
              <strong class="truncate font-semibold" title={song.title}>{songTitle(song)}</strong>
              <span class="truncate text-xs text-muted-foreground" title={song.artist}>
                {song.artist}
              </span>
            </span>
          </Button>
        </li>
      {/each}
    </ul>
  {:else if busy && !filtered}
    <StateView
      kind="loading"
      title="Scanning game folders"
      description="Songs will appear here when the scan finishes."
    />
  {:else if loading || (readingFolders && !filtered)}
    <StateView kind="loading" title="Finding songs" />
  {:else if results && filtered}
    <StateView title="No matching songs" description="Try another title, artist or collection.">
      {#snippet action()}
        <Button
          variant="outline"
          onclick={() => {
            filter.client = '';
            update('', '');
            search?.focus();
          }}
        >
          Clear filters
        </Button>
      {/snippet}
    </StateView>
  {:else if results && folders?.total}
    {#if folders.available}
      <StateView
        title="No songs indexed in this app"
        description="Songs appear when Toolbox finishes checking your game installations."
      />
    {:else}
      <StateView
        title="Saved folders unavailable"
        description="Reconnect the drive or check your game installations in Global Settings."
      />
    {/if}
  {:else if results && library.folders && !folders}
    <StateView kind="error" title="Couldn’t check saved folders">
      {#snippet action()}
        <Button variant="outline" onclick={readFolders}>Try again</Button>
      {/snippet}
    </StateView>
  {:else if results}
    <StateView
      title="No songs yet"
      description="Add an osu!stable or osu!lazer installation to listen. You don’t need any saved scores."
    />
  {/if}
  {#if !library.demo && !busy && !loading && !results?.total && !filtered}
    <Button variant="outline" href="#api" onclick={done}>
      Game installations in Global Settings
    </Button>
  {/if}
</div>
