<script lang="ts">
  import { songTitle } from '@osu-toolbox/ui';
  import { tick, onMount, getContext } from 'svelte';
  import {
    Button,
    Collection,
    Icon,
    LabelValue as Text,
    Layout,
    MediaCard,
    MediaCover,
    Pager,
    StateView,
    Table,
  } from '@osu-toolbox/ui';
  import {
    comparisonModes,
    hitBreakdown,
    scoreMods,
    gainLabel,
    type Score,
  } from '@osu-toolbox/score-queries';
  import { acc, pp, sources, day, combo } from './play';
  import { pageSizes, type NearbyPage, type Workspace } from './workspace.svelte';
  let {
    view,
    reset,
    candidates,
    go,
  }: {
    view: Workspace;
    reset?: () => void;
    candidates?: NearbyPage;
    go?: (page: number, focus?: number) => Promise<void>;
  } = $props();
  const watch = getContext<() => ((id: string) => void) | undefined>('score-replay-viewer');
  const result = $derived(candidates ?? view.result);
  const paging = $derived(candidates ?? view);
  const trigger = () => document.getElementById('play-' + view.cardId);
  onMount(() => {
    const current = view;
    if (!candidates) {
      const id = current.replayReturnId;
      if (!id) return;
      current.replayReturnId = '';
      // Let the launcher restore the route first. The Inspect control stays
      // present even when the local replay status is being rechecked.
      const frame = requestAnimationFrame(() => {
        if (current === view && !current.details && current.cardId === id)
          trigger()?.focus({ preventScroll: true });
      });
      return () => cancelAnimationFrame(frame);
    }
    current.showNearby(candidates);
    return () => current.showNearby();
  });

  function relative(ms: number) {
    if (!ms) return 'Same timestamp';
    const seconds = Math.abs(ms) / 1000;
    const minutes = Math.floor(seconds / 60);
    const remainder = Number((seconds % 60).toFixed(3));
    return [
      minutes >= 60 ? Math.floor(minutes / 60) + 'h' : '',
      minutes % 60 ? (minutes % 60) + 'm' : '',
      remainder ? remainder + 's' : '',
      ms < 0 ? 'before' : 'after',
    ]
      .filter(Boolean)
      .join(' ');
  }

  async function move(id: string, delta: number) {
    if (!result || view.loading) return;
    const rank = paging.page * paging.size + result.rows.findIndex((s) => s.id === id) + delta;
    if (rank < 0 || rank >= result.total) return;
    const page = Math.floor(rank / paging.size);
    if (page !== paging.page) {
      if (go) return go(page, rank % paging.size);
      await view.refresh(page);
    }
    const next = (candidates ?? view.result)?.rows[rank % paging.size];
    if (!next || paging.page !== page || view.details) return;
    view.cardId = next.id;
    await tick();
    trigger()?.focus();
  }

  function onkey(event: KeyboardEvent) {
    if (event.altKey || event.ctrlKey || event.metaKey || event.defaultPrevented) return;
    const target = event.target as HTMLElement;
    if (
      target.id.startsWith('play-') &&
      !view.details &&
      ['ArrowRight', 'ArrowLeft', 'ArrowDown', 'ArrowUp'].includes(event.key)
    ) {
      event.preventDefault();
      void move(
        target.id.slice(5),
        event.key === 'ArrowRight' || event.key === 'ArrowDown' ? 1 : -1,
      );
    }
  }
</script>

