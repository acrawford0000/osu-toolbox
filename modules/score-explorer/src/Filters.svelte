<script lang="ts">
  import { tick } from 'svelte';
  import {
    Button,
    CollectionPicker,
    copyPin,
    Dialog,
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
    numericSearchValue,
    setNumericSearchValue,
    validNumericSearchValue,
    type Filters,
  } from '@osu-toolbox/score-queries';
  import { modes, presets, sortOptions, choices } from './play';
  import type { Workspace } from './workspace.svelte';
  let { view, search = $bindable(null) }: { view: Workspace; search?: HTMLInputElement | null } =
    $props();
  let f = $derived(view.filters);
  let open = $state(false);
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
  const difficultyFields = [
    ['ar', 'Approach rate (AR)'],
    ['od', 'Overall difficulty (OD)'],
    ['cs', 'Circle size (CS)'],
    ['hp', 'HP drain (HP)'],
  ] as const;
  let drafts = $state<Record<string, string>>({});
  function editDifficulty(key: string, value: string) {
    drafts[key] = value;
    if (validNumericSearchValue(value))
      view.patch({ search: setNumericSearchValue(f.search, key, value) }, true);
  }
  const limits = [
    ['minStars', 'Min stars'],
    ['maxStars', 'Max stars'],
    ['minPp', 'Min PP'],
    ['maxPp', 'Max PP'],
    ['minAccuracy', 'Min accuracy (%)'],
    ['maxAccuracy', 'Max accuracy (%)'],
    ['maxMisses', 'Misses from 1 to'],
    ['maxNon300', 'Non-300s from 1 to'],
  ] as const;
  const showAll = { value: '', label: 'All players' };
  const both = [
    { value: 'all', label: 'stable + lazer' },
    { value: 'stable', label: 'stable' },
    { value: 'lazer', label: 'lazer' },
  ];
  export async function reset() {
    drafts = {};
    view.patch({ ...defaultFilters, mode: '' });
    await tick();
    search?.focus();
  }
  function setValue<K extends keyof Filters>(key: K, value: Filters[K]) {
    view.patch({ [key]: value });
  }
</script>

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
  <Dialog
    trigger="Filters"
    bind:open={
      () => open,
      (value) => {
        open = value;
        if (value) {
          drafts = {};
          void collections.list();
        }
      }
    }
    variant="outline"
    wide
    title="Filters"
    icon="SlidersHorizontal"
    description="Combine words and filters in Search scores. Try stars>5 od=9 ar=10 or pp>=200 acc>=98 misses=0. Dates use UTC."
  >
    <Layout kind="grid">
      <Select
        label="Result"
        options={[{ value: 'all', label: 'All plays' }, ...presets]}
        bind:value={() => f.preset, (v) => setValue('preset', v)}
      />
      <Select
        label="Results per beatmap"
        options={[
          { value: 'all', label: 'Every play' },
          { value: 'best', label: 'Best per map' },
        ]}
        bind:value={
          () => (f.bestPerMap ? 'best' : 'all'), (v) => setValue('bestPerMap', v === 'best')
        }
      />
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
        No game collections found. Add an osu!stable or osu!lazer installation and refresh the music
        library.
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
    <Layout kind="grid">
      <Select
        label="Mods"
        options={[{ value: '', label: 'Any mods' }, ...choices(view.summary.modChoices)]}
        bind:value={() => f.mod, (v) => setValue('mod', v)}
      />
      <Select
        label="Match mods"
        options={[
          { value: 'exact', label: 'Exact match' },
          { value: 'contains', label: 'Includes' },
          { value: 'exclude', label: 'Excludes' },
        ]}
        bind:value={() => f.modMatch, (v) => setValue('modMatch', v as Filters['modMatch'])}
      />
      {#each limits as [key, label] (key)}
        <RangeField
          {label}
          value={f[key]}
          max={key.endsWith('Accuracy') ? 100 : undefined}
          step={key === 'maxMisses' || key === 'maxNon300' ? '1' : 'any'}
          min={key === 'maxMisses' || key === 'maxNon300' ? 1 : 0}
          change={(value) => view.patch({ [key]: key === 'minStars' ? (value ?? 0) : value })}
        />
      {/each}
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
    <Note>
      Enter a number or comparison like &gt;=8.5. These fields update Search scores. Plays with
      missing difficulty values are skipped when you filter by them.
    </Note>
    <Layout kind="grid">
      {#each difficultyFields as [key, label] (key)}
        <Field
          {label}
          placeholder="Any"
          error={validNumericSearchValue(drafts[key] ?? '')
            ? undefined
            : 'Enter a number or comparison, like >=8.5.'}
          bind:value={
            () => drafts[key] ?? numericSearchValue(f.search, key),
            (value) => editDifficulty(key, value)
          }
        />
      {/each}
    </Layout>
    <Layout kind="between">
      <Note live>
        {view.loading
          ? 'Filtering…'
          : view.result?.total === 1
            ? '1 matching play'
            : (view.result?.total ?? 0) + ' matching plays'}
      </Note><Button variant="outline" onclick={reset}>Reset filters</Button>
    </Layout>
  </Dialog>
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
      {view.result?.maps ?? 0} maps · {view.result?.fcs ?? 0} FCs · {view.result?.years.length ?? 0} years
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
