<script lang="ts">
  import { onMount } from 'svelte';
  import {
    Button,
    songTitle,
    Icon,
    Field,
    Layout,
    MediaCard,
    MediaCover,
    Note,
    Panel,
    Select,
    StateView,
  } from '@osu-toolbox/ui';
  import type { Verifier, Request, Selection, Preview } from './desktop';
  import type { createPickerState } from './picker-state.svelte';
  let {
    state: picker,
    verifier,
    open,
    demo,
    busy,
    settings = false,
  }: {
    state: ReturnType<typeof createPickerState>;
    verifier?: Verifier;
    open: (r: Request) => void;
    demo: () => void;
    busy: boolean;
    settings?: boolean;
  } = $props();
  let { sources, install, waiting, error, page, offset } = $derived(picker);
  let options = $derived(
    sources.map((s, i) => ({
      value: s.id,
      label: i + 1 + ' · osu!' + s.kind + ' · ' + s.path + (s.available ? '' : ' · unavailable'),
    })),
  );
  let blocked = $derived(busy || !!waiting);
  async function browse(start?: number) {
    if (!verifier || blocked || !install) return;
    await picker.search(verifier, start);
  }
  async function folders(kind?: 'lazer' | 'stable', customSongs = false) {
    if (!verifier || blocked) return;
    picker.error = '';
    picker.waiting = kind ? 'Choosing a folder…' : 'Reading your shared folders…';
    try {
      if (kind && !(await verifier.add(kind, customSongs))) return;
      const updated = await verifier.sources();
      const added = updated.find(
        (s) =>
          s.available &&
          s.kind === kind &&
          !sources.some((old) => old.id === s.id && old.songsPath === s.songsPath),
      );
      const prior = sources.find((s) => s.id === install);
      const current = updated.find((s) => s.id === install);
      picker.choose(
        added?.id ??
          (current?.available ? current.id : undefined) ??
          updated.find((s) => s.available)?.id ??
          updated[0]?.id ??
          '',
        prior?.songsPath !== current?.songsPath || !current?.available,
      );
      picker.sources = updated;
      picker.loaded = true;
    } catch (e) {
      picker.error = String(e);
    } finally {
      picker.waiting = '';
    }
  }
  function select(entry: Selection) {
    if (blocked) return;
    picker.selected = entry.id;
    open({ kind: 'set', installation: entry.installation, id: entry.id });
  }
  function cardDetail(entry: Selection, preview?: Preview) {
    const client = 'osu!' + entry.client;
    if (entry.client !== 'stable' || !preview?.title) return client;
    // Keep a stable folder's distinguishing number or custom name visible.
    const song = [preview.artist, preview.title].filter(Boolean).join(' - ');
    const folder = entry.title.endsWith(song)
      ? entry.title.slice(0, -song.length).trim()
      : entry.title;
    return folder ? client + ' · ' + folder : client;
  }

  onMount(() => {
    if (!picker.loaded || settings) void folders();
    else if (picker.needsRefresh) void browse(picker.offset);
  });
</script>

