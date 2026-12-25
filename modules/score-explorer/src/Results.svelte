<script lang="ts">
  import { tick, untrack } from 'svelte';
  import {
    Button,
    Modal,
    HistoryChart,
    LabelValue,
    Icon,
    Layout,
    Note,
    PageHeader,
    Pager,
    Panel,
    Select,
    StateView,
    Table,
  } from '@osu-toolbox/ui';
  import { patternLabel, type Score } from '@osu-toolbox/score-queries';
  import type { LibrarySession } from './library.svelte';
  import type { Workspace } from './workspace.svelte';
  import { pp, acc, modes } from './play';
  import Actions from './Actions.svelte';
  import Filters from './Filters.svelte';
  import Plays from './Plays.svelte';
  import Attempt from './Attempt.svelte';
  import Retry from './Retry.svelte';
  import Compare from './Compare.svelte';
  import ScoreMap from './ScoreMap.svelte';
  let modal = $state<Modal>();
  async function step(delta: number) {
    await view.step(delta);
    await tick();
    modal?.resetScroll(document.activeElement === document.body);
  }
  function showAttempt(score: Score) {
    view.showDetails(score);
    modal?.resetScroll(true);
  }
  let {
    view,
    session,
    navigate,
    play,
  }: {
    view: Workspace;
    session: LibrarySession;
    navigate: (section: 'scores') => void;
    play: (score: Score) => Promise<boolean>;
  } = $props();
  // The shared player can discover new sources or refresh collections while
  // Score Explorer is mounted. Defer refreshing an open play until it closes.
  function syncCollections() {
    const current = view;
    if (session.busy !== 'Scanning scores' && !current.details && current.collections.outdated)
      untrack(() => current.reloadCollections());
  }
  $effect(syncCollections);
  let search = $state<HTMLInputElement | null>(null);
  let filters = $state<Filters>();
  const titles = {
    scores: 'Explore scores',
    progress: 'Progression',
    retry: 'Retry list',
    map: 'Score map',
    compare: 'Compare players',
  };
  let points = $derived(view.result?.points ?? []);
  let choices = $derived(view.summary.players);
  let page = $state(0);
  let coverage = $derived(view.result?.coverage ?? []);
  let offset = $derived(Math.min(page, Math.max(0, Math.ceil(points.length / 18) - 1)));
  let trendVisible = $state(true);
  let trendLabel = $derived(
    { pp: 'Performance points', accuracy: 'Accuracy', stars: 'Stars' }[view.metric],
  );
  let trend = $derived(
    points.flatMap((p) => {
      const timestamp = Date.parse(
        p.period + (p.period.length === 4 ? '-01-01' : '-01') + 'T00:00:00Z',
      );
      return p.value != null && Number.isFinite(timestamp) ? [{ timestamp, value: p.value }] : [];
    }),
  );
  let visiblePoints = $derived(
    points
      .slice()
      .reverse()
      .slice(offset * 18, offset * 18 + 18),
  );
  let visiblePeriods = $derived(new Set(visiblePoints.map((p) => p.period)));
  function shortcut(e: KeyboardEvent) {
    if (
      e.defaultPrevented ||
      e.altKey ||
      e.ctrlKey ||
      e.metaKey ||
      e.key !== '/' ||
      document.querySelector('[role=dialog][data-state=open]')
    )
      return;
    if (['INPUT', 'SELECT', 'TEXTAREA'].includes((e.target as HTMLElement).tagName)) return;
    if (search) {
      e.preventDefault();
      search.focus();
    }
  }
</script>

