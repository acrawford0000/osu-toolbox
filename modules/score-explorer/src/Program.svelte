<script lang="ts">
  import { onDestroy, onMount, untrack, setContext } from 'svelte';
  import {
    AppShell,
    playback,
    Button,
    Icon,
    Layout,
    PageHeader,
    RailGroup,
    RailItem,
    screenHistory,
    ToolCard,
    Panel,
    Note,
    LabelValue,
  } from '@osu-toolbox/ui';
  import { LibrarySession } from './library.svelte';
  import { presets } from './play';
  import type { Desktop } from './desktop';
  import type { Section } from './workspace.svelte';
  import type { Score } from '@osu-toolbox/score-queries';
  import LibrarySettings from './LibrarySettings.svelte';
  import ScanStatus from './ScanStatus.svelte';
  import NearbyPlays from './NearbyPlays.svelte';
  import type { NearbyAward } from './model';
  import Results from './Results.svelte';
  let {
    library,
    watchReplay,
    nearby = $bindable(),
    visible = true,
    backToToolbox,
  }: {
    library?: Desktop;
    nearby?: NearbyAward;
    watchReplay?: (id: string, online?: boolean) => void;
    visible?: boolean;
    backToToolbox?: string;
  } = $props();
  setContext('score-replay-viewer', () => watchReplay);
  const session = new LibrarySession(
    untrack(() => library),
    () => visible,
  );
  let view = $derived(session.current);
  // Choosing a Discover item changes tabs. Editing the same preset in Filters
  // just updates the current search, without adding steps to Back.
  let scoresTab = $state(0);
  const restoreScreen = screenHistory({
    active: () => visible,
    read: () => ({
      nearby,
      settings: session.settings,
      page: nearby
        ? 'nearby'
        : session.settings
          ? 'settings'
          : view?.details
            ? 'details'
            : view?.section === 'map' && view.map.overlay
              ? view.map.overlay
              : view && view.section !== 'scores'
                ? view.section
                : 'scores-' + scoresTab,
      overlay: !nearby && (!!view?.details || !!view?.map.overlay) && !session.settings,
      scoresTab,
      library: session.libraryId,
      section: view?.section,
      map: view?.section === 'map' ? view.map.screen : undefined,
      filters: view?.filters,
      playerB: view?.playerB,
      offset: view?.page,
      goal: view?.retryGoal,
      unmatched: view?.unmatched,
      compareList: view?.compareList,
      retrySize: view?.retrySize,
      retryReturn: view?.retryReturn,
      progressReturn: view?.progressReturn,
      compareSize: view?.compareSize,
      selected: view?.selectedId,
      details: view?.details,
      rank: view?.detailRank,
    }),
    replace: (from, to) => from.library !== to.library && from.page !== 'settings',
    restore: (screen) => {
      nearby = screen.nearby;
      if (nearby) {
        session.settings = screen.settings;
        return;
      }
      if (screen.page === 'settings') {
        if (!session.settings) void session.showSettings();
        return;
      }
      session.settings = false;
      if (!view || screen.library !== session.libraryId || !screen.section || !screen.filters)
        return;
      scoresTab = screen.scoresTab;
      if (view.section === 'map' && screen.section !== 'map') view.map.leave();
      if (screen.map && view.section !== 'map') view.restoreMap(screen.map);
      view.map.filtersOpen = screen.page === 'map-filters';
      view.map.helpOpen = screen.page === 'map-help';
      if (view.map.attemptsOpen !== (screen.page === 'map-attempts'))
        view.map.showAttempts(screen.page === 'map-attempts');
      if (view.details !== screen.details) view.showDetails(screen.details, screen.rank);
      if (
        view.section !== screen.section ||
        view.filters !== screen.filters ||
        view.page !== screen.offset ||
        view.playerB !== screen.playerB ||
        (screen.section === 'compare' && view.unmatched !== screen.unmatched) ||
        (screen.section === 'retry' && view.retryGoal !== screen.goal)
      ) {
        view.section = screen.section;
        view.restorePlayers(screen.filters, screen.playerB ?? '');
        view.restoreRetryReturn(screen.retryReturn);
        view.progressReturn = screen.progressReturn;
        let offset = screen.offset ?? 0;
        if (screen.section === 'compare') {
          view.unmatched = screen.unmatched ?? false;
          view.compareList = screen.compareList ?? false;
          offset = Math.floor(
            (offset * (screen.compareSize ?? view.compareSize)) / view.compareSize,
          );
        } else if (screen.section === 'retry') {
          view.retryGoal = screen.goal ?? 'pp';
          offset = Math.floor((offset * (screen.retrySize ?? view.retrySize)) / view.retrySize);
        }
        void view.refresh(offset, screen.selected);
      }
    },
  });
  let started = false;
  let starting = $state(true);
  async function play(s: Score) {
    const current = view;
    if (!current || !visible) return false;
    const desktop = current.desktop;
    const demo = current.sample;
    if (!demo && !desktop) throw new Error('Import the game folder to listen to this beatmap.');
    const song = {
      id: demo ? 'sample:' + s.mapHash : s.mapHash || s.id,
      title: s.title,
      artist: demo ? 'Sample audio · ' + s.artist : s.artist,
    };
    if (demo) {
      return playback.play(song, async () =>
        (await import('./sampleAudio')).sampleAudio(s.mapHash),
      );
    }
    // Older imports may have score-linked audio but no indexed map yet.
    const legacy = () => desktop!.track(s.id);
    return /^[\da-f]{32}$/i.test(song.id) && playback.library
      ? playback.playSong(song, legacy)
      : playback.play(song, legacy);
  }
  $effect(() => {
    if (visible && !started) {
      started = true;
      void session.start().finally(() => (starting = false));
    }
  });
  function scoresUpdated() {
    void session.scoresUpdated();
  }
  onMount(() => {
    if (!library) return;
    window.addEventListener('toolbox-scores-updated', scoresUpdated);
    return () => window.removeEventListener('toolbox-scores-updated', scoresUpdated);
  });
  onDestroy(() => {
    session.dispose();
  });
  function showSettings() {
    nearby = undefined;
    void session.showSettings();
  }
  function navigate(to: Section, preset?: string) {
    nearby = undefined;
    session.settings = false;
    if (!view) {
      void session.focus();
      return;
    }
    if (view.section === 'scores' && preset !== undefined && preset !== view.filters.preset)
      scoresTab++;
    const saved = view.progressReturn;
    const refresh = view.sectionTo(to, preset);
    if (to === 'scores' && saved && view.filters.preset === saved.filters.preset) {
      const current = view;
      void refresh.then(() => {
        if (current === view && current.section === 'scores' && !current.loading)
          void session.focus(saved.top);
      });
    } else void session.focus();
  }
