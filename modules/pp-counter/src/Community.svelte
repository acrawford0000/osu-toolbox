<script lang="ts">
  import { tick } from 'svelte';
  import { MediaQuery } from 'svelte/reactivity';
  import {
    Badge,
    Button,
    Collection,
    Icon,
    LabelValue,
    Layout,
    MediaCard,
    Note,
    Pager,
    SearchField,
    Select,
    StateView,
    matchWords,
  } from '@osu-toolbox/ui';
  import type { Library } from './library.svelte';

  let { library, folderChanged }: { library: Library; folderChanged: () => Promise<void> } =
    $props();
  const compactView = new MediaQuery('(max-width: 60rem)');
  const size = 12;
  const labels = {
    available: 'Available',
    downloaded: 'Downloaded',
    bundled: 'Bundled',
    conflict: 'Folder conflict',
  };
  const statuses = $derived([
    { value: '', label: 'All statuses' },
    { value: 'starred', label: 'Starred' },
    ...(library.native
      ? Object.entries(labels)
          .filter(([value]) => value !== 'bundled' || library.provider === 'stream')
          .map(([value, label]) => ({ value, label }))
      : []),
  ]);
  let search = $state<HTMLInputElement | null>(null);
  const tosu = $derived(library.provider === 'tosu');
  const destination = $derived(
    tosu ? 'tosu’s static folder' : 'StreamCompanion’s Files/Web/overlays folder',
  );
  const results = $derived.by(() => {
    const matches = matchWords(library.query);
    return library.items.filter((item) => {
      if (library.filter === 'starred') {
        if (!library.starred(item.id)) return false;
      } else if (library.filter && library.state(item.id) !== library.filter) return false;
      return matches(
        `${item.name} ${item.author} ${item.usage} ${item.compatible} ${item.resolution} ${item.version}`,
      );
    });
  });
  const page = $derived(
    Math.min(library.page - 1, Math.max(0, Math.ceil(results.length / size) - 1)),
  );
  const visible = $derived(results.slice(page * size, (page + 1) * size));
  const current = $derived(visible.find((item) => item.id === library.selected) ?? visible.at(0));
  const preview = $derived(
    library.native && current?.preview ? library.preview(current.id) : undefined,
  );

  function reset() {
    library.query = '';
    library.filter = '';
    library.page = 1;
    search?.focus();
  }

  async function inspect(id: string) {
    library.selected = id;
    await tick();
    if (compactView.current) document.getElementById('community-inspector')?.focus();
  }

  async function download(id: string) {
    await library.manage('download', id);
    if (library.state(id) !== 'downloaded') return;
    const index = results.findIndex((item) => item.id === id);
    if (index >= 0) library.page = Math.floor(index / size) + 1;
  }

  function fileSize(bytes: number) {
    if (bytes < 1024) return bytes + ' B';
    if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + ' KiB';
    return (bytes / (1024 * 1024)).toFixed(1) + ' MiB';
  }
</script>

