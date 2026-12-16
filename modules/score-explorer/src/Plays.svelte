<script lang="ts">
  import { tick } from 'svelte';
  import {
    Button,
    Collection,
    Icon,
    LabelValue as Text,
    Layout,
    MediaCard,
    MediaCover,
    Modal,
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
  import type { Workspace } from './workspace.svelte';
  import Attempt from './Attempt.svelte';
  let {
    view,
    play,
    reset,
  }: { view: Workspace; play: (s: Score) => Promise<boolean>; reset: () => void } = $props();

  let result = $derived(view.result);
  let modal = $state<Modal>();
  const trigger = () => document.getElementById('play-' + view.selectedId);

  async function move(id: string, delta: number) {
    if (!result || view.loading) return;
    const rank = view.page * view.size + result.ids.indexOf(id) + delta;
    if (rank < 0 || rank >= result.total) return;
    const page = Math.floor(rank / view.size);
    if (page !== view.page) await view.refresh(page);
    const next = view.result?.ids[rank % view.size];
    if (!next || view.page !== page || view.details) return;
    view.selectedId = next;
    await tick();
    trigger()?.focus();
  }

  async function step(delta: number) {
    await view.step(delta);
    await tick();
    modal?.resetScroll(document.activeElement === document.body);
  }

  function showAttempt(score: Score) {
    view.showDetails(score);
    modal?.resetScroll(true);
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
  {#if view.local.includes(s.id)}
    <Button
      variant="secondary"
      size="sm"
      aria-label={'Export replay for ' + s.title}
      disabled={view.busy}
      onclick={() => view.replay(s.id)}
    >
      <Icon name="Download" size={14} />Replay
    </Button>
  {:else}
    <Text size="tiny" tone="muted">
      {view.checking
        ? 'Checking…'
        : view.replayWarning
          ? 'Unverified'
          : view.kind === 'closed'
            ? 'Read-only'
            : 'No replay'}
    </Text>
  {/if}
{/snippet}
{#snippet page()}
  {#if result}<Pager
      page={view.page}
      size={view.size}
      total={result.total}
      change={(n) => view.refresh(n)}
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
    {#snippet action()}<Button onclick={reset}>Reset filters</Button>{/snippet}
  </StateView>
{:else if view.table}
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
                aria-label={'Inspect ' + s.title + ' · ' + s.difficulty}
                onclick={() => view.inspect(s)}
              >
                <Icon name="ChevronRight" size={14} />
                <MediaCover
                  src={view.artwork[s.id]}
                  size="thumb"
                  heading={s.title}
                  byline={s.artist}
                />
                <Layout kind="tight">
                  <Text truncate title={s.title} tone={active ? 'accent' : 'normal'}>
                    <strong>{s.title}</strong>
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
      <MediaCard
        id={'play-' + s.id}
        label={'Inspect ' +
          s.title +
          ' · ' +
          s.difficulty +
          ' · ' +
          (s.playerGroup?.label ?? s.player)}
        selected={s.id === view.selectedId}
        compact
        onclick={() => view.inspect(s)}
      >
        <MediaCover
          src={view.artwork[s.id]}
          heading={s.title}
          byline={s.artist}
          detail={s.difficulty}
          rating={s.stars?.toFixed(2) ?? '—'}
          tag={scoreMods(s)}
          size="compact"
        />
        <Layout kind="summary">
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
        </Layout>
        {#snippet footer()}
          <Layout kind="tight">
            <span>{day(s)}</span>
            <Text size="tiny" truncate tone="muted" title={s.player}>
              {sources(s)}{view.filters.player ? '' : ' · ' + (s.playerGroup?.label ?? s.player)}
            </Text>
          </Layout>
          {@render replay(s)}
        {/snippet}
      </MediaCard>
    {/each}
  </Collection>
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
  returnFocus={trigger}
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
        <Text size="tiny" tone="muted">{view.detailRank + 1} / {result?.total}</Text>
        <Button
          size="icon-sm"
          variant="ghost"
          aria-label="Next play"
          disabled={view.detailRank + 1 >= (result?.total ?? 0)}
          onclick={() => step(1)}
        >
          <Icon name="ChevronRight" />
        </Button>
      </Layout>
    {:else if view.selected}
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