</script>

<svelte:window onpopstate={restoreScreen} onfocus={() => void session.onFocus()} />

{#snippet rail()}
  <RailGroup label="Library">
    <RailItem
      icon="Disc3"
      current={!nearby &&
        !session.settings &&
        (!view || (view.section === 'scores' && view.filters.preset === 'all'))}
      count={view?.summary.count.toLocaleString()}
      onclick={() => navigate('scores', 'all')}
    >
      Explore scores
    </RailItem>
    {#if view}
      <RailItem
        icon="ChartNoAxesCombined"
        current={!nearby && !session.settings && view.section === 'progress'}
        onclick={() => navigate('progress')}
      >
        Progression
      </RailItem>
      <RailItem
        icon="ListRestart"
        count={view.pins.length ? String(view.pins.length) : undefined}
        current={!nearby && !session.settings && view.section === 'retry'}
        onclick={() => navigate('retry')}
      >
        Retry list
      </RailItem>
      <RailItem
        icon="Map"
        current={!nearby && !session.settings && view.section === 'map'}
        onclick={() => navigate('map')}
      >
        Score map
      </RailItem>
      <RailItem
        icon="Users"
        current={!nearby && !session.settings && view.section === 'compare'}
        onclick={() => navigate('compare')}
      >
        Compare players
      </RailItem>
    {/if}
  </RailGroup>
  {#if view}
    <RailGroup label="Discover">
      {#each presets as p (p.value)}
        <RailItem
          icon={p.icon}
          current={!nearby &&
            !session.settings &&
            view.section === 'scores' &&
            view.filters.preset === p.value}
          onclick={() => navigate('scores', p.value)}
        >
          {p.label}
        </RailItem>
      {/each}
    </RailGroup>
  {/if}
{/snippet}
{#snippet footer()}
  {#if view}
    <Layout kind="center">
      <LabelValue size="tiny" tone="muted">
        {view.sample ? 'Fictional sample' : 'Local library ready'}
      </LabelValue>
    </Layout>
  {/if}
{/snippet}

{#snippet body()}
  <ScanStatus {session} />
  {#if session.choices.length}
    <Panel title="Use your saved scores across apps" icon="Disc3">
      <Note>
        Choose a history to copy into your shared library. The original stays on this device. Scores
        and calculations carry over without a rescan. Pins, notes, saved searches and player name
        links stay in each app.
      </Note>
      {#each session.choices as choice (choice.token)}
        <Layout kind="between">
          <strong>
            {choice.source === 0 ? 'osu! Toolbox' : 'Standalone Score Explorer'} · {choice.plays.toLocaleString()}
            plays
          </strong>
          <Button disabled={!!session.busy} onclick={() => session.adopt(choice.token)}>
            Copy {choice.source === 0 ? 'Toolbox' : 'Score Explorer'} history
          </Button>
        </Layout>
      {/each}
    </Panel>
  {/if}
  {#if session.settings}
    <LibrarySettings {session} />
  {:else if session.choices.length}
    <Button variant="outline" disabled={!!session.busy} onclick={() => session.start()}>
      Refresh histories
    </Button>
  {:else if view && view.summary.count}
    {#key view}<Results {view} {session} {play} {navigate} />{/key}
  {:else}
    <PageHeader
      title="Explore scores"
      description="Browse your local plays from osu!stable and osu!lazer."
    />
    <ToolCard
      title={view ? 'No saved scores' : library ? 'Open your scores' : 'Explore a sample library'}
      icon="ChartNoAxesCombined"
      description={view
        ? 'Add a game folder and scan it to see your plays here.'
        : library
          ? 'Reopen your saved scores without scanning again. If this is your first visit, import scores from your game folders.'
          : 'Try fictional scores. Local imports are available in the desktop app.'}
    >
      {#snippet actions()}
        {#if library}
          {#if !view}
            <Button disabled={!!session.busy} onclick={() => session.open('managed')}>
              <Icon name="Disc3" />Open imported scores
            </Button>
          {/if}
          <Button
            variant={view ? 'default' : 'outline'}
            onclick={() => session.showSettings()}
            disabled={!!session.busy}
          >
            <Icon name="ListPlus" />Import scores
          </Button>
        {/if}
        <Button
          variant={library ? 'outline' : 'default'}
          disabled={!!session.busy}
          onclick={() => session.open('sample')}
        >
          Try sample<Icon name="ArrowRight" />
        </Button>
      {/snippet}
    </ToolCard>
  {/if}
{/snippet}
{#if visible}
  <AppShell
    name="Score Explorer"
    showPlayer
    {rail}
    {footer}
    {backToToolbox}
    settings={{
      current: !nearby && session.settings,
      label: 'Library & settings',
      onclick: showSettings,
    }}
  >
    {#if nearby}
      <NearbyPlays
        award={nearby}
        change={(next) => (nearby = next)}
        {session}
        {starting}
        librarySettings={showSettings}
        explore={() => navigate('scores', 'all')}
      />
    {:else}
      {@render body()}
    {/if}
  </AppShell>
{/if}
