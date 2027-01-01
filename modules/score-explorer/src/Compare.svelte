<script lang="ts">
  import { songTitle } from '@osu-toolbox/ui';
  import {
    Button,
    ComparisonPanel,
    ComparisonRow,
    SearchField,
    Icon,
    LabelValue,
    Layout,
    Pager,
    Select,
    StateView,
    Table,
  } from '@osu-toolbox/ui';
  import { formatMetric, modDescription, scoreMods, type Score } from '@osu-toolbox/score-queries';
  import { resultSizes, type Workspace } from './workspace.svelte';
  import { acc, day, modes, pp } from './play';

  let { view, search = $bindable(null) }: { view: Workspace; search?: HTMLInputElement | null } =
    $props();

  let choices = $derived(view.summary.players);
  let left = $derived(
    choices.find((player) => player.value === view.filters.player)?.label ?? 'Player 1',
  );
  let right = $derived(
    choices.find((player) => player.value === view.playerB)?.label ?? 'Player 2',
  );
  let result = $derived(view.comparison);

  function switchPlayer(player: string) {
    if (view.playerB === player) view.playerB = view.filters.player;
    view.patch({ player });
  }

  // Match formatMetric's one-decimal rounding without parsing localized display strings.
  const oneDecimal = new Intl.NumberFormat('en-US', {
    useGrouping: false,
    maximumFractionDigits: 1,
  });
  function displayed(value?: number | null) {
    return value != null && Number.isFinite(value) ? Number(oneDecimal.format(value)) : null;
  }

  function side(name: string, score?: Score, opponent?: Score) {
    if (!score) return { name, empty: 'No matching play' };
    const own = displayed(score.pp);
    const other = displayed(opponent?.pp);
    return {
      name,
      label: day(score),
      lead:
        own !== null && other !== null && own > other ? '+' + pp(own - other) + ' pp' : undefined,
      metrics: [
        { label: 'PP', value: pp(score.pp) },
        { label: 'Accuracy', value: acc(score.accuracy) },
        { label: 'Misses', value: String(score.misses) },
        {
          label: 'Combo',
          value: String(score.combo),
          detail: score.maxCombo ? '/ ' + score.maxCombo : undefined,
        },
      ],
      actionPrefix: 'Inspect ' + songTitle(score) + ' · ' + score.difficulty + ' for',
      onclick: () => view.showDetails(score),
    };
  }
</script>

{#snippet rows()}
  {#each result?.rows ?? [] as row (row.key)}
    {@const score = row.a ?? row.b}
    {#if score}
      <ComparisonRow
        list={view.compareList}
        label={songTitle(score) + ' · ' + score.difficulty}
        heading={songTitle(score)}
        byline={score.artist + ' · ' + score.difficulty}
        src={view.artwork[score.id] ?? (row.b && view.artwork[row.b.id])}
        tag={scoreMods(score)}
        tagTitle={modDescription(score)}
        left={side(left, row.a, row.b)}
        right={side(right, row.b, row.a)}
      >
        {#snippet meta()}
          <LabelValue tone="muted"><Icon name="Star" size={14} /></LabelValue>
          <LabelValue size="tiny"><strong>{formatMetric(score.stars, 2, '')}</strong></LabelValue>
        {/snippet}
      </ComparisonRow>
    {/if}
  {/each}
{/snippet}

{#snippet pagination()}
  <Pager
    page={result?.page ?? 0}
    size={view.compareSize}
    pageSize={{ choices: resultSizes, change: (size) => view.changeResultSize(size) }}
    total={result?.total ?? 0}
    noun="comparisons"
    change={(page) => view.refresh(page)}
  />
{/snippet}

{#if choices.length < 2}
  <StateView
    title="Two players needed"
    description="Import scores from another player to compare their best plays."
  />
  {@render pagination()}
{:else}
  <ComparisonPanel
    {pagination}
    label={view.compareList ? 'Comparison results' : 'Player comparisons'}
    busy={view.loading}
    pageKey={result?.rows[0]?.key}
  >
    {#snippet controls()}
      <SearchField
        compact
        label="Search comparisons"
        quick
        placeholder="Search songs, artists, difficulties, mappers…"
        bind:ref={search}
        bind:value={() => view.filters.search, (search) => view.patch({ search }, true)}
      />
      <Select
        compact
        label="First player"
        icon="UserRound"
        options={choices}
        bind:value={() => view.filters.player, switchPlayer}
      />
      <Select
        compact
        label="Second player"
        icon="UserRound"
        options={choices.filter((p) => p.value !== view.filters.player)}
        bind:value={
          () => view.playerB,
          (player) => {
            view.playerB = player;
            void view.refresh();
          }
        }
      />
      <Select
        compact
        label="Mode"
        options={modes}
        bind:value={() => view.filters.mode, (mode) => view.patch({ mode })}
      />
    {/snippet}
    {#snippet summary()}
      <Layout kind="between">
        <Layout kind="row">
          {#if result}
            <LabelValue size="small">
              <strong>{result.shared.toLocaleString()} shared</strong>
            </LabelValue>
            <LabelValue size="small" tone="muted" truncate title={left}>
              · {result.onlyA.toLocaleString()} only for {left}
            </LabelValue>
            <LabelValue size="small" tone="muted" truncate title={right}>
              · {result.onlyB.toLocaleString()} only for {right}
            </LabelValue>
          {/if}
          <LabelValue size="small" tone="muted">
            Best PP on the same map revision, ruleset and settings.
          </LabelValue>
        </Layout>
        <Button
          variant="outline"
          aria-pressed={view.unmatched}
          onclick={() => {
            view.unmatched = !view.unmatched;
            void view.refresh();
          }}
        >
          {view.unmatched ? 'Show shared only' : 'Include unmatched'}
        </Button>
      </Layout>
    {/snippet}
    {#if result?.rows.length}
      {#if view.compareList}
        <Layout kind="frame">
          <Table.Root aria-label="Player comparisons" density="compact">
            <Table.Header>
              <Table.Row>
                <Table.Head scope="col">Beatmap</Table.Head>
                <Table.Head scope="col">
                  <LabelValue truncate title={left}>{left}</LabelValue>
                </Table.Head>
                <Table.Head scope="col">
                  <LabelValue truncate title={right}>{right}</LabelValue>
                </Table.Head>
              </Table.Row>
            </Table.Header>
            <Table.Body>{@render rows()}</Table.Body>
          </Table.Root>
        </Layout>
      {:else}
        {@render rows()}
      {/if}
    {:else if view.loading}
      <StateView kind="loading" title="Comparing plays…" />
    {:else if !view.error}
      <StateView
        title="No comparisons"
        description={view.unmatched
          ? 'Try another search, mode or player.'
          : 'Try including unmatched scores or choosing another player.'}
      >
        {#snippet action()}
          {#if view.filters.search}
            <Button
              variant="outline"
              onclick={() => {
                view.patch({ search: '' });
                search?.focus();
              }}
            >
              Clear search
            </Button>
          {/if}
        {/snippet}
      </StateView>
    {/if}
  </ComparisonPanel>
{/if}
