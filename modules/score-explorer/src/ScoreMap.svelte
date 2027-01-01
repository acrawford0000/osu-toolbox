<script lang="ts">
  import { songTitle, songTitles } from '@osu-toolbox/ui';
  import {
    AtlasWorkspace,
    Button,
    Checkbox,
    ComparisonPanel,
    Dialog,
    SearchField,
    Icon,
    LabelValue,
    Layout,
    Note,
    Pager,
    PointAtlas,
    Select,
    StateView,
  } from '@osu-toolbox/ui';
  import { tagLabel, type Score } from '@osu-toolbox/score-queries';
  import { resultSizes, type Workspace } from './workspace.svelte';
  import { modes, pp } from './play';
  import MapRows from './MapRows.svelte';
  import MapSelection from './MapSelection.svelte';

  let {
    view,
    play,
    search = $bindable(null),
  }: {
    view: Workspace;
    play: (score: Score) => Promise<boolean>;
    search?: HTMLInputElement | null;
  } = $props();

  const sources = [
    { value: '', label: 'All sources' },
    { value: 'stable', label: 'stable' },
    { value: 'lazer', label: 'lazer' },
  ];
  const results = [
    { value: '', label: 'All results' },
    { value: 'fc', label: 'Full combos' },
    { value: 'ss', label: 'SS scores' },
    { value: 'miss', label: 'With misses' },
  ];
  let map = $derived(view.map);
  let filters = $derived(map.filters);
  let tags = $derived(view.patterns);
  let data = $derived.by(() => {
    const original = map.data;
    if (!original || songTitles.mode === 'original') return original;
    const landmarks = original.landmarks.map((point) => {
      if (!point.titleReading && !point.titleRomanized) return point;
      const label = songTitle({
        title: point.label,
        titleReading: point.titleReading,
        titleRomanized: point.titleRomanized,
      });
      return label === point.label ? point : { index: point.index, label };
    });
    return { ...original, landmarks };
  });
  let score = $derived(map.score);
  let count = $derived(map.matches.length);
  let options = $derived.by(() => {
    const values = [...(data?.tags ?? [])];
    if (filters.tag && filters.tag !== '__untagged' && !values.includes(filters.tag))
      values.push(filters.tag);
    return [
      { value: '', label: 'All tags' },
      { value: '__untagged', label: 'Untagged' },
      ...values
        .map((value) => ({ value, label: tagLabel(value) }))
        .sort((a, b) => a.label.localeCompare(b.label)),
    ];
  });
  let applied = $derived(
    [
      { key: 'source', label: filters.source },
      {
        key: 'tag',
        label: filters.tag && options.find(({ value }) => value === filters.tag)?.label,
      },
      {
        key: 'result',
        label: filters.result && results.find(({ value }) => value === filters.result)?.label,
      },
    ].filter(({ label }) => label),
  );

  async function open(index: number) {
    const selected = await map.select(index);
    if (selected && view.section === 'map') view.showDetails(selected);
  }
</script>

