<script lang="ts">
  import { onDestroy, untrack, type Snippet } from 'svelte';
  import {
    Button,
    Dialog,
    Icon,
    Layout,
    Note,
    PageHeader,
    RailGroup,
    RailItem,
    StateView,
    ToolCard,
    LabelValue,
  } from '@osu-toolbox/ui';
  import { LibrarySession } from './library.svelte';
  import { presets, reason } from './play';
  import type { Desktop } from './desktop';
  import type { Section } from './workspace.svelte';
  import type { Score } from '@osu-toolbox/score-queries';
  import LibrarySettings from './LibrarySettings.svelte';
  import ScanStatus from './ScanStatus.svelte';
  import Results from './Results.svelte';
  let {
    library,
    visible = true,
    shell,
  }: {
    library?: Desktop;
    visible?: boolean;
    shell: Snippet<[Snippet, Snippet, Snippet]>;
  } = $props();
  const session = new LibrarySession(
    untrack(() => library),
    () => visible,
  );
  let view = $derived(session.current);
  let started = false;
  let track = $state.raw<Score>();
  let playing = $state(false);
  let audio: HTMLAudioElement | undefined;
  let playId = 0;
  function stop() {
    playId++;
    playing = false;
    track = undefined;
    if (audio) {
      audio.pause();
      URL.revokeObjectURL(audio.src);
      audio.removeAttribute('src');
      audio = undefined;
    }
  }
  async function play(s: Score) {
    const desktop = view?.desktop;
    if (!desktop) return;
    if (track?.id === s.id && audio) {
      if (playing) audio.pause();
      else
        try {
          await audio.play();
        } catch {
          session.error = 'This audio format could not be played.';
        }
      return;
    }
    stop();
    const job = playId;
    try {
      const data = await desktop.track(s.id);
      if (job !== playId) return;
      if (!data.byteLength) {
        session.message = 'No local audio track was found for this beatmap.';
        return;
      }
      track = s;
      audio = new Audio(URL.createObjectURL(new Blob([data])));
      audio.onplay = () => {
        if (job === playId) playing = true;
      };
      audio.onpause = () => {
        if (job === playId) playing = false;
      };
      await audio.play();
    } catch (e) {
      if (job === playId) {
        stop();
        session.error = typeof e === 'string' ? reason(e) : 'This track could not be played.';
      }
    }
  }
  $effect(() => {
    if (visible && !started) {
      started = true;
      void session.start();
    }
    if (!visible) audio?.pause();
  });
  $effect(() => {
    const current = session.current;
    return () => {
      if (current) stop();
    };
  });
  onDestroy(() => {
    session.dispose();
    stop();
  });
  function navigate(to: Section, preset?: string) {
    session.settings = false;
    if (!view) {
      void session.focus();
      return;
    }
    if (preset !== undefined)
      view.filters = { ...view.filters, preset, maxMisses: null, maxNon300: null };
    view.sectionTo(to);
    void session.focus();
  }
</script>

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
  {#if track}
    {@const song = track}
    <Layout kind="frame">
      <Layout kind="inset">
        <LabelValue truncate title={song.title}><strong>{song.title}</strong></LabelValue>
        <LabelValue truncate tone="muted" size="tiny">{song.artist}</LabelValue>
        <Layout kind="row">
          <Button size="sm" variant="secondary" onclick={() => play(song)}>
            <Icon name={playing ? 'Pause' : 'Play'} />{playing ? 'Pause' : 'Play'}
          </Button>
          <Button size="icon-sm" variant="ghost" aria-label="Stop audio" onclick={stop}>
            <Icon name="X" />
          </Button>
        </Layout>
      </Layout>
    </Layout>
  {/if}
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
        onclick={() => session.close()}
      >
        <Icon name="X" size={14} />
      </Button>
    </Layout>
  {/if}
  <RailItem icon="Settings" current={session.settings} onclick={() => session.showSettings()}>
    Library & settings
  </RailItem>
{/snippet}
{#snippet body()}
  <ScanStatus {session} />
  {#if session.settings}
    <LibrarySettings {session} />
  {:else if view && view.summary.count}
    {#key view}<Results {view} {session} {play} playingId={playing ? track?.id : undefined} />{/key}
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
{#if visible}{@render shell(rail, footer, body)}{/if}
