<script lang="ts">
  import { onMount } from 'svelte';
  import { Button, Icon, Field, Layout, Note, Panel, Select, StateView } from '@osu-toolbox/ui';
  import type { Page, Verifier, Request } from './desktop';
  let {
    verifier,
    open,
    demo,
    busy,
    settings = false,
  }: {
    verifier?: Verifier;
    open: (r: Request) => void;
    demo: () => void;
    busy: boolean;
    settings?: boolean;
  } = $props();
  let sources = $state.raw<Awaited<ReturnType<Verifier['sources']>>>([]);
  let install = $state(''),
    query = $state(''),
    offset = $state(0),
    waiting = $state(''),
    error = $state('');
  let page = $state.raw<Page | null>(null);
  let options = $derived(
    sources.map((s, i) => ({
      value: s.id,
      label: i + 1 + ' · osu!' + s.kind + ' · ' + s.path + (s.available ? '' : ' · unavailable'),
    })),
  );
  let searchTerm = $state('');
  let blocked = $derived(busy || !!waiting);
  async function browse(start = 0) {
    if (!verifier || blocked || !install) return;
    const request = install;
    const term = start === 0 ? query : searchTerm;
    waiting = 'Reading saved mapsets…';
    error = '';
    try {
      const result = await verifier.search(request, term, start);
      page = result;
      offset = start;
      searchTerm = term;
    } catch (e) {
      error = String(e);
      page = null;
    } finally {
      waiting = '';
    }
  }
  async function folders(kind?: 'lazer' | 'stable', customSongs = false) {
    if (!verifier || blocked) return;
    error = '';
    waiting = kind ? 'Choosing a folder…' : 'Reading your shared folders…';
    try {
      if (kind) await verifier.add(kind, customSongs);
      sources = await verifier.sources();
      install =
        sources.find((s) => s.kind === kind && s.available)?.id ??
        sources.find((s) => s.available)?.id ??
        sources[0]?.id ??
        '';
      page = null;
    } catch (e) {
      error = String(e);
    } finally {
      waiting = '';
    }
  }
  onMount(() => {
    void folders();
  });
</script>

<Panel title={settings ? 'Shared game folders' : 'Choose a saved mapset'} icon="FolderOpen">
  {#if verifier}
    <Note>
      Use the same folders as Score Explorer and the music player. Save your changes in osu! first.
      No score import is needed.
    </Note>
    {#if sources.length}
      <Select label="Game installation" {options} bind:value={install} disabled={blocked} />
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
              bind:value={query}
              disabled={blocked}
            />
            <Button type="submit" disabled={blocked || !install}>
              <Icon name="Search" />
              {query ? 'Search' : 'Browse sets'}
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
    {#if page && !waiting && !settings && (!page.items.length || page.items[0]?.installation === install)}
      <Layout kind="between">
        <Note live>
          {page.total
            ? offset + 1 + '–' + (offset + page.items.length) + ' of ' + page.total
            : 'No saved sets matched this search.'}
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
      <Layout kind="tight">
        {#each page.items as entry (entry.id)}
          <Button
            variant="row"
            disabled={blocked}
            onclick={() => open({ kind: 'set', installation: entry.installation, id: entry.id })}
          >
            <Icon name="Disc3" />{entry.title}<Icon name="ChevronRight" />
          </Button>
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