{#snippet toolbar()}
  <Layout kind="atlas-controls">
    <SearchField
      quick
      compact
      label="Search score map"
      placeholder="Search songs, artists, difficulties, mappers, tags…"
      bind:ref={search}
      bind:value={() => filters.search, (search) => map.patch({ search }, true)}
    />
    <Select
      label="Player"
      compact
      icon="UserRound"
      options={[{ value: '', label: 'All players' }, ...view.summary.players]}
      bind:value={() => filters.player, (player) => map.patch({ player })}
    />
    <Select
      label="Mode"
      compact
      options={modes}
      bind:value={() => filters.mode, (mode) => map.patch({ mode })}
    />
    <Dialog
      trigger="Filters"
      icon="SlidersHorizontal"
      variant="outline"
      title="Score map filters"
      description="Changes apply to both Map and List. Explore keeps its own filters."
      bind:open={map.filtersOpen}
    >
      <Select
        label="Source"
        options={sources}
        bind:value={() => filters.source ?? '', (source) => map.patch({ source })}
      />
      <Select
        label="Gameplay tag"
        {options}
        bind:value={() => filters.tag ?? '', (tag) => map.patch({ tag })}
      />
      <Select
        label="Result"
        options={results}
        bind:value={() => filters.result ?? '', (result) => map.patch({ result })}
      />
      <Layout kind="between">
        <LabelValue size="small" tone="muted">{count.toLocaleString()} matching plays</LabelValue>
        <Button variant="outline" onclick={() => map.reset()}>Reset filters</Button>
      </Layout>
    </Dialog>
  </Layout>
  {#if applied.length}
    <Layout kind="row">
      {#each applied as filter (filter.key)}
        <Button
          size="sm"
          variant="secondary"
          aria-label={'Remove ' + filter.label + ' filter'}
          onclick={() => {
            map.patch({ [filter.key]: '' });
            search?.focus();
          }}
        >
          {filter.label}<Icon name="X" size={14} />
        </Button>
      {/each}
    </Layout>
  {/if}
{/snippet}

{#snippet overview()}
  <Layout kind="between">
    <Layout kind="line">
      <p>
        <strong aria-live="polite">
          {#if data}
            {count.toLocaleString()}{count !== data.ids.length
              ? ' of ' + data.ids.length.toLocaleString()
              : ''}
            {data.ids.length === 1 ? 'play' : 'plays'}
          {/if}
        </strong>
        <LabelValue size="small" tone="muted">
          {data ? ' · ' : ''}One circle per play · Grouped by mode and gameplay tags
        </LabelValue>
      </p>
      <Dialog
        iconOnly
        trigger="About the score map"
        icon="CircleQuestionMark"
        variant="ghost"
        title="About the score map"
        description="Every play has one circle. Copies linked across stable and lazer count once. Each retry has its own place."
        bind:open={map.helpOpen}
      >
        <p>
          Drag to pan and scroll to zoom. Select a circle to see the play. Use the arrow keys to
          move between plays and Enter for details.
        </p>
        <p>
          Search matches every gameplay tag, even if a play belongs to a different region. List
          shows matching plays from newest to oldest.
        </p>
        {#if view.desktop?.patterns}
          <p>
            Community tags take priority. Local analysis checks all players and modes and estimates
            missing tags for native maps. Conversions and unresolved maps stay untagged.
          </p>
          {#if tags.report}
            <LabelValue size="small" tone="muted">
              Community · {tags.report.communityVersion} · Model · {tags.report.version}
            </LabelValue>
          {/if}
        {/if}
        {#if score}
          <Note>
            <strong>{songTitle(score)} · {score.difficulty}</strong><br />
            {#if map.pattern && (filters.estimated || map.pattern.source === 'community')}
              {map.pattern.source === 'community' ? 'Community tags' : 'Estimated tags'} · {map.pattern.tags
                .map(tagLabel)
                .join(', ')}
            {:else}
              Untagged{map.pattern ? ' · Estimates hidden' : ''}
            {/if}
          </Note>
        {/if}
      </Dialog>
    </Layout>
    {#if view.desktop?.patterns}
      <Layout kind="row">
        <Checkbox
          label="Include estimates"
          bind:checked={() => filters.estimated, (estimated) => map.patch({ estimated })}
        />
        {#if tags.analyzing}
          <LabelValue tone="muted" size="small">
            {tags.stopping ? 'Stopping…' : 'Analyzing…'}
            {#if tags.total}{tags.processed.toLocaleString()} / {tags.total.toLocaleString()}{/if}
          </LabelValue>
          <Button
            size="sm"
            variant="outline"
            disabled={tags.stopping}
            onclick={() => tags.cancel()}
          >
            Cancel analysis
          </Button>
        {:else}
          <Button
            size="sm"
            variant="ghost"
            disabled={!data || map.loading}
            onclick={() => view.analyzePatterns()}
          >
            <Icon name="Layers" />Analyze local maps
          </Button>
        {/if}
      </Layout>
    {/if}
  </Layout>
  {#if tags.error}
    <Layout kind="between">
      <p role="alert">{tags.error}</p>
      <Button
        size="sm"
        variant="outline"
        disabled={map.loading || tags.analyzing}
        onclick={() => map.refresh(true)}
      >
        Reload tags
      </Button>
    </Layout>
  {:else if tags.stopped}
    <Note live>Analysis stopped. Run it again to reuse completed batches.</Note>
  {/if}
{/snippet}

{#snippet status()}
  {#if map.error}
    <StateView kind="error" title="Score map unavailable" description={map.error}>
      {#snippet action()}<Button variant="outline" onclick={() => map.refresh(true)}>
          Try again
        </Button>{/snippet}
    </StateView>
  {:else if map.loading || !data}
    <StateView kind="loading" title="Loading score map…" />
  {:else if data.ids.length}
    <StateView title="No matching plays" description="Try another search or clear the map filters.">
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
  {:else}
    <StateView title="No plays yet" description="Import a score history to see your map." />
  {/if}
{/snippet}

{#if map.list}
  <ComparisonPanel stickyPager={false} label="Score list" pageKey={map.page} busy={map.loading}>
    {#snippet summary()}
      <Layout>
        {@render toolbar()}
        {@render overview()}
      </Layout>
    {/snippet}
    {#if data && count && !map.error}
      <MapRows {map} />
    {:else}
      {@render status()}
    {/if}
    {#snippet pagination()}
      {#if data && count && !map.error}
        <Layout>
          <Pager
            page={map.page}
            size={map.size}
            total={count}
            noun="plays"
            change={(page) => map.readRows(page)}
            pageSize={{
              choices: resultSizes,
              label: 'Plays per page',
              change: (size) => map.changeSize(size),
            }}
          />
          <MapSelection {view} {play} />
        </Layout>
      {/if}
    {/snippet}
  </ComparisonPanel>
{:else}
  <AtlasWorkspace>
    {@render toolbar()}
    {@render overview()}
    {#if data && count && !map.error}
      <PointAtlas
        label="Score map"
        {data}
        matches={map.matches}
        related={map.attempts}
        selected={map.selected}
        caption={score
          ? songTitle(score) + (score.pp == null ? '' : ' · ' + pp(score.pp) + ' PP')
          : ''}
        selectionDescription={score && score.id === map.selectedId
          ? [
              songTitle(score),
              score.difficulty,
              score.playerGroup?.label ?? score.player,
              score.date,
              pp(score.pp) + ' PP',
              'Attempt ' + (map.attempts.indexOf(map.selected) + 1) + ' of ' + map.attempts.length,
            ].join(', ')
          : ''}
        bind:camera={map.camera}
        onselect={(index) => void map.select(index)}
        onopen={open}
      />
      <MapSelection {view} {play} />
    {:else}
      {@render status()}
    {/if}
  </AtlasWorkspace>
{/if}
