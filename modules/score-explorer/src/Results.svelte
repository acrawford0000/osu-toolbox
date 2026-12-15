<script lang="ts">
  import { untrack } from 'svelte';
  import {
    Button,
    Field,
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
  import { scoreMods, type Score } from '@osu-toolbox/score-queries';
  import type { LibrarySession } from './library.svelte';
  import type { Workspace } from './workspace.svelte';
  import { pp, acc, modes } from './play';
  import Actions from './Actions.svelte';
  import Filters from './Filters.svelte';
  import Plays from './Plays.svelte';
  let {
    view,
    session,
    play,
  }: {
    view: Workspace;
    session: LibrarySession;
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
  let rows = $derived(view.comparison);
  let left = $derived(choices.find((p) => p.value === view.filters.player)?.label ?? 'Player A');
  let right = $derived(choices.find((p) => p.value === view.playerB)?.label ?? 'Player B');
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
  function switchPlayer(value: string) {
    if (view.playerB === value) view.playerB = view.filters.player;
    view.patch({ player: value });
  }
</script>

<svelte:window onkeydown={shortcut} />
<PageHeader title={titles[view.section]}>
  {#snippet actions()}
    {#if view.section === 'scores'}
      <Actions {session} {view} />
    {:else}
      <Button variant="outline" onclick={() => view.sectionTo('scores')}>
        <Icon name="ArrowLeft" />Back to scores
      </Button>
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
{:else if view.filters.collection && view.section !== 'retry'}
  <Layout kind="row">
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
  </Layout>
{/if}
{#if view.collectionError}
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
  <Plays {view} {play} reset={() => filters?.reset()} />
{:else if view.section === 'retry'}
  <Note>
    Pin plays from their details to revisit them here. Mark them complete when you’re done.
  </Note>
  {#if !view.pins.length}
    <StateView title="No pinned plays yet" description="Select a play and choose Pin for retry." />
  {:else}
    <Panel title="Pinned plays">
      {#each view.pins as { scope, pin } (scope + pin.key)}
        <Layout kind="between">
          <Layout kind="tight">
            <strong>{pin.title} · {pin.difficulty}</strong><Note>
              {pin.date.slice(0, 10)} · {pin.done ? 'Completed' : 'To retry'}
            </Note>
          </Layout>
          <Layout kind="row">
            <Button variant="outline" onclick={() => view.find(pin.scoreId)}>Open play</Button>
            <Button variant="secondary" onclick={() => view.updateList(scope, pin.key, true)}>
              {pin.done ? 'Undo' : 'Mark complete'}
            </Button>
            <Button
              variant="ghost"
              aria-label={'Unpin ' + pin.title}
              onclick={() => view.updateList(scope, pin.key)}
            >
              <Icon name="Trash2" />
            </Button>
          </Layout>
        </Layout>
      {/each}
    </Panel>
  {/if}
{:else if view.section === 'compare'}
  {#if choices.length < 2}<StateView
      title="Two players needed"
      description="Import scores from another player to compare their best plays."
    />
  {:else}
    <Layout kind="grid">
      <Select
        label="First player"
        options={choices}
        bind:value={() => view.filters.player, switchPlayer}
      />
      <Select
        label="Second player"
        options={choices.filter((p) => p.value !== view.filters.player)}
        bind:value={
          () => view.playerB,
          (v) => {
            view.playerB = v;
            void view.refresh();
          }
        }
      />
      <Select
        label="Mode"
        options={modes}
        bind:value={() => view.filters.mode, (mode) => view.patch({ mode })}
      />
      <Field
        label="Search comparisons"
        type="search"
        bind:ref={search}
        bind:value={() => view.filters.search, (search) => view.patch({ search }, true)}
      />
    </Layout>
    <Layout kind="between">
      <Note>
        Best PP on the same map revision, ruleset and settings. {rows?.shared ?? 0} shared · {rows?.onlyA ??
          0} only for {left} · {rows?.onlyB ?? 0} only for {right}.
      </Note>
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
    {#if rows?.total}
      <Table.Root aria-label="Player comparisons">
        <Table.Header>
          <Table.Row>
            {#each ['Beatmap', 'Mods', left + ' PP', right + ' PP', left + ' accuracy', right + ' accuracy'] as field, i (i)}<Table.Head
                scope="col"
              >
                {field}
              </Table.Head>{/each}
          </Table.Row>
        </Table.Header>
        <Table.Body>
          {#each rows.rows as r (r.key)}
            {@const s = r.a ?? r.b}
            {#if s}
              <Table.Row>
                <Table.Cell wrap>
                  <strong>{s.title}</strong> · {s.difficulty}
                </Table.Cell><Table.Cell>{scoreMods(s)}</Table.Cell>
                <Table.Cell numeric>{pp(r.a?.pp ?? null)}</Table.Cell><Table.Cell numeric>
                  {pp(r.b?.pp ?? null)}
                </Table.Cell>
                <Table.Cell numeric>{acc(r.a?.accuracy ?? null)}</Table.Cell><Table.Cell numeric>
                  {acc(r.b?.accuracy ?? null)}
                </Table.Cell>
              </Table.Row>
            {/if}
          {/each}
        </Table.Body>
      </Table.Root>
      <Pager page={rows.page} size={10} total={rows.total} change={(p) => view.refresh(p)} />
    {:else if !view.loading}<StateView
        title="No comparisons"
        description="Try including unmatched scores or choosing another player."
      />{/if}
  {/if}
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
