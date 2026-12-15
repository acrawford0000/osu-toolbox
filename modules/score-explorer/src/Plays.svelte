<script lang="ts">
  import { tick } from 'svelte';
  import { MediaQuery } from 'svelte/reactivity';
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
  import type { Workspace } from './workspace.svelte';
  import Attempt from './Attempt.svelte';
  let {
    view,
    play,
    playingId,
    reset,
  }: { view: Workspace; play: (s: Score) => void; playingId?: string; reset: () => void } =
    $props();
  const narrow = new MediaQuery('(max-width: 959px)');
  let inspecting = $state(false);
  let scroll = 0;
  let result = $derived(view.result);
  let selected = $derived(view.selected);
  let index = $derived(result?.ids.indexOf(view.selectedId) ?? -1);

  function focusCard() {
    document.getElementById('play-' + view.selectedId)?.focus({ preventScroll: true });
  }
  async function inspect() {
    scroll = window.scrollY;
    inspecting = true;
    await tick();
    const el = document.querySelector<HTMLElement>('[data-slot="inspector"]');
    el?.focus({ preventScroll: true });
    el?.scrollIntoView({ block: 'start' });
  }
  async function panel(value: boolean) {
    if (narrow.current) {
      if (value) {
        await inspect();
        return;
      }
      inspecting = false;
      await tick();
      focusCard();
      window.scrollTo(0, scroll);
      document.getElementById('play-' + view.selectedId)?.scrollIntoView({ block: 'nearest' });
      return;
    }
    const pos = window.scrollY;
    await view.changeView(false, value);
    await tick();
    if (value && window.innerWidth < 960)
      document.querySelector<HTMLElement>('[data-slot="inspector"]')?.focus();
    else {
      window.scrollTo(0, pos);
      focusCard();
    }
  }
  async function move(n: number) {
    if (!result || !selected || view.loading) return;
    const rank = view.page * view.size + index + n;
    if (rank < 0 || rank >= result.total) return;
    if (!result.rows[index + n]) await view.refresh(Math.floor(rank / view.size));
    const id = view.result?.ids[rank % view.size];
    if (id) view.choose(id);
  }
  function select(s: Score) {
    view.choose(s.id);
    if (narrow.current) void inspect();
    else if (!view.inspector) void panel(true);
  }
  function toggle(s: Score) {
    const same = view.selectedId === s.id;
    view.choose(s.id);
    view.expanded = same ? !view.expanded : true;
  }
  function onkey(event: KeyboardEvent) {
    if (
      event.altKey ||
      event.ctrlKey ||
      event.metaKey ||
      event.defaultPrevented ||
      document.querySelector('[role=dialog][data-state=open]')
    )
      return;
    const target = event.target as HTMLElement;
    if (['INPUT', 'SELECT', 'TEXTAREA'].includes(target.tagName) || target.isContentEditable)
      return;
    if (event.key === 'Escape') {
      if (view.table && view.expanded) {
        view.expanded = false;
        focusCard();
      } else if (!view.table && (narrow.current ? inspecting : view.inspector)) void panel(false);
    } else if (
      target.id.startsWith('play-') &&
      ['ArrowRight', 'ArrowLeft', 'ArrowDown', 'ArrowUp'].includes(event.key)
    ) {
      event.preventDefault();
      void move(event.key === 'ArrowRight' || event.key === 'ArrowDown' ? 1 : -1).then(async () => {
        await tick();
        document.getElementById('play-' + view.selectedId)?.focus();
      });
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
{#snippet attempt(mode: 'row' | 'side' | 'bar')}
  {#if selected}
    <Attempt
      {mode}
      s={selected}
      {view}
      {play}
      {playingId}
      close={() => panel(false)}
      {move}
      show={() => panel(true)}
    />
  {/if}
{/snippet}
{#snippet detail()}{@render attempt('side')}{/snippet}
{#snippet bar()}{@render attempt('bar')}{/snippet}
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
          {@const open = active && view.expanded}
          <Table.Row data-state={active ? 'selected' : undefined}>
            <Table.Cell>
              <Button
                variant="media"
                size="auto"
                id={'play-' + s.id}
                aria-expanded={open}
                aria-label={'Inspect ' + s.title + ' · ' + s.difficulty}
                onclick={() => toggle(s)}
              >
                <Icon name={open ? 'ChevronDown' : 'ChevronRight'} size={14} />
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
          {#if open}
            <Table.Row data-state="detail">
              <Table.Cell colspan={10}>{@render attempt('row')}</Table.Cell>
            </Table.Row>
          {/if}
        {/each}
      </Table.Body>
    </Table.Root>
  </Layout>
  {@render page()}
{:else if narrow.current && inspecting}
  <aside aria-label="Selected play" data-slot="inspector" tabindex="-1">
    <Layout kind="stack">
      <Button variant="outline" onclick={() => panel(false)}>
        <Icon name="ArrowLeft" />Back to results
      </Button>
      <Layout kind="frame">{@render detail()}</Layout>
    </Layout>
  </aside>
{:else}
  <Collection
    label="Selected play"
    detail={!narrow.current && view.inspector ? detail : undefined}
    bar={!view.inspector && !narrow.current ? bar : undefined}
    pagination={page}
  >
    {#each result.rows as s (s.id)}
      <MediaCard
        id={'play-' + s.id}
        label={'Inspect ' + s.title + ' · ' + s.difficulty + ' · ' + s.player}
        selected={s.id === view.selectedId}
        compact={!view.inspector}
        onclick={() => select(s)}
      >
        <MediaCover
          src={view.artwork[s.id]}
          heading={s.title}
          byline={s.artist}
          detail={s.difficulty}
          rating={s.stars?.toFixed(2) ?? '—'}
          tag={scoreMods(s)}
          size={view.inspector ? 'card' : 'compact'}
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
              {sources(s)}{view.filters.player ? '' : ' · ' + s.player}
            </Text>
          </Layout>
          {@render replay(s)}
        {/snippet}
      </MediaCard>
    {/each}
  </Collection>
{/if}
