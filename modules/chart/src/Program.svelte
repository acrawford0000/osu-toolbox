<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import {
    AppShell,
    Button,
    HistoryChart,
    Icon,
    Layout,
    Note,
    PageHeader,
    RailGroup,
    RailItem,
    screenHistory,
    StateView,
    Select,
    LabelValue,
  } from '@osu-toolbox/ui';
  import GlobalSettings from '@osu-toolbox/api-bridge/global';
  import { Session, modes, groups, type Page } from './session.svelte';
  import type { Desktop } from './desktop';
  import Players from './Players.svelte';
  let {
    chart,
    visible = true,
    backToToolbox,
  }: { chart?: Desktop; visible?: boolean; backToToolbox?: string } = $props();
  const session = new Session(untrack(() => chart));
  let definition = $derived(session.definition);
  let username = $state<HTMLInputElement | null>(null);
  let settingsFrom = $state<Exclude<Page, 'settings'>>('players');
  $effect(() => {
    if (visible) untrack(() => session.start());
  });
  onDestroy(() => session.dispose());
  function show(page: Page) {
    if (session.tab === 'settings') void session.status();
    session.tab = page;
    session.error = '';
  }
  function playerField() {
    return session.tab === 'players' && username && !username.disabled ? username : null;
  }
  const restoreScreen = screenHistory({
    active: () => visible,
    read: () => ({ page: session.tab, settingsFrom }),
    restore: (screen) => {
      settingsFrom = screen.settingsFrom;
      show(screen.page);
    },
    focus: playerField,
  });
  async function visit(page: Page) {
    if (page === 'settings' && session.tab !== 'settings') settingsFrom = session.tab;
    show(page);
    await tick();
    if (!visible) return;
    window.scrollTo(0, 0);
    const target = playerField() ?? document.getElementById('main');
    target?.focus({ preventScroll: true });
  }
  let summary = $derived(
    (session.sample ? 'Sample · ' : '') +
      session.players.length +
      ' player' +
      (session.players.length === 1 ? '' : 's') +
      ' · ' +
      session.total.toLocaleString() +
      ' saved snapshot' +
      (session.total === 1 ? '' : 's'),
  );
</script>

<svelte:window
  onpopstate={restoreScreen}
  onfocus={() => {
    if (visible) void session.status();
  }}
/>
{#snippet rail()}
  <RailGroup label="Workspace">
    <RailItem
      icon="Users"
      current={session.tab === 'players'}
      count={String(session.players.length)}
      onclick={() => visit('players')}
    >
      Players
    </RailItem>
    <RailItem icon="ChartLine" current={session.tab === 'chart'} onclick={() => visit('chart')}>
      Chart
    </RailItem>
  </RailGroup>
{/snippet}
{#snippet footer()}
  <Select label="Default game mode" options={modes} bind:value={session.defaultMode} />
  {#if session.apiStatus && session.tab !== 'settings'}
    <Layout kind="line">
      <Icon
        name={session.apiStatus === 'Connected to osu!' ? 'CircleCheck' : 'KeyRound'}
      /><LabelValue size="small" tone="muted">{session.apiStatus}</LabelValue>
    </Layout>
  {/if}
{/snippet}
{#snippet selector()}
  <Select label="Metric" compact {groups} bind:value={() => session.metric, session.chooseMetric} />
{/snippet}

{#if visible}
  <AppShell
    name="Player Progress"
    {rail}
    {footer}
    {backToToolbox}
    settings={{ current: session.tab === 'settings', onclick: () => visit('settings') }}
  >
    {#if session.error}
      <Note live>{session.error}</Note>
    {/if}
    {#if session.tab === 'settings'}
      <PageHeader
        title="Settings"
        description="Game folders, app updates and the osu! connection are shared across Toolbox apps."
      >
        {#snippet actions()}<Button variant="outline" onclick={() => visit(settingsFrom)}>
            <Icon name="ArrowLeft" />Back to {settingsFrom}
          </Button>{/snippet}
      </PageHeader>
      <GlobalSettings />
    {:else if session.tab === 'players'}
      <Players {session} {visit} bind:username />
    {:else}
      <PageHeader title="Compare players" description={summary}>
        {#snippet actions()}
          <Layout kind="row">
            {#if session.sample}<Button variant="ghost" onclick={() => session.exitSample()}>
                Exit sample
              </Button>{/if}
            <Button onclick={() => visit('players')}><Icon name="Users" />Manage players</Button>
          </Layout>
        {/snippet}
      </PageHeader>
      {#if !session.players.length}
        <Layout kind="frame">
          <StateView
            title="Compare your first players"
            description="Add a player to explore saved osu!track observations, or try a fictional comparison offline."
          >
            {#snippet action()}<Button
                variant="outline"
                disabled={Boolean(session.pending)}
                onclick={() => session.showSample()}
              >
                Try sample<Icon name="ArrowRight" />
              </Button>{/snippet}
          </StateView>
        </Layout>
      {:else}
        {#if session.players.some((p) => p.status === 'failed' || p.status === 'cancelled')}
          <Note live>Some players couldn’t load. Manage players to see details and retry.</Note>
        {:else if session.pending}
          <Note live>Updating player history…</Note>
        {/if}
        <HistoryChart
          lines={session.lines}
          onToggle={session.toggle}
          metric={definition.label}
          decimals={definition.decimals}
          suffix={definition.suffix}
          inverted={definition.inverted}
          title={definition.label + ' over time'}
          description={definition.description}
          toolbar={selector}
          source={session.sample ? 'Fictional sample' : 'History from osu!track'}
          bind:range={session.range}
        />
      {/if}
    {/if}
  </AppShell>
{/if}