{#snippet field(label: string, value: string)}
  <Layout kind="split">
    <LabelValue tone="muted" size="small">{label}</LabelValue>
    <LabelValue size="small">{value}</LabelValue>
  </Layout>
{/snippet}

{#snippet status(id: string)}
  {@const state = library.state(id)}
  <Badge
    variant={state === 'downloaded' ? 'success' : state === 'conflict' ? 'warning' : 'secondary'}
  >
    {labels[state]}
  </Badge>
{/snippet}

{#snippet inspector()}
  {#if current}
    {@const item = current}
    {@const state = library.state(item.id)}
    {@const starred = library.starred(item.id)}
    <Layout kind="inset">
      <Layout kind="between">
        <h2 id="community-inspector" tabindex="-1">
          <LabelValue size="large">{item.name}</LabelValue>
        </h2>
        {@render status(item.id)}
      </Layout>
      {#if preview}
        {#await preview}
          <Note live>Loading preview…</Note>
        {:then src}
          {#if /^data:image\/(png|jpeg);base64,/.test(src)}
            <Layout kind="frame">
              <img {src} alt="{item.name} creator preview" width="392" />
            </Layout>
          {:else}
            <Note>Preview unavailable. You can still browse the catalog.</Note>
          {/if}
        {:catch}
          <Note>Preview unavailable. You can still browse the catalog.</Note>
        {/await}
      {/if}
      <Layout kind="tight">
        {@render field('Creator', item.author)}
        {@render field(tosu ? 'Version' : 'Revision', item.version)}
        {@render field('Compatibility', item.compatible)}
        {@render field('Usage', item.usage)}
        {#if item.resolution && !item.resolution.includes('-1')}
          {@render field('Resolution', item.resolution + ' px')}
        {/if}
        {@render field(
          'Package',
          `${fileSize(item.bytes)} · ${item.count} ${item.count === 1 ? 'file' : 'files'}`,
        )}
        {@render field(
          'Download folder',
          tosu ? item.folder : item.folder.replace(/^SC_/, 'Toolbox-'),
        )}
      </Layout>
      <Button variant="outline" aria-pressed={starred} onclick={() => library.star(item.id)}>
        <Icon name="Star" />
        {starred ? 'Unstar' : 'Star'}
      </Button>
      {#if !library.native}
        <Note>Use Toolbox on desktop to download and manage overlays.</Note>
      {:else}
        {#if state === 'conflict'}
          <Note>
            A folder with this name already exists. Choose another destination or move the existing
            folder, then refresh.
          </Note>
        {:else if state === 'bundled'}
          <Note>
            StreamCompanion already includes {item.folder}. Download adds a separate copy.
          </Note>
        {/if}
        {#if state === 'downloaded'}
          <Note>Archive moves this copy to a folder you choose and keeps its files.</Note>
        {:else if state !== 'conflict'}
          <Note>
            Community overlays can run scripts in {tosu ? 'tosu' : 'StreamCompanion'}. Check the
            creator’s terms and only download overlays you trust.
          </Note>
        {/if}
        <Layout kind="between">
          {#if state === 'available' || state === 'bundled'}
            <Button disabled={library.busy} onclick={() => download(item.id)}>
              <Icon name="Download" /> Download
            </Button>
          {/if}
          {#if state !== 'available'}
            <Button
              variant="outline"
              disabled={library.busy}
              onclick={() => library.manage('reveal', item.id)}
            >
              <Icon name="FolderOpen" /> Open folder
            </Button>
          {/if}
          {#if state === 'downloaded'}
            <Button
              variant="outline"
              disabled={library.busy}
              onclick={() => library.manage('archive', item.id)}
            >
              Archive
            </Button>
          {/if}
        </Layout>
      {/if}
      {#if compactView.current}
        <Button
          variant="link"
          onclick={() => document.getElementById('pp-card-' + item.id)?.focus()}
        >
          Jump to overlays
        </Button>
      {/if}
    </Layout>
  {/if}
{/snippet}

<Layout kind="atlas-controls">
  <SearchField
    label="Search overlays"
    placeholder="Search {library.items.length} overlays"
    compact
    quick
    bind:value={
      () => library.query,
      (value) => {
        library.query = value;
        library.page = 1;
      }
    }
    bind:ref={search}
  />
  <Select
    label="Status"
    options={statuses}
    compact
    bind:value={
      () => library.filter,
      (value) => {
        library.filter = value;
        library.page = 1;
      }
    }
  />
  <Button variant="outline" disabled={!library.query && !library.filter} onclick={reset}>
    <Icon name="FilterX" /> Reset filters
  </Button>
</Layout>

{#if library.native}
  <Layout kind="between">
    <Note>
      {tosu && !library.chosen
        ? 'Locate tosu or choose its static folder.'
        : (library.chosen ? 'Using ' : 'Download prompts you to choose ') + destination + '.'}
    </Note>
    <Layout kind="row">
      <Button
        variant="outline"
        disabled={library.busy}
        onclick={async () => {
          await library.manage('choose');
          if (tosu) await folderChanged();
        }}
      >
        <Icon name="FolderOpen" />
        {library.chosen ? 'Change folder' : 'Choose folder'}
      </Button>
      <Button
        variant="outline"
        disabled={library.busy || !library.chosen}
        onclick={() => library.manage('refresh')}
      >
        <Icon name="RefreshCw" /> Refresh
      </Button>
    </Layout>
  </Layout>
{/if}
{#if library.downloading}
  <Layout kind="row">
    <Note live>Downloading overlay…</Note>
    <Button variant="outline" onclick={() => library.cancel()}>Cancel download</Button>
  </Layout>
{/if}
{#if library.error}
  <Note live><LabelValue tone="negative">{library.error}</LabelValue></Note>
{:else if library.notice}
  <Note live>{library.notice}</Note>
{/if}

{#if current}
  <Collection label="Community overlay details" detail={inspector}>
    {#each visible as item (item.id)}
      {@const starred = library.starred(item.id)}
      <MediaCard
        id={'pp-card-' + item.id}
        label="Inspect {item.name}, {item.author}, {labels[library.state(item.id)]}{starred
          ? ', starred'
          : ''}"
        selected={item.id === current.id}
        onclick={() => inspect(item.id)}
      >
        <Layout kind="summary">
          <Layout kind="between">
            <LabelValue><strong>{item.name}</strong></LabelValue>
            {#if starred}<Icon name="Star" size={14} />{/if}
          </Layout>
          <LabelValue size="small" tone="muted">{item.author}</LabelValue>
          <Layout kind="between">
            <LabelValue size="tiny" tone="muted">{item.usage}</LabelValue>
            {@render status(item.id)}
          </Layout>
        </Layout>
      </MediaCard>
    {/each}
    {#snippet pagination()}
      <Pager
        {page}
        {size}
        total={results.length}
        noun="overlays"
        change={async (index) => {
          library.page = index + 1;
        }}
      />
    {/snippet}
  </Collection>
{:else}
  <StateView title="No matching overlays" description="Try another name or reset the filters." />
{/if}
