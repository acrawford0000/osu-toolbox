<script lang="ts">
  import { tick } from 'svelte';
  import {
    Button,
    CollectionPicker,
    copyPin,
    ComparisonFields,
    ToggleFilter,
    FilterPanel,
    Field,
    Icon,
    LabelValue,
    Layout,
    Note,
    RangeField,
    Select,
  } from '@osu-toolbox/ui';
  import {
    criteria,
    conflicts,
    defaultFilters,
    difficultyFields,
    numericInput,
    modOptions,
    modPatch,
    modSelection,
    type Filters,
  } from '@osu-toolbox/score-queries';
  import { modes, presets, sortOptions } from './play';
  import type { Workspace } from './workspace.svelte';
  let {
    view,
    search = $bindable(null),
    open = $bindable(false),
  }: { view: Workspace; search?: HTMLInputElement | null; open?: boolean } = $props();
  let f = $derived(view.filters);
  let collections = $derived(view.collections);
  let selection = $derived(
    f.collection && copyPin(f.collection.id)
      ? f.collection
      : collections.items.find(
          (item) => item.id === f.collection?.id && item.revision === f.collection.revision,
        ),
  );
  let options = $derived([
    { value: '', label: 'All beatmaps' },
    ...(f.collection && !selection
      ? [{ value: 'unavailable', label: 'Unavailable · ' + f.collection.label }]
      : []),
    ...collections.items.map((item) => ({
      value: item.id,
      label: item.label + ' (' + item.count.toLocaleString() + ')',
    })),
  ]);

  function selectCollection(id: string) {
    const item = collections.items.find((choice) => choice.id === id);
    if (!item && id) return;
    view.patch({
      collection: item
        ? {
            id: item.id,
            revision: item.revision,
            label: item.label,
            exclude: f.collection?.exclude ?? false,
          }
        : null,
    });
  }
  let active = $derived(
    criteria(f, presets.find((p) => p.value === f.preset)?.label ?? 'All plays'),
  );
  let source = $derived(f.includeLazer ? (f.includeStable ? 'all' : 'lazer') : 'stable');
  const mods = $derived(modOptions(view.summary.allMods));
  const limits = [
    [
      ['minStars', 'Min stars'],
      ['maxStars', 'Max stars'],
    ],
    [
      ['minPp', 'Min PP'],
      ['maxPp', 'Max PP'],
    ],
    [
      ['minAccuracy', 'Min accuracy (%)'],
      ['maxAccuracy', 'Max accuracy (%)'],
    ],
    [
      ['maxMisses', 'Misses from 1 to'],
      ['maxNon300', 'Non-300s from 1 to'],
    ],
  ] as const;
  const showAll = { value: '', label: 'All players' };
  const both = [
    { value: 'all', label: 'stable + lazer' },
    { value: 'stable', label: 'stable' },
    { value: 'lazer', label: 'lazer' },
  ];
  export async function reset() {
    view.patch({ ...defaultFilters, mode: '' });
    await tick();
    search?.focus();
  }
  function setValue<K extends keyof Filters>(key: K, value: Filters[K]) {
    view.patch({ [key]: value });
  }
</script>