<svelte:window onkeydown={onkey} />
{#snippet replay(s: Score)}
  {#if view.local.includes(s.id) && watch?.()}
    <Layout kind="line">
      <Button
        variant="secondary"
        size={candidates ? 'sm' : 'icon-sm'}
        title="View replay"
        aria-label={'View replay for ' + songTitle(s)}
        disabled={view.busy}
        onclick={() => {
          view.cardId = s.id;
          if (!candidates) view.replayReturnId = s.id;
          watch()?.(s.id);
        }}
      >
        <Icon name="CirclePlay" size={14} />{#if candidates}View Replay{/if}
      </Button>
      {#if !candidates}{@render saveReplay(s, true)}{/if}
    </Layout>
  {:else if view.local.includes(s.id)}
    {@render saveReplay(s, false)}
  {:else}
    <Text size="tiny" tone="muted">
      {view.checking
        ? 'Checking…'
        : view.replayWarning
          ? 'Unverified'
          : candidates
            ? 'No local replay'
            : 'No replay'}
    </Text>
  {/if}
{/snippet}
{#snippet saveReplay(s: Score, compact: boolean)}
  <Button
    variant={compact ? 'outline' : 'secondary'}
    size={compact ? 'icon-sm' : 'sm'}
    title="Export replay"
    aria-label={'Export replay for ' + songTitle(s)}
    disabled={view.busy}
    onclick={() => view.replay(s.id)}
  >
    <Icon name="Download" size={14} />{#if !compact}Replay{/if}
  </Button>
{/snippet}
{#snippet page()}
  {#if result}<Pager
      page={paging.page}
      size={paging.size}
      pageSize={candidates
        ? undefined
        : {
            choices: pageSizes,
            label: 'Scores per page',
            change: (size) => view.changeSize(size),
          }}
      total={result.total}
      change={go ?? ((n) => view.refresh(n))}
      noun="plays"
    />{/if}
{/snippet}
{#snippet sort(label: string, by: string)}
  <Table.Head
    scope="col"
    aria-sort={view.filters.sort === by
      ? view.filters.ascending
        ? 'ascending'
        : 'descending'
      : undefined}
  >
    <Button
      size="sm"
      variant="ghost"
      onclick={() =>
        view.patch({
          sort: by,
          ascending: view.filters.sort === by ? !view.filters.ascending : false,
        })}
    >
      {label}{#if view.filters.sort === by}<Icon
          size={14}
          name={view.filters.ascending ? 'ArrowUp' : 'ArrowDown'}
        />{/if}
    </Button>
  </Table.Head>
{/snippet}
{#if !result?.rows.length}
  <StateView
    title={view.loading ? 'Searching…' : 'No matching plays'}
    description="Try another search or clear the current filters."
  >
    {#snippet action()}{#if reset}<Button onclick={reset}>Reset filters</Button>{/if}{/snippet}
  </StateView>
  {@render page()}
{:else if !candidates && view.table}
  <Layout kind="frame">
    <Table.Root density="compact" aria-label="Matching scores">
      <Table.Header>
        <Table.Row>
          <Table.Head scope="col">Beatmap</Table.Head>{@render sort('Stars', 'stars')}<Table.Head
            scope="col"
          >
            Mods
          </Table.Head>
          {@render sort('PP', 'pp')}{@render sort('Accuracy', 'accuracy')}<Table.Head scope="col">
            {view.filters.mode === '0' ? '300 / 100 / 50 / Miss' : 'Hits / Miss'}
          </Table.Head><Table.Head scope="col">Combo</Table.Head>
          {@render sort('PP if FC', 'fcPp')}{@render sort('Played · UTC', 'date')}<Table.Head
            scope="col"
          >
            Replay
          </Table.Head>
        </Table.Row>
      </Table.Header>
      <Table.Body>
        {#each result.rows as s (s.id)}
          {@const active = s.id === view.selectedId}
          <Table.Row
            data-state={active ? 'selected' : undefined}
            onclick={(e) => {
              if (!(e.target as Element).closest('button')) view.inspect(s);
            }}
          >
            <Table.Cell>
              <Button
                variant="media"
                size="auto"
                id={'play-' + s.id}
                aria-haspopup="dialog"
                aria-label={'Inspect ' + songTitle(s) + ' · ' + s.difficulty}
                onclick={() => view.inspect(s)}
              >
                <Icon name="ChevronRight" size={14} />
                <MediaCover
                  src={view.artwork[s.id]}
                  size="thumb"
                  heading={songTitle(s)}
                  byline={s.artist}
                />
                <Layout kind="tight">
                  <Text truncate title={s.title} tone={active ? 'accent' : 'normal'}>
                    <strong>{songTitle(s)}</strong>
                  </Text>
                  <Text truncate title={s.artist + ' · ' + s.difficulty} tone="muted" size="tiny">
                    {s.artist} · {s.difficulty}
                  </Text>
                </Layout>
              </Button>
            </Table.Cell>
            <Table.Cell numeric>{s.stars?.toFixed(2) ?? '—'}</Table.Cell>
            <Table.Cell><Text size="small" truncate>{scoreMods(s)}</Text></Table.Cell>
            <Table.Cell numeric><strong>{pp(s.pp)}</strong></Table.Cell>
            <Table.Cell numeric>{acc(s.accuracy)}</Table.Cell>
            <Table.Cell>
              <Text title={hitBreakdown(s).label} size="small">{hitBreakdown(s).text}</Text>
            </Table.Cell>
            <Table.Cell numeric>{combo(s)}</Table.Cell>
            <Table.Cell numeric>
              <Layout kind="tight">
                <Text tone="accent" size="small">
                  {pp(s.fcPp)}
                </Text>{#if s.pp !== null && s.fcPp !== null}<Text tone="positive" size="tiny">
                    {gainLabel(s)}
                  </Text>{/if}
              </Layout>
            </Table.Cell>
            <Table.Cell>
              <Layout kind="tight">
                <Text size="small">{day(s)}</Text><Text size="tiny" tone="muted">
                  {sources(s)} · {comparisonModes[s.mode]}
                </Text>
              </Layout>
            </Table.Cell>
            <Table.Cell>{@render replay(s)}</Table.Cell>
          </Table.Row>
        {/each}
      </Table.Body>
    </Table.Root>
  </Layout>
  {@render page()}
{:else}
  <Collection pagination={page}>
    {#each result.rows as s (s.id)}
      {@const delta = candidates ? Date.parse(s.date) - (candidates.from + candidates.to) / 2 : 0}
      {@const badge =
        candidates && Math.abs(delta) === candidates.closest
          ? candidates.tied
            ? 'Tied closest'
            : 'Closest in time'
          : ''}
      <MediaCard
        id={'play-' + s.id}
        label={'Inspect ' +
          songTitle(s) +
          ' · ' +
          s.difficulty +
          ' · ' +
          (s.playerGroup?.label ?? s.player) +
          (candidates ? ' · ' + relative(delta) + (badge ? ' · ' + badge : '') : '')}
        selected={s.id === view.cardId}
        compact
        onclick={() => view.inspect(s)}
      >
        <MediaCover
          src={view.artwork[s.id]}
          heading={songTitle(s)}
          byline={s.artist}
          detail={s.difficulty}
          rating={s.stars?.toFixed(2) ?? '—'}
          tag={scoreMods(s)}
          size="compact"
        />
        <Layout kind="summary">
          {#if candidates}
            <Layout kind="split">
              <Text size="small" tone={badge ? 'positive' : 'muted'}>{relative(delta)}</Text>
              {#if badge}<Text tone="positive" size="small">
                  {badge}
                </Text>{/if}
            </Layout>
          {/if}
          <Layout kind="split">
            <Text size="headline">{pp(s.pp)} <Text size="small" tone="muted">pp</Text></Text><Text
              size="large"
            >
              {acc(s.accuracy)}
            </Text>
          </Layout>
          <Layout kind="tight">
            <Layout kind="split">
              <Text size="tiny" title={hitBreakdown(s).label}>
                {hitBreakdown(s).text.split(' · ')[0]} / <Text
                  size="tiny"
                  tone={s.misses ? 'accent' : 'positive'}
                >
                  {s.ss ? 'SS' : s.fc ? 'FC' : s.misses + '× miss'}
                </Text>
              </Text>
              <Text size="tiny" tone="accent">{pp(s.fcPp)} pp if FC</Text>
            </Layout>
            <Layout kind="split">
              <Text size="tiny" tone="muted">{combo(s)} combo</Text>
              {#if s.fcPp !== null && s.pp !== null}<Text size="tiny" tone="positive">
                  {gainLabel(s)} pp
                </Text>{/if}
            </Layout>
          </Layout>
          {#if candidates}
            <Text size="tiny" tone="muted">
              {new Date(s.date)
                .toISOString()
                .replace('T', ' ')
                .replace(/(?:\.000)?Z$/, ' UTC')} · {comparisonModes[s.mode]}
            </Text>
          {/if}
        </Layout>
        {#snippet footer()}
          <Layout kind="tight">
            <span>{candidates ? s.player : day(s)}</span>
            <Text size="tiny" truncate tone="muted" title={s.player}>
              {sources(s)}{candidates
                ? ''
                : view.filters.player
                  ? ''
                  : ' · ' + (s.playerGroup?.label ?? s.player)}
            </Text>
          </Layout>
          {@render replay(s)}
        {/snippet}
      </MediaCard>
    {/each}
  </Collection>
{/if}