<svelte:window onkeydown={shortcut} />
<PageHeader title={titles[view.section]}>
  {#snippet actions()}
    {#if view.section === 'scores'}
      <Actions {session} {view} />
    {:else}
      <Layout kind="actions">
        {#if view.section === 'retry'}
          <Select
            compact
            label="Player"
            icon="UserRound"
            options={choices}
            bind:value={() => view.filters.player, (player) => view.patch({ player })}
          />
          <Select
            compact
            label="Mode"
            options={modes.slice(1)}
            bind:value={() => view.filters.mode, (mode) => view.patch({ mode })}
          />
        {:else if view.section === 'map'}
          <Layout kind="group">
            <Button
              size="sm"
              variant={view.map.list ? 'ghost' : 'secondary'}
              aria-pressed={!view.map.list}
              onclick={() => view.map.changeList(false)}
            >
              <Icon name="Map" size={14} />Map
            </Button>
            <Button
              size="sm"
              variant={view.map.list ? 'secondary' : 'ghost'}
              aria-pressed={view.map.list}
              onclick={() => view.map.changeList(true)}
            >
              <Icon name="List" size={14} />List
            </Button>
          </Layout>
        {:else if view.section === 'compare'}
          <Layout kind="group">
            <Button
              size="sm"
              variant={view.compareList ? 'ghost' : 'secondary'}
              aria-pressed={!view.compareList}
              onclick={() => view.changeComparison(false)}
            >
              <Icon name="LayoutGrid" size={14} />Cards
            </Button>
            <Button
              size="sm"
              variant={view.compareList ? 'secondary' : 'ghost'}
              aria-pressed={view.compareList}
              onclick={() => view.changeComparison(true)}
            >
              <Icon name="Table2" size={14} />List
            </Button>
          </Layout>
        {/if}
        <Button variant="outline" onclick={() => navigate('scores')}>
          <Icon name="ArrowLeft" />Back to scores
        </Button>
      </Layout>
    {/if}
  {/snippet}
</PageHeader>
{#if view.error}
  <StateView kind="error" title="Couldn’t finish that action" description={view.error}>
    {#snippet action()}<Button
        variant="outline"
        onclick={() => {
          view.error = '';
        }}
      >
        Dismiss
      </Button>{/snippet}
  </StateView>
{/if}
{#if view.notice}<Note live>{view.notice}</Note>{/if}
{#if view.section === 'scores'}
  <Filters {view} bind:search bind:this={filters} />
{:else if view.section !== 'map' && (view.filters.collection || (view.section === 'progress' && view.filters.pattern))}
  <Layout kind="row">
    {#if view.section === 'progress' && view.filters.pattern}
      <Button
        variant="secondary"
        size="sm"
        aria-label="Remove gameplay tag filter"
        onclick={() => view.patch({ pattern: null })}
      >
        <LabelValue truncate size="tiny" tone="accent">
          {patternLabel(view.filters.pattern)}
        </LabelValue>
        <Icon name="X" size={14} />
      </Button>
    {/if}
    {#if view.filters.collection}
      <Button
        variant="secondary"
        size="sm"
        aria-label="Remove collection filter"
        onclick={() => view.patch({ collection: null })}
      >
        <LabelValue truncate size="tiny" tone="accent">
          {view.filters.collection.exclude ? 'Outside ' : 'In '}{view.filters.collection.label}
        </LabelValue>
        <Icon name="X" size={14} />
      </Button>
    {/if}
  </Layout>
{/if}
{#if view.section === 'map'}
  <ScoreMap {view} {play} bind:search />
{:else if view.collectionError}
  <StateView kind="error" title="Collection unavailable" description={view.collectionError}>
    {#snippet action()}
      <Layout kind="row">
        <Button variant="outline" onclick={() => view.reloadCollections()}>Try again</Button>
        <Button variant="outline" onclick={() => view.patch({ collection: null })}>
          Clear collection
        </Button>
      </Layout>
    {/snippet}
  </StateView>
{:else if view.section === 'scores'}
  <Plays {view} reset={() => filters?.reset()} />
{:else if view.section === 'retry'}
  <Retry {view} />
{:else if view.section === 'compare'}
  <Compare {view} bind:search />
{:else}
  <Layout kind="grid">
    <Select
      label="Player"
      options={choices}
      bind:value={() => view.filters.player, (player) => view.patch({ player })}
    />
    <Select
      label="Mode"
      options={modes.slice(1)}
      bind:value={() => view.filters.mode, (mode) => view.patch({ mode })}
    />
    <Select
      label="Average"
      options={[
        { value: 'pp', label: 'Performance points' },
        { value: 'accuracy', label: 'Accuracy' },
        { value: 'stars', label: 'Stars' },
      ]}
      bind:value={
        () => view.metric,
        (v) => {
          view.metric = v as typeof view.metric;
          void view.refresh();
        }
      }
    />
    <Select
      label="Group by"
      options={[
        { value: 'month', label: 'Monthly' },
        { value: 'year', label: 'Yearly' },
      ]}
      bind:value={
        () => view.bucket,
        (v) => {
          view.bucket = v === 'month' ? 'month' : 'year';
          void view.refresh();
        }
      }
    />
  </Layout>
  <Layout kind="between">
    <Note>Showing filtered plays. Missing values are excluded from averages.</Note>
    <Button
      variant="outline"
      aria-pressed={view.unique}
      onclick={() => {
        view.unique = !view.unique;
        void view.refresh();
      }}
    >
      {view.unique ? 'Best per map and mods' : 'Every play'}
    </Button>
  </Layout>
  {#if points.length}
    {#if trend.length}
      {#key view.metric + view.bucket}
        <HistoryChart
          title={trendLabel + ' over time'}
          description={view.bucket === 'month' ? 'Monthly averages · UTC' : 'Yearly averages · UTC'}
          metric={trendLabel}
          decimals={2}
          inverted={false}
          suffix={view.metric === 'accuracy' ? '%' : view.metric === 'stars' ? '★' : ' pp'}
          lines={[
            { key: 1, label: trendLabel, detail: 'Average', visible: trendVisible, points: trend },
          ]}
          onToggle={() => {
            trendVisible = !trendVisible;
          }}
          source="Filtered scores"
        />
      {/key}
    {/if}
    <Table.Root aria-label="Progress over time">
      <Table.Header>
        <Table.Row>
          {#each ['Period · UTC', 'Average', 'Known', 'Unavailable'] as name (name)}<Table.Head
              scope="col"
            >
              {name}
            </Table.Head>{/each}
        </Table.Row>
      </Table.Header>
      <Table.Body>
        {#each visiblePoints as point (point.period)}
          <Table.Row>
            <Table.Cell>{point.period}</Table.Cell><Table.Cell>
              {view.metric === 'accuracy' ? acc(point.value) : (point.value?.toFixed(2) ?? '—')}
            </Table.Cell><Table.Cell>{point.count}</Table.Cell><Table.Cell>
              {point.missing}
            </Table.Cell>
          </Table.Row>
        {/each}
      </Table.Body>
    </Table.Root>
    <Pager
      page={offset}
      size={18}
      total={points.length}
      change={async (p) => {
        page = p;
      }}
    />
    <Panel title={view.bucket === 'month' ? 'Monthly progress' : 'Yearly progress'}>
      <Note>All matching plays per UTC period, including those with missing estimates.</Note>
      <Table.Root aria-label={view.bucket === 'month' ? 'Monthly progress' : 'Yearly progress'}>
        <Table.Header>
          <Table.Row>
            {#each ['Period', 'Plays', 'Full combos', 'Mean accuracy', 'Known accuracy', 'Best PP', 'Known PP'] as label (label)}<Table.Head
                scope="col"
              >
                {label}
              </Table.Head>{/each}
          </Table.Row>
        </Table.Header>
        <Table.Body>
          {#each coverage.filter((row) => visiblePeriods.has(row.period)) as row (row.period)}
            <Table.Row>
              <Table.Cell>{row.period}</Table.Cell><Table.Cell>{row.count}</Table.Cell><Table.Cell>
                {row.fc}
              </Table.Cell><Table.Cell>{acc(row.average)}</Table.Cell><Table.Cell>
                {row.known}
              </Table.Cell><Table.Cell>{pp(row.best)}</Table.Cell><Table.Cell>
                {row.ppKnown}
              </Table.Cell>
            </Table.Row>
          {/each}
        </Table.Body>
      </Table.Root>
    </Panel>
  {:else}<StateView
      title="No progress to show"
      description="Try a different mode or clear your search filters."
    />{/if}
{/if}

<Modal
  title="Play details"
  description={view.details
    ? view.details.title + ' · ' + view.details.difficulty
    : 'Selected play'}
  bind:this={modal}
  bind:open={
    () => !!view.details,
    (open) => {
      if (!open) view.showDetails();
    }
  }
  returnFocus={() => view.detailTrigger()}
>
  {#snippet actions()}
    {#if view.detailRank >= 0}
      <Layout kind="line">
        <Button
          size="icon-sm"
          variant="ghost"
          aria-label="Previous play"
          disabled={view.detailRank === 0}
          onclick={() => step(-1)}
        >
          <Icon name="ChevronLeft" />
        </Button>
        <LabelValue size="tiny" tone="muted">
          {view.detailRank + 1} / {view.result?.total}
        </LabelValue>
        <Button
          size="icon-sm"
          variant="ghost"
          aria-label="Next play"
          disabled={view.detailRank + 1 >= (view.result?.total ?? 0)}
          onclick={() => step(1)}
        >
          <Icon name="ChevronRight" />
        </Button>
      </Layout>
    {:else if view.section === 'scores' && view.selected}
      <Button
        size="sm"
        variant="ghost"
        onclick={() => {
          if (view.selected) view.inspect(view.selected);
          modal?.resetScroll(true);
        }}
      >
        <Icon name="ArrowLeft" />Back to result
      </Button>
    {/if}
  {/snippet}
  {#if view.details}
    {#key view.details.id}
      <Attempt s={view.details} {view} {play} {showAttempt} />
    {/key}
  {/if}
</Modal>
