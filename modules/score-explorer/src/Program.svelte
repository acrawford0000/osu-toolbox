<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import {
    AppShell,
    playback,
    Button,
    Dialog,
    Icon,
    Layout,
    Note,
    PageHeader,
    RailGroup,
    RailItem,
    screenHistory,
    StateView,
    ToolCard,
    LabelValue,
  } from '@osu-toolbox/ui';
  import { LibrarySession } from './library.svelte';
  import { presets } from './play';
  import type { Desktop } from './desktop';
  import type { Section } from './workspace.svelte';
  import type { Score } from '@osu-toolbox/score-queries';
  import LibrarySettings from './LibrarySettings.svelte';
  import ScanStatus from './ScanStatus.svelte';
  import Results from './Results.svelte';
  let {
    library,
    visible = true,
    backToToolbox,
  }: {
    library?: Desktop;
    visible?: boolean;
    backToToolbox?: string;
  } = $props();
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
      page: session.settings
        ? 'settings'
        : view?.details
          ? 'details'
          : view && view.section !== 'scores'
            ? view.section
            : 'scores-' + scoresTab,
      overlay: !!view?.details && !session.settings,
      scoresTab,
      library: session.libraryId,
      section: view?.section,
      filters: view?.filters,
      playerB: view?.playerB,
      offset: view?.page,
      goal: view?.retryGoal,
      unmatched: view?.unmatched,
      compareList: view?.compareList,
      retrySize: view?.retrySize,
      compareSize: view?.compareSize,
      selected: view?.selectedId,
      details: view?.details,
      rank: view?.detailRank,
    }),
    replace: (from, to) => from.library !== to.library && from.page !== 'settings',
    restore: (screen) => {
      if (screen.page === 'settings') {
        if (!session.settings) void session.showSettings();
        return;
      }
      session.settings = false;
      if (!view || screen.library !== session.libraryId || !screen.section || !screen.filters)
        return;
      scoresTab = screen.scoresTab;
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
      void session.start();
    }
  });
  onDestroy(() => {
    session.dispose();
  });
  function navigate(to: Section, preset?: string) {
    session.settings = false;
    if (!view) {
      void session.focus();
      return;
    }
    if (preset !== undefined) {
      if (view.section === 'scores' && preset !== view.filters.preset) scoresTab++;
      view.filters = { ...view.filters, preset, maxMisses: null, maxNon300: null };
    }
    view.sectionTo(to);
    void session.focus();
  }
</script>

<svelte:window onpopstate={restoreScreen} />

{#snippet rail()}
  <RailGroup label="Library">
    <RailItem
      icon="Disc3"
      current={!session.settings &&
        (!view || (view.section === 'scores' && view.filters.preset === 'all'))}
      count={view?.summary.count.toLocaleString()}
      onclick={() => navigate('scores', 'all')}
    >
      Explore scores
    </RailItem>
    {#if view}
      <RailItem
        icon="ChartNoAxesCombined"
        current={!session.settings && view.section === 'progress'}
        onclick={() => navigate('progress')}
      >
        Progression
      </RailItem>
      <RailItem
        icon="ListRestart"
        count={view.pins.length ? String(view.pins.length) : undefined}
        current={!session.settings && view.section === 'retry'}
        onclick={() => navigate('retry')}
      >
        Retry list
      </RailItem>
      <RailItem
        icon="Users"
        current={!session.settings && view.section === 'compare'}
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
          current={!session.settings &&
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
        {view.sample
          ? 'Fictional sample'
          : view.kind === 'closed'
            ? 'Read-only library'
            : 'Local library ready'}
      </LabelValue>
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label="Close library"
        title="Close library"
        disabled={!!session.busy}
        onclick={() => {
          session.close();
        }}
      >
        <Icon name="X" size={14} />
      </Button>
    </Layout>
  {/if}
{/snippet}
{#snippet body()}
  <ScanStatus {session} />
  {#if session.settings}
    <LibrarySettings {session} />
  {:else if view && view.summary.count}
    {#key view}<Results {view} {session} {play} />{/key}
  {:else}
    <PageHeader
      title="Explore scores"
      description="Browse your local plays from osu!stable and osu!lazer."
    />
    {#if view}<StateView
        title="No saved scores"
        description="Import an installation or choose another library."
      />{/if}
    <ToolCard
      title={library ? 'Open your scores' : 'Explore a sample library'}
      icon="ChartNoAxesCombined"
      description={library
        ? 'Import from your game folders, or open a closed Score Explorer library read-only.'
        : 'Try fictional scores. Local imports are available in the desktop app.'}
    >
      {#snippet actions()}
        {#if library}
          <Button onclick={() => session.showSettings()} disabled={!!session.busy}>
            <Icon name="ListPlus" />Import scores
          </Button>
          <Button
            variant="outline"
            disabled={!!session.busy}
            onclick={() => session.open('closed')}
          >
            <Icon name="FolderOpen" />Open library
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
    {#if library}
      <Layout kind="row">
        <Button variant="outline" disabled={!!session.busy} onclick={() => session.open('managed')}>
          Open imported scores
        </Button>
        <Dialog
          trigger="Find my library"
          title="Where to look"
          icon="Info"
          description="First close the original Score Explorer so it can finish saving."
        >
          <p>
            On Windows, paste %LOCALAPPDATA%&#92;dev.score-explorer.desktop into the file picker and
            choose library.sqlite.
          </p>
          <Note>
            Open the original file in place. This reader supports up to 100,000 records in a closed
            database of up to 512 MiB.
          </Note>
        </Dialog>
      </Layout>
    {/if}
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
      current: session.settings,
      label: 'Library & settings',
      onclick: () => session.showSettings(),
    }}
  >
    {@render body()}
  </AppShell>
{/if}