<Panel title={settings ? 'Shared game folders' : 'Choose a saved mapset'} icon="FolderOpen">
  {#if verifier}
    <Note>
      Use the same folders as Score Explorer and the music player. Save your changes in osu! first.
      No score import is needed.
    </Note>
    {#if sources.length}
      <Select
        label="Game installation"
        {options}
        bind:value={() => install, (id) => picker.choose(id)}
        disabled={blocked}
      />
      {#if !settings}
        <form
          onsubmit={(e) => {
            e.preventDefault();
            void browse();
          }}
        >
          <Layout kind="field-action">
            <Field
              label="Search saved mapsets"
              placeholder="Artist, title or folder"
              type="search"
              bind:value={picker.query}
              disabled={blocked}
            />
            <Button type="submit" disabled={blocked || !install}>
              <Icon name="Search" />
              {picker.query ? 'Search' : 'Browse sets'}
            </Button>
          </Layout>
        </form>
      {/if}
    {:else if !waiting}
      <Note>Add a game folder here or open an individual mapset folder.</Note>
    {/if}
    <Layout kind="row">
      {#if !settings}<Button
          variant="outline"
          disabled={blocked}
          onclick={() => open({ kind: 'folder' })}
        >
          <Icon name="FolderOpen" /> Open mapset folder
        </Button>{/if}
      {#if !sources.length || settings}
        <Button variant="secondary" disabled={blocked} onclick={() => folders('stable')}>
          Add stable folder
        </Button>
        <Button variant="secondary" disabled={blocked} onclick={() => folders('stable', true)}>
          Stable with custom Songs
        </Button>
        <Button variant="secondary" disabled={blocked} onclick={() => folders('lazer')}>
          Add lazer folder
        </Button>
      {/if}
      <Button variant="ghost" disabled={blocked} onclick={() => folders()}>Refresh folders</Button>
    </Layout>
    {#if waiting}
      <Layout kind="row">
        <Note live>{waiting}</Note>
        {#if waiting.startsWith('Reading saved')}<Button
            variant="outline"
            onclick={() => verifier?.cancel()}
          >
            Cancel
          </Button>{/if}
      </Layout>
    {/if}
    {#if error}<StateView
        kind="error"
        title="Couldn’t access the mapsets"
        description={error}
      />{/if}
    {#if page && !waiting && !settings}
      <Layout kind="between">
        <Note live>
          {page.items.length
            ? offset + 1 + '–' + (offset + page.items.length) + ' of ' + page.total
            : page.total
              ? 'This page is empty. Return to the previous page or search again.'
              : 'No saved sets matched this search.'}
          {#if picker.query !== picker.searchTerm}
            · {picker.searchTerm ? 'Results for “' + picker.searchTerm + '”' : 'All saved sets'}
          {/if}
        </Note>
        <Layout kind="row">
          <Button
            variant="outline"
            disabled={blocked || offset === 0}
            onclick={() => browse(Math.max(0, offset - 40))}
          >
            Previous
          </Button>
          <Button
            variant="outline"
            disabled={blocked || offset + 40 >= page.total}
            onclick={() => browse(offset + 40)}
          >
            Next
          </Button>
        </Layout>
      </Layout>
      <Layout kind="grid">
        {#each page.items as entry (entry.id)}
          {@const preview = page.previews?.[entry.id]}
          {@const heading = preview?.title
            ? songTitle({
                title: preview.titleOriginal || preview.title,
                titleReading: preview.titleReading,
                titleRomanized: preview.title,
              })
            : entry.title}
          {@const mapper = preview?.mapper ? 'Mapped by ' + preview.mapper : 'Unknown mapper'}
          {@const byline = preview?.artist ? preview.artist + ' · ' + mapper : mapper}
          {@const label =
            heading && !entry.title.includes(heading)
              ? entry.title + ' · ' + heading + ' · ' + byline
              : entry.title + ' · ' + mapper}
          <div title={entry.title} {@attach preview?.hasArtwork && picker.cover(verifier, entry)}>
            <MediaCard
              id={'set-' + entry.id}
              label={'Open ' + label}
              selected={picker.selected === entry.id}
              disabled={blocked}
              onclick={() => select(entry)}
            >
              <MediaCover
                size="preview"
                src={picker.images[entry.id]}
                {heading}
                detail={cardDetail(entry, preview)}
                {byline}
              />
            </MediaCard>
          </div>
        {/each}
      </Layout>
    {/if}
  {:else}
    <Note>
      Use the Toolbox desktop app to open local osu!stable and osu!lazer mapsets. The example is
      available offline.
    </Note>
  {/if}
  {#if !settings}
    <Layout kind="between">
      <Note>Try the three views with a fictional four-difficulty set.</Note><Button
        disabled={blocked}
        onclick={demo}
      >
        <Icon name="Layers" />Try example
      </Button>
    </Layout>
  {/if}
</Panel>