<FilterPanel bind:open onopen={() => void collections.list()}>
  {#snippet toolbar(toggle)}
    <Layout kind="toolbar">
      <Field
        type="search"
        compact
        shortcut="/"
        label="Search scores"
        bind:ref={search}
        placeholder="Search songs, artists, difficulties, mappers…"
        bind:value={() => f.search, (search) => view.patch({ search }, true)}
      />
      <Select
        compact
        icon="UserRound"
        label="Player"
        options={[showAll, ...view.summary.players]}
        bind:value={() => f.player, (v) => setValue('player', v)}
      />
      <Select
        compact
        label="Mode"
        options={modes}
        bind:value={() => f.mode, (v) => setValue('mode', v)}
      />
      <Select
        compact
        icon="HardDrive"
        label="Source"
        options={both}
        bind:value={
          () => source,
          (v) => view.patch({ includeStable: v !== 'lazer', includeLazer: v !== 'stable' })
        }
      />
      {@render toggle()}
      <Layout kind="pair">
        <Select
          compact
          label="Sort by"
          options={sortOptions.map((o) =>
            o.value === 'pp' && f.ascending ? { ...o, label: 'Lowest PP' } : o,
          )}
          bind:value={() => f.sort, (v) => setValue('sort', v)}
        />
        <Button
          variant="outline"
          aria-label={f.ascending ? 'Sort descending' : 'Sort ascending'}
          onclick={() => setValue('ascending', !f.ascending)}
        >
          <Icon name={f.ascending ? 'ArrowUp' : 'ArrowDown'} />
        </Button>
      </Layout>
    </Layout>
  {/snippet}
  {#snippet children(close)}
    <Layout kind="filter-grid">
      <Layout kind={collections.canRefresh ? 'field-action' : 'tight'}>
        <CollectionPicker
          enabled={!view.sample}
          onpick={(id, label) =>
            view.patch({
              collection: {
                id,
                label,
                revision: copyPin(id)!.version,
                exclude: f.collection?.exclude ?? false,
              },
            })}
          {options}
          disabled={collections.refreshing || collections.loading}
          bind:value={() => selection?.id ?? (f.collection ? 'unavailable' : ''), selectCollection}
        />
        {#if collections.canRefresh}
          <Button
            variant="outline"
            aria-label="Refresh collections"
            title="Refresh collections without rescanning scores or songs"
            disabled={collections.refreshing || collections.loading}
            onclick={() => collections.refresh()}
          >
            <Icon name="RefreshCw" />
          </Button>
        {/if}
      </Layout>
      <Select
        label="Collection filter"
        options={[
          { value: 'include', label: 'Include only' },
          { value: 'exclude', label: 'Exclude' },
        ]}
        disabled={!f.collection || !selection}
        bind:value={
          () => (f.collection?.exclude ? 'exclude' : 'include'),
          (value) => {
            if (f.collection)
              view.patch({ collection: { ...f.collection, exclude: value === 'exclude' } });
          }
        }
      />
      <Field label="From" type="date" bind:value={() => f.from, (v) => setValue('from', v)} />
      <Field label="Through" type="date" bind:value={() => f.to, (v) => setValue('to', v)} />
      <Select
        label="Hide later full combos"
        options={[
          { value: '', label: 'Show all' },
          { value: 'same', label: 'Same settings' },
          { value: 'any', label: 'Any settings' },
        ]}
        bind:value={
          () => f.hideCleared, (v) => setValue('hideCleared', v as Filters['hideCleared'])
        }
      />
    </Layout>

    {#if collections.refreshError}<p role="alert">{collections.refreshError}</p>{/if}
    {#if collections.refreshing}
      <Note live>Refreshing collections…</Note>
    {:else if collections.loading}
      <Note live>Loading collections…</Note>
    {:else if view.collectionError || collections.problem}
      <Layout kind="row">
        <p role="alert">{view.collectionError || collections.problem}</p>
        <Button variant="outline" size="sm" onclick={() => view.reloadCollections()}>
          Try again
        </Button>
      </Layout>
    {:else if !collections.items.length}
      <Note>
        No game collections found. Check your osu!stable and osu!lazer installations in Global
        Settings.
      </Note>
    {:else if f.collection && !collections.refreshMessage}
      <Note>
        Collections match exact beatmap revisions across stable and lazer. Source filters apply to
        the plays.
      </Note>
    {/if}
    {#if collections.refreshMessage && !collections.loading}<Note live>
        {collections.refreshMessage}
      </Note>{/if}
    {#if f.modMatch === 'exclude' && f.mod}
      <Layout kind="row">
        <Note>Saved exclusion · {f.mod}</Note>
        <Button
          size="sm"
          variant="outline"
          onclick={() => view.patch({ mod: '', modMatch: 'contains' })}
        >
          Clear excluded mods
        </Button>
      </Layout>
    {:else}
      <ToggleFilter
        {...mods}
        bind:selection={
          () => modSelection(f.mod, f.modMatch), (value) => view.patch(modPatch(value))
        }
      />
    {/if}
    <Layout kind="filter-limits">
      {#each limits as pair (pair[0][0])}
        <Layout kind="filter-pair">
          {#each pair as [key, label] (key)}
            <RangeField
              {label}
              value={f[key]}
              max={key.endsWith('Accuracy') ? 100 : undefined}
              step={key === 'maxMisses' || key === 'maxNon300' ? '1' : 'any'}
              min={key === 'maxMisses' || key === 'maxNon300' ? 1 : 0}
              change={(value) => view.patch({ [key]: key === 'minStars' ? (value ?? 0) : value })}
            />
          {/each}
        </Layout>
      {/each}
    </Layout>
    <Note>
      Search by played difficulty, including mods. Try ar&gt;10, stars&gt;5 od=9 ar=10 or pp&gt;=200
      acc&gt;=98 misses=0. Unknown values are skipped. Dates use UTC.
    </Note>
    <ComparisonFields
      fields={difficultyFields}
      model={numericInput}
      bind:query={() => f.search, (search) => view.patch({ search }, true)}
    />
    <Layout kind="between">
      <Note>
        {view.loading
          ? 'Filtering…'
          : view.result?.total === 1
            ? '1 matching play'
            : (view.result?.total ?? 0) + ' matching plays'}
      </Note>
      <Layout kind="row">
        <Button variant="ghost" onclick={reset}>Reset filters</Button>
        <Button variant="outline" onclick={close}>Done</Button>
      </Layout>
    </Layout>
  {/snippet}
</FilterPanel>
<Layout kind="between">
  <Layout kind="row">
    {#each active as chip (chip.label)}
      <Button
        size="sm"
        variant="secondary"
        aria-label={'Remove ' + chip.label}
        onclick={() => view.patch(chip.patch)}
      >
        <LabelValue truncate size="tiny" tone="accent">{chip.label}</LabelValue><Icon
          name="X"
          size={14}
        />
      </Button>
    {/each}
    <LabelValue size="small">
      <strong aria-live="polite">
        {view.loading
          ? 'Searching…'
          : (view.result?.total ?? 0).toLocaleString() +
            (view.result?.total === 1 ? ' play' : ' plays') +
            (f.preset === 'oneMiss' ? ' with exactly one miss' : '')}
      </strong>
    </LabelValue>
  </Layout>
  <Layout kind="row">
    <LabelValue size="tiny" tone="muted">
      {view.result?.maps ?? 0} maps · {view.result?.fcs ?? 0} FCs · {view.result?.years.length ?? 0}
      {view.result?.years.length === 1 ? 'year' : 'years'}
    </LabelValue>
    {#if view.desktop}
      <LabelValue size="tiny" tone="muted">
        {view.checking
          ? 'Checking replays…'
          : view.replayWarning
            ? 'Replay check incomplete'
            : view.local.length + ' local replays on page'}
      </LabelValue>
    {/if}
    <Layout kind="line">
      <Icon name="Calculator" size={14} /><LabelValue size="tiny" tone="muted">
        {view.calculator === 'lazer' ? 'Lazer 2026' : 'rosu-pp'}
      </LabelValue>
    </Layout>
  </Layout>
</Layout>
{#each conflicts(f) as conflict (conflict.label)}
  <Layout kind="row">
    <Note>{conflict.reason ?? 'These filters conflict.'}</Note><Button
      variant="outline"
      onclick={() => view.patch(conflict.patch)}
    >
      {conflict.label}
    </Button>
  </Layout>
{/each}
