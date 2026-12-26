<script lang="ts">
  import {
    AtlasWorkspace,
    Button,
    CollectionPicker,
    copyPin,
    Checkbox,
    ComparisonPanel,
    Dialog,
    Field,
    Icon,
    LabelValue,
    Layout,
    Pager,
    PointAtlas,
    Select,
    StateView,
    Table,
  } from '@osu-toolbox/ui';
  import { tagLabel } from '@osu-toolbox/score-queries';
  import type { Catalog } from './catalog.svelte';
  import { modes } from './snapshot';
  import Selection from './Selection.svelte';

  let {
    map,
    filters = $bindable(false),
    help = $bindable(false),
    inspecting = $bindable(false),
    search = $bindable(null),
  }: {
    map: Catalog;
    filters: boolean;
    help: boolean;
    inspecting: boolean;
    search: HTMLInputElement | null;
  } = $props();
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
  const loadLabels = (indices: number[]) => map.labels(indices);
  let opener: HTMLElement | null = null;
  async function inspect(i: number) {
    opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    if (map.selected !== i || !selected) await map.select(i);
    if (map.selected === i && map.current) inspecting = true;
  }
</script>

{#snippet controls()}
  <Layout kind="atlas-controls">
    <Field
      type="search"
      label="Search beatmaps"
      placeholder="Search songs, artists, difficulties, mappers, tags…"
      shortcut="/"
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
    <Dialog
      title="Beatmap filters"
      trigger="Filters"
      variant="outline"
      icon="SlidersHorizontal"
      bind:open={filters}
      description="Filters apply to the map and the list."
    >
      <CollectionPicker
        options={collections}
        bind:value={() => map.filters.collection, (collection) => map.patch({ collection })}
      />
      <Select
        label="Gameplay tag"
        options={tags}
        bind:value={() => map.filters.tag, (tag) => map.patch({ tag })}
      />
      <Layout kind="between">
        <LabelValue size="small" tone="muted">
          {count.toLocaleString()} matching revisions
        </LabelValue>
        <Button variant="outline" onclick={() => map.reset()}>Reset filters</Button>
      </Layout>
    </Dialog>
  </Layout>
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
    title={map.invalidSearch || 'No matching beatmaps'}
    description="Try another search or clear the filters."
  >
    {#snippet action()}<Button
        variant="outline"
        onclick={() => {
          map.reset();
          search?.focus();
        }}
      >
        Reset filters
      </Button>{/snippet}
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
              <Table.Cell>
                <Layout kind="tight">
                  <Button
                    variant="link"
                    size="auto"
                    aria-haspopup="dialog"
                    aria-label={'Inspect ' + item.title + ' · ' + item.difficulty}
                    onclick={() => inspect(index)}
                  >
                    {item.title}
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
        caption={selected ? selected.title + ' · ' + selected.difficulty : ''}
        selectionDescription={selected
          ? [selected.title, selected.artist, selected.difficulty, selected.mapper].join(', ')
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
