<script lang="ts" module>
  // Remember the last view across shell changes, separately from the playing queue.
  const filter = $state({ search: '', collection: '', page: 0 });
  const pageSize = 12;
  // Closing the dialog does not cancel a native music refresh.
  let updating = $state(false);
</script>

<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import type { CollectionInfo, MusicFolders, MusicLibrary, SongPage } from '../music';
  import { Button } from './ui/button';
  import Checkbox from './Checkbox.svelte';
  import Field from './Field.svelte';
  import Icon from './Icon.svelte';
  import Note from './Note.svelte';
  import Pager from './Pager.svelte';
  import Select from './Select.svelte';
  import StateView from './StateView.svelte';
  import { playback } from './playback.svelte';

  let { library, done }: { library: MusicLibrary; done: () => void } = $props();
  let collections = $state.raw<CollectionInfo[]>();
  let results = $state.raw<SongPage>();
  let selected = $derived(collections?.find((item) => item.id === filter.collection));
  let options = $derived([
    { label: 'All songs', value: '' },
    ...(collections ?? []).map((item) => ({
      value: item.id,
      label: [item.name, item.source, item.count.toLocaleString()].filter(Boolean).join(' · '),
    })),
  ]);
  let loading = $state(true);
  let folders = $state.raw<MusicFolders>();
  let readingFolders = $state(false);
  let busy = $derived(updating || playback.scanning);
  let filtered = $derived(!!(filter.search.trim() || filter.collection));
  let folderRequest = 0;
  let message = $state('');
  let failure = $state('');
  let setup = $state(false);
  let kind = $state('stable');
  let custom = $state(false);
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
        if (filter.collection && !selected) {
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

  async function refresh(add: boolean) {
    if (busy) return;
    updating = true;
    failure = message = '';
    let saved = false;
    try {
      if (add) {
        saved = await library.add(
          kind === 'lazer' ? 'lazer' : 'stable',
          kind === 'stable' && custom,
        );
        if (!saved) return;
      }
      const { warnings } = await library.refresh();
      message = warnings
        ? 'Some files could not be read. Check your game folders and refresh again.'
        : 'Music library refreshed.';
      setup = false;
      playback.invalidate();
    } catch {
      if (saved) {
        // The installation is shared even if indexing its music failed.
        setup = false;
        message = 'Installation saved. Music could not be indexed. Try Refresh library.';
        playback.invalidate();
      } else {
        failure =
          'Couldn’t update the library. Check that the game folder is available and try again.';
      }
    } finally {
      updating = false;
    }
  }

  async function play(shuffle: boolean, row?: number) {
    if (!results?.total || loading || updating) return;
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
  {#if library.demo}
    <Note>Sample songs and collections. Open the desktop app to browse your own music.</Note>
  {:else}
    <div class="flex flex-wrap items-center gap-2">
      {#if folders?.total}
        <span class="mr-auto text-sm text-muted-foreground">
          {folders.total.toLocaleString()} saved {folders.total === 1 ? 'folder' : 'folders'}
          {#if folders.available < folders.total}
            · {folders.total - folders.available} unavailable
          {/if}
        </span>
      {/if}
      <Button
        variant={folders?.available && results?.total === 0 && !filtered
          ? 'default'
          : folders?.total
            ? 'outline'
            : 'ghost'}
        size="sm"
        disabled={busy}
        onclick={() => refresh(false)}
      >
        <Icon name="RefreshCw" />Refresh library
      </Button>
      <Button
        variant={folders?.total ? 'ghost' : 'outline'}
        size="sm"
        aria-expanded={setup}
        disabled={busy}
        onclick={() => (setup = !setup)}
      >
        <Icon name="FolderOpen" />Add installation
      </Button>
    </div>
    {#if setup}
      <div class="grid min-w-0 grid-cols-1 gap-3 rounded-lg border bg-card p-3">
        <Select
          label="Game"
          options={[
            { value: 'stable', label: 'osu!stable' },
            { value: 'lazer', label: 'osu!lazer' },
          ]}
          bind:value={kind}
          disabled={busy}
        />
        <Note>
          {kind === 'stable'
            ? 'Select your osu!stable installation folder.'
            : 'Select the osu!lazer folder containing client.realm.'}
          You can listen without importing scores.
        </Note>
        {#if kind === 'stable'}
          <Checkbox label="Use a separate Songs folder" bind:checked={custom} disabled={busy} />
        {/if}
        <Button disabled={busy} onclick={() => refresh(true)}>Choose folder</Button>
      </div>
    {/if}
  {/if}
  {#if busy && (filtered || results?.total)}
    <Note live>
      {updating ? 'Updating music library…' : 'Score Explorer is scanning your game folders…'}
    </Note>
  {:else if message && !busy}
    <Note live>{message}</Note>
  {/if}
  <div class="grid min-w-0 grid-cols-1 gap-3 sm:grid-cols-2">
    <Field
      type="search"
      label="Search songs"
      placeholder="Title or artist"
      bind:ref={search}
      bind:value={() => filter.search, (value) => update(value, filter.collection, true)}
      disabled={updating}
    />
    <Select
      label="Collection"
      {options}
      bind:value={() => filter.collection, (value) => update(filter.search, value)}
      disabled={updating}
    />
  </div>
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
        <Button
          size="sm"
          disabled={loading || updating || playback.loading}
          onclick={() => play(false)}
        >
          <Icon name="Play" />Play all
        </Button>
        <Button
          variant="outline"
          size="sm"
          disabled={loading || updating || playback.loading || results.total < 2}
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
            aria-label={'Play ' + song.title + ' by ' + song.artist}
            disabled={loading || updating || playback.loading}
            onclick={() => play(false, i)}
          >
            <Icon name={current && playback.playing ? 'Headphones' : 'Play'} />
            <span class="grid min-w-0 gap-0.5">
              <strong class="truncate font-semibold" title={song.title}>{song.title}</strong>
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
      title={updating ? 'Updating music library' : 'Scanning game folders'}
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
        description="Use Refresh library to load songs from your saved folders. You can also choose Scan scores in Score Explorer."
      />
    {:else}
      <StateView
        title="Saved folders unavailable"
        description="Check that your game folders are accessible, then choose Refresh library."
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
</div>
