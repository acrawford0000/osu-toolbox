<script lang="ts">
  import { songTitle, songTitles } from '@osu-toolbox/ui';
  import { tick } from 'svelte';
  import {
    AtlasWorkspace,
    Button,
    CollectionPicker,
    copyPin,
    Checkbox,
    ComparisonFields,
    ComparisonPanel,
    Dialog,
    SearchField,
    FilterPanel,
    Icon,
    LabelValue,
    Layout,
    Note,
    Pager,
    PointAtlas,
    Select,
    StateView,
    Table,
  } from '@osu-toolbox/ui';
  import { numericInput, recordingFields, tagLabel } from '@osu-toolbox/score-queries';
  import type { Catalog } from './catalog.svelte';
  import { modes } from './snapshot';
  import Selection from './Selection.svelte';

  let {
    map,
    filters = $bindable(false),
    help = $bindable(false),
    inspecting = $bindable(false),
  }: {
    map: Catalog;
    filters: boolean;
    help: boolean;
    inspecting: boolean;
  } = $props();
  let search = $state<HTMLInputElement | null>(null);
  let collection = $state<HTMLSelectElement | null>(null);

  export async function openCollections() {
    filters = true;
    await tick();
    collection?.focus();
  }
  const modeOptions = [
    { value: '', label: 'All modes' },
    ...modes.map((label, i) => ({ value: String(i), label })),
    { value: '255', label: 'Unknown mode' },
  ];
  const sources = $derived([
    { value: '', label: 'All installations' },
    ...map.sources.map((s) => ({ value: s.id, label: map.sourceName(s.id) })),
  ]);
  const collections = $derived([
    { value: '', label: 'All collections' },
    ...map.collections.map((c) => ({ value: c.id, label: c.name + ' · ' + c.source })),
  ]);
  const tags = $derived([
    { value: '', label: 'All gameplay tags' },
    { value: '__untagged', label: 'Untagged' },
    ...Array.from(new Set(map.snapshot?.tags.flat()))
      .map((value) => ({ value, label: tagLabel(value) }))
      .sort((a, b) => a.label.localeCompare(b.label)),
  ]);
  const count = $derived(map.matches.length);
  const selected = $derived(map.current);
  const loadLabels = $derived.by(() => {
    // Replace only the settled zoom labels when the display preference changes.
    const preference = songTitles.mode;
    return (indices: number[]) => map.labels(indices, preference);
  });
  let opener: HTMLElement | null = null;
  async function inspect(i: number) {
    opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    if (map.selected !== i || !selected) await map.select(i);
    if (map.selected === i && map.current) inspecting = true;
  }
</script>

