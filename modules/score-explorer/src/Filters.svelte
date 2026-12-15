<script lang="ts">
  import { tick } from 'svelte';
  import {
    Button,
    Dialog,
    Field,
    Icon,
    LabelValue,
    Layout,
    Note,
    RangeField,
    Select,
  } from '@osu-toolbox/ui';
  import { criteria, conflicts, defaultFilters, type Filters } from '@osu-toolbox/score-queries';
  import { modes, presets, sortOptions, choices } from './play';
  import type { Workspace } from './workspace.svelte';
  let { view, search = $bindable(null) }: { view: Workspace; search?: HTMLInputElement | null } =
    $props();
  let f = $derived(view.filters);
  let active = $derived(
    criteria(f, presets.find((p) => p.value === f.preset)?.label ?? 'All plays'),
  );
  let source = $derived(f.includeLazer ? (f.includeStable ? 'all' : 'lazer') : 'stable');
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
    variant="outline"
    wide
    title="Filters"
    icon="SlidersHorizontal"
    description="Results update as you change each filter. Dates use UTC."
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
    <Layout kind="between">
      <Note live>
        {view.loading ? 'Filtering…' : (view.result?.total ?? 0) + ' matching plays'}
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
            ' plays' +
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
