<script lang="ts">
  import { tick } from 'svelte';
  import { Button, Layout, Metrics, Field, Select, StateView, Table, Note } from '@osu-toolbox/ui';
  import {
    defaults,
    indexScores,
    ordered,
    matching,
    modes,
    presets,
    months,
    summary,
    percent,
    points,
    type Score,
  } from './model';
  import Plays from './Plays.svelte';

  let { scores, visible }: { scores: Score[]; visible: boolean } = $props();
  let previous = $state<HTMLElement | null>(null);
  let next = $state<HTMLElement | null>(null);
  async function turnPage(direction: 1 | -1) {
    page += direction;
    await tick();
    if (!page) next?.focus();
    else if (start + size >= total) previous?.focus();
  }
  let filters = $state({ ...defaults });
  let search = $state<HTMLInputElement | null>(null);
  let monthly = $state(false);
  let page = $state(0);
  const size = 10;
  const fmt = new Intl.NumberFormat('en-US');
  let rows = $derived(indexScores(scores));
  let sorted = $derived(ordered(rows, filters.order));
  let matches = $derived(matching(sorted, filters));
  let stats = $derived(summary(matches));
  let progress = $derived(months(matches));
  let total = $derived(monthly ? progress.length : matches.length);
  let start = $derived(page * size);
  let players = $derived([
    { value: '', label: 'All players' },
    ...[...new Set(scores.map((s) => s.player))]
      .filter(Boolean)
      .sort()
      .map((value) => ({ value, label: value })),
  ]);
  const rulesets = [
    { value: '', label: 'All modes' },
    ...modes.map((label, i) => ({ value: String(i), label })),
  ];
  const clients = [
    { value: '', label: 'All clients' },
    { value: 'stable', label: 'stable' },
    { value: 'lazer', label: 'lazer' },
  ];
  const orders = [
    { value: 'date', label: 'Newest first' },
    { value: 'pp', label: 'Highest PP' },
    { value: 'accuracy', label: 'Best accuracy' },
  ];

  function set(key: keyof typeof defaults, value: string) {
    filters[key] = value;
    page = 0;
  }
  function reset() {
    filters = { ...defaults };
    page = 0;
    search?.focus();
  }
  function toggle() {
    monthly = !monthly;
    page = 0;
  }
</script>

<Metrics
  items={[
    {
      label: 'Matching plays',
      value: fmt.format(stats.count),
      note: 'of ' + fmt.format(scores.length) + ' total',
    },
    {
      label: 'Full combos',
      value: fmt.format(stats.fc),
      note: stats.count ? percent((100 * stats.fc) / stats.count) + ' of matches' : 'No matches',
    },
    {
      label: 'Mean accuracy',
      value: percent(stats.average),
      note: fmt.format(stats.known) + ' with accuracy',
    },
    { label: 'Best PP', value: points(stats.best), note: fmt.format(stats.ppKnown) + ' with PP' },
  ]}
/>

<Layout>
  <Layout kind="filters">
    <Field
      label="Search"
      type="search"
      placeholder="Map, artist…"
      bind:ref={search}
      bind:value={() => filters.query, (v) => set('query', v)}
    />
    <Select
      label="Player"
      options={players}
      bind:value={() => filters.player, (v) => set('player', v)}
    />
    <Select
      label="Mode"
      options={rulesets}
      bind:value={() => filters.mode, (v) => set('mode', v)}
    />
    <Select
      label="Source"
      options={clients}
      bind:value={() => filters.client, (v) => set('client', v)}
    />
    <Select
      label="Result"
      options={presets}
      bind:value={() => filters.result, (v) => set('result', v)}
    />
    {#if !monthly}
      <Select
        label="Sort by"
        options={orders}
        bind:value={() => filters.order, (v) => set('order', v)}
      />
    {/if}
  </Layout>
  <Layout kind="between">
    <Layout kind="row">
      <Button
        variant={monthly ? 'ghost' : 'secondary'}
        aria-pressed={!monthly}
        onclick={() => monthly && toggle()}
      >
        Scores
      </Button>
      <Button
        variant={monthly ? 'secondary' : 'ghost'}
        aria-pressed={monthly}
        onclick={() => !monthly && toggle()}
      >
        Monthly
      </Button>
    </Layout>
    <Button variant="outline" onclick={reset}>Reset filters</Button>
  </Layout>
  {#if filters.result === 'near'}<Note>
      SS chokes have exactly one non-perfect judgment and no SS.
    </Note>
  {:else if filters.result === 'combo'}<Note>
      Combo chokes have no recorded misses and finish below the known maximum combo without an FC.
    </Note>{/if}

  {#if !matches.length}
    <StateView
      title="No matching plays"
      description="Try a different search or reset the filters to see every play."
    />
  {:else}
    {#if monthly}
      <Table.Root aria-label="Monthly progress">
        <Table.Header>
          <Table.Row>
            {#each ['Month (UTC)', 'Plays', 'Full combos', 'Mean accuracy', 'With accuracy', 'Best PP', 'With PP'] as label (label)}
              <Table.Head scope="col">{label}</Table.Head>
            {/each}
          </Table.Row>
        </Table.Header>
        <Table.Body>
          {#each progress.slice(start, start + size) as month (month.month)}
            <Table.Row>
              <Table.Cell>{month.month}</Table.Cell>
              <Table.Cell numeric>{month.count}</Table.Cell>
              <Table.Cell numeric>{month.fc}</Table.Cell>
              <Table.Cell numeric>{percent(month.average)}</Table.Cell>
              <Table.Cell numeric>{month.known}</Table.Cell>
              <Table.Cell numeric>{points(month.best)}</Table.Cell>
              <Table.Cell numeric>{month.ppKnown}</Table.Cell>
            </Table.Row>
          {/each}
        </Table.Body>
      </Table.Root>
    {:else if visible}
      <Plays rows={matches.slice(start, start + size)} />
    {/if}
    <Layout kind="between">
      <Note live>
        {start + 1}–{Math.min(start + size, total)} of {fmt.format(total)}
        {monthly ? 'months' : 'plays'}
      </Note>
      {#if total > size}
        <Layout kind="row">
          <Button
            variant="outline"
            bind:ref={previous}
            disabled={!page}
            onclick={() => turnPage(-1)}
          >
            Previous
          </Button>
          <Button
            variant="outline"
            bind:ref={next}
            disabled={start + size >= total}
            onclick={() => turnPage(1)}
          >
            Next
          </Button>
        </Layout>
      {/if}
    </Layout>
    <Note>
      Linked plays count once under either client. A dash means unavailable. Averages use only
      recorded values.
    </Note>
  {/if}
</Layout>