{#snippet controls()}
  <FilterPanel
    bind:open={filters}
    active={!!(map.filters.collection || map.filters.tag || map.numeric)}
  >
    {#snippet toolbar(toggle)}
      <Layout kind="atlas-controls">
        <SearchField
          quick
          label="Search beatmaps"
          placeholder="Song, artist or mapper…"
          compact
          bind:ref={search}
          bind:value={() => map.filters.search, (search) => map.patch({ search }, true)}
        />
        <Select
          label="Installation"
          compact
          icon="FolderOpen"
          options={sources}
          bind:value={() => map.filters.installation, (installation) => map.patch({ installation })}
        />
        <Select
          label="Mode"
          compact
          options={modeOptions}
          bind:value={() => map.filters.mode, (mode) => map.patch({ mode })}
        />
        {@render toggle()}
      </Layout>
    {/snippet}
    {#snippet children(close)}
      <Layout kind="duo">
        <CollectionPicker
          bind:ref={collection}
          options={collections}
          bind:value={() => map.filters.collection, (collection) => map.patch({ collection })}
        />
        <Select
          label="Gameplay tag"
          options={tags}
          bind:value={() => map.filters.tag, (tag) => map.patch({ tag })}
        />
      </Layout>
      <LabelValue size="small" tone="muted">
        Base difficulty · Native mode, no mods. Try stars&gt;5 ar&gt;=9.
      </LabelValue>
      <ComparisonFields
        fields={recordingFields}
        model={numericInput}
        bind:query={() => map.filters.search, (search) => map.patch({ search }, true)}
      />
      <Layout kind="between">
        <LabelValue size="small" tone="muted">
          {count.toLocaleString()} matching revisions
        </LabelValue>
        <Layout kind="row">
          <Button
            variant="ghost"
            onclick={() => {
              map.reset();
              search?.focus();
            }}
          >
            Reset filters
          </Button>
          <Button variant="outline" onclick={close}>Done</Button>
        </Layout>
      </Layout>
    {/snippet}
  </FilterPanel>
  {#if filters || map.numeric || map.indexing}
    <Layout kind="between">
      <Note live>
        {#if map.indexing}
          Indexing all installed maps.
        {:else}
          Index all installed maps to search by base difficulty.
        {/if}
        {#if map.numeric}
          {map.unknown.toLocaleString()}
          {map.unknown === 1 ? 'revision' : 'revisions'} skipped for missing values.
        {/if}
      </Note>
      <Button
        variant="secondary"
        size="sm"
        aria-disabled={map.indexing ? map.stopping : !!map.busy}
        onclick={() => {
          if (!map.busy) void map.update('difficulty');
          else if (map.indexing && !map.stopping) void map.cancel();
        }}
      >
        {map.indexing ? (map.stopping ? 'Stopping…' : 'Cancel indexing') : 'Index base difficulty'}
      </Button>
    </Layout>
  {/if}
  {#if map.filters.collection || map.filters.tag}
    <Layout kind="row">
      {#if map.filters.collection}<Button
          variant="secondary"
          size="sm"
          onclick={() => map.patch({ collection: '' })}
        >
          {collections.find((c) => c.value === map.filters.collection)?.label ??
            'Toolbox copy · v' + copyPin(map.filters.collection)?.version}<Icon name="X" />
        </Button>{/if}
      {#if map.filters.tag}<Button
          variant="secondary"
          size="sm"
          onclick={() => map.patch({ tag: '' })}
        >
          {tags.find((t) => t.value === map.filters.tag)?.label}<Icon name="X" />
        </Button>{/if}
    </Layout>
  {/if}
  <Layout kind="between">
    <Layout kind="line">
      <p>
        <strong aria-live="polite">
          {count.toLocaleString()}{count === map.snapshot?.count
            ? ''
            : ' of ' + map.snapshot?.count.toLocaleString()} installed difficulty {map.snapshot
            ?.count === 1
            ? 'revision'
            : 'revisions'}
        </strong>
        <LabelValue size="small" tone="muted">· Includes unplayed maps</LabelValue>
      </p>
      <Dialog
        title="How the map works"
        description="Explore installed difficulties across all game folders."
        trigger="How the map works"
        iconOnly
        icon="CircleQuestionMark"
        variant="ghost"
        bind:open={help}
      >
        <p>
          Each circle is one version of an installed difficulty. Identical stable and lazer copies
          share a circle. Edits stay separate, even if they share an online ID.
        </p>
        <p>
          Each mode grows with its number of installed difficulties. The first tag groups a
          difficulty, and tags that appear together help place neighboring regions. Nearby dots can
          still play very differently. Searches and filters keep the map in place.
        </p>
        <p>
          Analyze local maps estimates missing tags from your files. Community tags take priority.
          Changing the tags or library can reshape the map. Refresh the library to identify unknown
          modes from older indexes.
        </p>
        <p>
          Scroll to zoom, drag to pan or use the arrow keys to move between points. Press Enter to
          inspect a difficulty. Use List to reach any matching map.
        </p>
      </Dialog>
    </Layout>
    <Layout kind="row">
      <Checkbox
        label="Include estimates"
        bind:checked={
          () => map.estimated,
          (value) => {
            map.estimated = value;
            void map.load();
          }
        }
      />
      <Button size="sm" variant="ghost" disabled={!!map.busy} onclick={() => map.update(true)}>
        <Icon name="Layers" />Analyze local maps
      </Button>
    </Layout>
  </Layout>
{/snippet}
{#snippet empty()}
  <StateView
    title={map.invalidSearch ||
      (map.numeric && map.unknown ? 'No matches among indexed maps' : 'No matching beatmaps')}
    description="Try another search or clear the filters."
  >
    {#snippet action()}{#if !filters}<Button
          variant="outline"
          onclick={() => {
            map.reset();
            search?.focus();
          }}
        >
          Reset filters
        </Button>{/if}{/snippet}
  </StateView>
{/snippet}
{#snippet strip()}
  <Selection
    {map}
    bind:inspecting
    inspect={() => inspect(map.selected)}
    returnFocus={() => (opener?.isConnected ? opener : search)}
  />
{/snippet}

{#if map.list}
  <ComparisonPanel
    stickyPager={false}
    label="Beatmap list"
    pageKey={map.page}
    busy={!map.rows.length && !!count}
  >
    {#snippet summary()}<Layout>{@render controls()}</Layout>{/snippet}
    {#if count}
      <Table.Root aria-label="Installed difficulties" density="compact">
        <Table.Header>
          <Table.Row>
            {#each ['Song', 'Difficulty', 'Mapper', 'Mode', 'Gameplay tag', 'Installed in'] as h (h)}<Table.Head>
                {h}
              </Table.Head>{/each}
          </Table.Row>
        </Table.Header>
        <Table.Body>
          {#each map.rows as item, i (item.revision)}
            {@const index = map.matches[map.page * map.size + i]!}
            <Table.Row data-state={item.revision === map.revision ? 'selected' : undefined}>
              <Table.Cell wrap>
                <Layout kind="tight">
                  <Button
                    variant="link"
                    size="auto"
                    aria-haspopup="dialog"
                    aria-label={'Inspect ' + songTitle(item) + ' · ' + item.difficulty}
                    onclick={() => inspect(index)}
                  >
                    {songTitle(item)}
                  </Button>
                  <LabelValue tone="muted" size="tiny">{item.artist}</LabelValue>
                </Layout>
              </Table.Cell>
              <Table.Cell>{item.difficulty}</Table.Cell><Table.Cell>{item.mapper}</Table.Cell>
              <Table.Cell>{map.mode(index)}</Table.Cell>
              <Table.Cell>
                {map.tags(index).map(tagLabel).join(', ') || 'Untagged'}
              </Table.Cell><Table.Cell>{map.installs(item)}</Table.Cell>
            </Table.Row>
          {/each}
        </Table.Body>
      </Table.Root>
    {:else}{@render empty()}{/if}
    {#snippet pagination()}
      {#if count}<Layout>
          <Pager
            page={map.page}
            size={map.size}
            total={count}
            noun="difficulties"
            change={(p) => map.read(p)}
            pageSize={{
              label: 'Difficulties per page',
              choices: [10, 20, 30, 40, 50],
              change: (size) => {
                map.size = size;
                void map.read(0);
              },
            }}
          />
          {@render strip()}
        </Layout>{/if}
    {/snippet}
  </ComparisonPanel>
{:else}
  <AtlasWorkspace>
    {@render controls()}
    {#if map.data && count}
      <PointAtlas
        label="Beatmap atlas"
        noun="difficulty"
        data={map.data}
        matches={map.matches}
        related={map.related}
        selected={map.selected}
        caption={selected ? songTitle(selected) + ' · ' + selected.difficulty : ''}
        selectionDescription={selected
          ? [songTitle(selected), selected.artist, selected.difficulty, selected.mapper].join(', ')
          : ''}
        bind:camera={map.camera}
        {loadLabels}
        onselect={(i) => void map.select(i)}
        onopen={inspect}
      />
      {@render strip()}
    {:else}{@render empty()}{/if}
  </AtlasWorkspace>
{/if}
