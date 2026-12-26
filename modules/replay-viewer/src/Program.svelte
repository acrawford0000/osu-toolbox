<script module lang="ts">
  // Consume this Viewer visit, including its own tabs, only if the preceding
  // entry is the host that opened it. Never traverse past an unrelated app.
  export function returnFromViewer(source: string) {
    const nav = window.navigation;
    const entries = nav?.entries();
    const current = nav?.currentEntry?.index ?? 0;
    for (let i = current - 1; i >= 0; i--) {
      const url = entries?.[i]?.url;
      if (!url) break;
      const entry = new URL(url);
      if (entry.pathname !== location.pathname || entry.search !== location.search) break;
      if (entry.hash === source) {
        history.go(i - current);
        return;
      }
      if (entry.hash !== location.hash) break;
    }
    location.hash = source;
  }
</script>

<script lang="ts">
  import { untrack, onDestroy } from 'svelte';
  import {
    AppShell,
    ContextAction,
    Button,
    Icon,
    Layout,
    Note,
    PageHeader,
    Panel,
    LabelValue,
    StateView,
    RailGroup,
    RailItem,
    Modal,
    playback,
    Select,
    WaveformAlign,
    screenHistory,
  } from '@osu-toolbox/ui';
  import GlobalSettings from '@osu-toolbox/api-bridge/global';
  import { Player, save, type Page } from './player.svelte';
  import { builtins } from './skin';
  import { modes, modText, stamp } from './review';
  import type { InstalledSkin, Viewer } from './model';
  import DropPrompt from './DropPrompt.svelte';
  import InstalledSkins from './InstalledSkins.svelte';
  import ReplayBrowser from './ReplayBrowser.svelte';
  import ScoreLink from './ScoreLink.svelte';
  import ReplaySearch from './ReplaySearch.svelte';
  import { ReplayFilters, SkinFilters } from './library.svelte';
  import { Linked } from './linked.svelte';
  import { Panels, titles } from './panels.svelte';
  import Detach from './Detach.svelte';
  import WindowControls from './WindowControls.svelte';
  import Playback from './Playback.svelte';
  import SessionRoster from './SessionRoster.svelte';
  import SessionManager from './SessionManager.svelte';
  import ReplayMods from './ReplayMods.svelte';

  let {
    viewer,
    visible = true,
    backToToolbox,
    watch,
    returnToScores,
    returnToAnalyzer,
    returnToManager,
    returnToCollections,
    editSkin,
  }: {
    viewer: Viewer;
    visible?: boolean;
    backToToolbox?: string;
    editSkin?: (skin: InstalledSkin) => void;
    watch?:
      | { id: string; online?: boolean; url?: string; analyzerClient?: 'stable' | 'lazer' }
      | { revision: string }
      | { recording: () => ReturnType<Viewer['open']> };
    returnToScores?: () => void;
    returnToAnalyzer?: () => void;
    returnToManager?: () => void;
    returnToCollections?: () => void;
  } = $props();
  const p = new Player(untrack(() => viewer));
  const links = new Linked(
    p,
    untrack(() => viewer),
    true,
  );
  const session = links.session;
  $effect(() => {
    if (p.layout === 'compare' || p.page === 'windows') void links.ensureChoices();
  });
  function escape(e: KeyboardEvent) {
    if (
      visible &&
      e.key === 'Escape' &&
      p.searchB &&
      !linkOpen &&
      !document.querySelector('[role="dialog"][data-state="open"]') &&
      !e.defaultPrevented
    ) {
      if (p.proposal) p.cancelAlignment();
      else session.cancelSearch();
    }
  }
  const panels = new Panels(links);
  onDestroy(() => panels.close());
  let pendingRecording = $state.raw<() => ReturnType<Viewer['open']>>();
  function openRecording(load: () => ReturnType<Viewer['open']>) {
    pendingRecording = undefined;
    go('viewer');
    void p.load(load);
  }
  let consumed = $state.raw<typeof watch>();
  let options = $state(false);
  let linkOpen = $state(false);
  let compareOnline = $state(false);
  const filters = new ReplayFilters();
  const skinSearch = new SkinFilters();
  let initialized = false;
  const restore = screenHistory({
    // A handoff can arrive while the previous visit is still on Settings.
    // Associate the new history entry only after consuming the request.
    active: () => visible && (!watch || consumed === watch),
    read: () => {
      const screen: Page = p.page;
      const searching = screen === 'recent' || (screen === 'viewer' && !p.replay);
      const map = searching ? filters.detail?.map : undefined;
      return {
        page: (p.searchB ? 'choose-' : '') + screen + (map ? '-recordings' : ''),
        screen,
        searching,
        map,
      };
    },
    restore: ({ screen, searching, map }) => {
      if (searching) {
        if (map && filters.detail?.map.revision !== map.revision) filters.recordings(map);
        if (!map) filters.detail = undefined;
      }
      p.page = searching && p.replay ? 'recent' : screen;
      if (p.searchB) session.cancelSearch();
      options = false;
      linkOpen = false;
    },
  });
  onDestroy(() => p.destroy());
  $effect(() => {
    if (visible) {
      const current = watch;
      untrack(() => {
        if (!initialized) {
          initialized = true;
          void p.initSkins();
        }
        if (current && current !== consumed) {
          consumed = current;
          pendingRecording = undefined;
          if ('recording' in current) {
            if (p.replay || p.pending) pendingRecording = current.recording;
            else openRecording(current.recording);
            return;
          }
          if ('revision' in current) {
            go('viewer');
            void p.preview(current.revision);
            return;
          }
          linkOpen = false;
          go('viewer');
          void p.load(() =>
            current.url
              ? viewer.online(current.url)
              : current.online
                ? viewer.online(undefined, current.id)
                : viewer.open(current.id, current.analyzerClient),
          );
        }
      });
    }
  });
  $effect(() => {
    if (
      ((!visible || !['viewer', 'windows', 'inputs'].includes(p.page)) && !links.slots.length) ||
      playback.playing
    )
      untrack(() => p.pause());
  });
  $effect(() => p.audio.volumes(p.volume, p.music));
  $effect(() => {
    save('floatingInputs', p.floatingInputs);
    save('inputX', p.inputX);
    save('inputY', p.inputY);
    save('rate', p.rate);
    save('division', p.division);
    save('secondSpeed', p.secondSpeed ?? null);
    save('showLanes', p.showLanes);
    save('partnerMisses', session.partnerMisses);
    save('hiddenMisses', session.hiddenMisses);
    save('tintMisses', session.tintMisses);

    save('tintPatterns', p.tintPatterns);
    save('distinctCursors', p.distinctCursors);
    save('genericCatchers', p.genericCatchers);
    if (p.page !== 'windows' && p.highlightSkins) {
      p.highlightSkins = false;
      document.querySelector<HTMLButtonElement>('[aria-label="Manage comparison skins"]')?.focus();
    }
  });
  $effect(() => {
    save('slotColor.A', p.colors[0]);
    if (p.secondary) save('slotColor.' + p.secondId, p.colors[1]);
    else if (!session.find('B')) save('slotColor.B', p.colors[1]);
    save('colors', [p.colors[0], p.secondId === 'B' ? p.colors[1] : p.slotColor('B', '#63e8fc')]);
  });
  const skinName = $derived(
    p.skin.installed ? p.skin.installed.name + ' · osu!' + p.skin.installed.source : p.skin.name,
  );
  const simple = $derived(Number(p.skinId) < builtins.length);
  function open() {
    void p.load(() => viewer.open());
  }
  function go(page: Page) {
    if (page === 'recent') filters.focusSearch();
    if (p.searchB) session.cancelSearch();
    p.page = page;
    p.notice = '';
    p.problem = '';
    options = false;
  }
  function compare() {
    panels.dock('inspector');
    p.layout = p.layout === 'compare' ? 'study' : 'compare';
  }
  function online(second = false) {
    compareOnline = second;
    linkOpen = true;
  }
</script>

{#snippet roster()}<Layout kind="compact"><SessionRoster {session} title /></Layout>{/snippet}

<svelte:window onkeydown={escape} onpopstate={restore} />
{#snippet rail()}
  <RailGroup label="Playback">
    {#if returnToManager}
      <RailItem icon="ArrowLeft" onclick={returnToManager}>Back to Replay Manager</RailItem>
    {/if}
    {#if returnToCollections}
      <RailItem icon="ArrowLeft" onclick={returnToCollections}>Back to Collection Manager</RailItem>
    {/if}
    {#if returnToAnalyzer}
      <RailItem icon="ArrowLeft" onclick={returnToAnalyzer}>Back to Playstyle Analyzer</RailItem>
    {/if}
    {#if returnToScores}<RailItem icon="ArrowLeft" onclick={returnToScores}>
        Back to scores
      </RailItem>{/if}
    <RailItem
      icon="Clapperboard"
      current={p.page === 'viewer' && !p.searchB}
      onclick={() => go('viewer')}
    >
      Viewer
    </RailItem>
    <RailItem icon="Search" current={p.page === 'recent' || p.searchB} onclick={() => go('recent')}>
      Search replays
    </RailItem>
    {#if p.replay && p.map}
      <RailItem
        icon="Monitor"
        current={p.page === 'windows' && !p.searchB}
        onclick={() => go('windows')}
      >
        Linked windows
      </RailItem>
      <RailItem
        icon="Layers"
        current={p.page === 'inputs' && !p.searchB}
        onclick={() => go('inputs')}
      >
        All inputs
      </RailItem>
    {/if}
    <RailItem icon="Bookmark" current={p.page === 'bookmarks'} onclick={() => go('bookmarks')}>
      Bookmarks
    </RailItem>
    <RailItem icon="Palette" current={p.page === 'skins'} onclick={() => go('skins')}>
      Skins
    </RailItem>
  </RailGroup>
{/snippet}
{#snippet openFile(primary = false)}
  <Button variant={primary ? 'default' : 'outline'} disabled={p.pending} onclick={open}>
    <Icon name="FolderOpen" />Open replay
  </Button>
{/snippet}
{#snippet skinPicker()}
  <ContextAction
    label="Edit in Skin Studio"
    scope={p.skin.installed ? skinName : undefined}
    action={editSkin && p.skin.installed
      ? () => {
          if (p.skin.installed) editSkin?.(p.skin.installed);
        }
      : undefined}
  >
    <Button variant="outline" title={'Current skin · ' + skinName} onclick={() => go('skins')}>
      <Icon name="Palette" />Change skins
    </Button>
  </ContextAction>
{/snippet}
{#snippet back()}
  <Button variant="outline" onclick={() => go('viewer')}>
    <Icon name="ArrowLeft" />Back to viewer
  </Button>
{/snippet}
{#snippet attempts()}
  <Panel title="Find a replay or beatmap" icon="Search">
    {#snippet action()}
      <Layout kind="row">
        <LabelValue size="small" tone="muted" truncate title={skinName}>
          {simple ? 'Simplified · ' : ''}{skinName}
        </LabelValue>
        {@render skinPicker()}
      </Layout>
    {/snippet}
    <ReplaySearch {p} {viewer} {filters} allowCompare />
  </Panel>
{/snippet}
{#if visible}
  <AppShell
    name="Replay Viewer"
    {rail}
    {backToToolbox}
    settings={{
      label: 'Global Settings',
      current: p.page === 'settings',
      onclick: () => go('settings'),
    }}
  >
    {#if p.problem && !p.searchB}
      <StateView kind="error" title="Replay Viewer" description={p.problem}>
        {#snippet action()}<Button variant="outline" onclick={() => (p.problem = '')}>
            Dismiss
          </Button>{/snippet}
      </StateView>
    {/if}
    {#if p.pending && !p.searchB}<Layout kind="row">
        <Note live>Opening replay…</Note><Button variant="outline" onclick={() => p.cancel()}>
          Cancel
        </Button>
      </Layout>{/if}
    {#if p.notice}<Layout kind="row">
        <Note live>{p.notice}</Note><Button
          variant="ghost"
          size="sm"
          onclick={() => (p.notice = '')}
        >
          Dismiss
        </Button>
      </Layout>{/if}
    {#if p.searchB && p.replay && p.map}
      <PageHeader
        title={'Choose replay · ' + session.target}
        description={p.map.artist +
          ' – ' +
          p.map.title +
          ' · ' +
          (session.replacing
            ? 'Replace only ' + session.target
            : 'Choose a recording or Auto. Other modes open separately by default.')}
      >
        {#snippet actions()}
          <Layout kind="row">
            <Button
              variant="outline"
              disabled={p.pending || session.busy}
              onclick={() => p.load(() => viewer.open(), true)}
            >
              <Icon name="FolderOpen" />Open replay
            </Button>
            <Button variant="outline" onclick={() => online(true)}>
              <Icon name="ExternalLink" />Score link
            </Button>
            <Button
              variant="outline"
              disabled={session.busy}
              onclick={() => session.cancelSearch()}
            >
              <Icon name="ArrowLeft" />Cancel
            </Button>
          </Layout>
        {/snippet}
      </PageHeader>
      {#if !session.replacing}<Layout kind="row">
          <Select
            label="Placement"
            compact
            options={session.destinations}
            bind:value={session.placement}
          />
          <Note>One soundtrack · Align other mapsets before adding them.</Note>
        </Layout>{/if}
      {#if p.problem}<Note live>{p.problem}</Note>{/if}
      {#if p.pending || session.busy}<Note live>Opening replay…</Note>{/if}
      <ReplaySearch
        {viewer}
        {p}
        compare
        filters={p.comparison}
        targetLabel={session.target}
        compareAction={(mode) => session.action(mode)}
        aside={roster}
      />
    {:else if (p.page === 'windows' || p.page === 'inputs') && p.replay && p.map}
      <PageHeader
        title={p.page === 'windows' ? 'Linked windows' : 'All inputs'}
        description={p.map.artist +
          ' – ' +
          p.map.title +
          ' · ' +
          session.tracks.length +
          ' plays · One soundtrack'}
      >
        {#snippet actions()}<Layout kind="row">
            <Button
              disabled={session.full || session.busy || p.pending}
              onclick={() => session.openSearch()}
            >
              <Icon name="Plus" />Add replay
            </Button>
            {@render back()}
          </Layout>{/snippet}
      </PageHeader>
      <SessionManager {session} />
    {:else if p.page === 'settings'}
      <PageHeader title="Global Settings" actions={back} /><GlobalSettings />
    {:else if p.page === 'recent'}
      <ReplayBrowser
        {session}
        {p}
        {viewer}
        {filters}
        {back}
        online={() => online()}
        targetLabel={session.secondary?.id ?? session.next}
        aside={p.replay && p.map ? roster : undefined}
      />
    {:else if p.page === 'skins'}
      <PageHeader
        title="Skins"
        description="Choose a skin for each game mode. Changes keep your current replay position."
        actions={back}
      />
      <Panel title={skinName} icon="Palette">
        <Layout kind="row">
          <Button disabled={p.skinBusy} onclick={() => p.importSkin(() => viewer.skin(false))}>
            Import .osk
          </Button><Button
            variant="outline"
            disabled={p.skinBusy}
            onclick={() => p.importSkin(() => viewer.skin(true))}
          >
            Choose skin folder
          </Button>
          {#if editSkin && p.skin.installed}
            <Button
              variant="outline"
              onclick={() => p.skin.installed && editSkin?.(p.skin.installed)}
            >
              Edit in Skin Studio
            </Button>
          {/if}
        </Layout>
        <Note>
          {p.skinBusy
            ? 'Preparing skin…'
            : (p.skin.installed?.name ?? p.skin.name) +
              ' · ' +
              p.skin.colors.length +
              ' combo colors · ' +
              Object.keys(p.skin.images).length +
              ' custom sprites · ' +
              Object.keys(p.skin.sounds).length +
              ' custom samples'}
        </Note>
        <Layout kind="row">
          <LabelValue size="small" tone="muted">Simplified</LabelValue>
          {#each builtins as skin, i (i)}
            <Button
              size="sm"
              disabled={p.skinBusy}
              variant={p.skinId === String(i) ? 'default' : 'secondary'}
              aria-pressed={p.skinId === String(i)}
              onclick={() => p.selectSkin(String(i))}
            >
              {skin.name}
            </Button>
          {/each}
        </Layout>
        {#if simple && p.skins[builtins.length]}
          {@const last = p.skins[builtins.length]!}
          <Layout kind="row">
            <LabelValue size="small" tone="muted">Last custom skin</LabelValue>
            <Button
              variant="outline"
              size="sm"
              disabled={p.skinBusy}
              onclick={() => p.selectSkin(String(builtins.length))}
            >
              <LabelValue truncate>
                {last.installed
                  ? last.installed.name + ' · osu!' + last.installed.source
                  : last.name}
              </LabelValue>
            </Button>
          </Layout>
        {/if}
        {#each p.skin.warnings ?? [] as warning (warning)}<Note>{warning}</Note>{/each}
      </Panel>
      <InstalledSkins {editSkin} {viewer} {p} filters={skinSearch} />
    {:else if p.page === 'bookmarks'}
      <PageHeader
        title="Bookmarks"
        description={p.map
          ? p.map.title + ' [' + p.map.version + ']'
          : 'Open a replay to see bookmarks for that map.'}
        actions={back}
      />
      {#if p.map}
        <Panel title="Saved moments" icon="Bookmark">
          <Button onclick={() => p.bookmark('')}>Bookmark {stamp(p.time)}</Button>
          {#each p.marks as mark (mark.time)}<Layout kind="between">
              <Button
                variant="link"
                onclick={() => {
                  p.seek(mark.time);
                  go('viewer');
                }}
              >
                {stamp(mark.time)} · {mark.label}
              </Button><Button variant="ghost" onclick={() => p.removeMark(mark.time)}>
                Remove
              </Button>
            </Layout>{:else}<Note>
              Press B during playback or add a note in Viewer options.
            </Note>{/each}
        </Panel>
      {/if}
    {:else if p.replay && p.map}
      <PageHeader
        title={p.map.title + ' [' + p.map.version + ']'}
        description={[
          p.map.artist,
          p.replay.auto ? 'Auto preview' : 'Played by ' + p.replay.player,
          p.replay.auto
            ? 'Generated inputs'
            : p.replay.version >= 30000000
              ? 'osu!lazer'
              : 'osu!stable',
          modes[p.replay.mode],
          simple ? 'Simplified · ' + skinName : skinName,
          p.replay.mode !== p.map.mode ? 'Converted map · approximate objects' : '',
          p.replay.lazer?.mods?.some((m) => m.acronym === 'AS')
            ? 'Variable speed · fixed-rate preview'
            : '',
          p.replay.mods & 2097152 ? 'Random · original object positions' : '',
          p.silent ? 'No audio' : '',
        ]
          .filter(Boolean)
          .join(' · ')}
      >
        {#snippet actions()}
          <Layout kind="row">
            {@render skinPicker()}
            <Button
              variant={p.layout === 'compare' ? 'secondary' : 'outline'}
              aria-pressed={p.layout === 'compare'}
              onclick={compare}
            >
              <Icon name="Columns3" />Compare
            </Button>
            <Button variant="outline" onclick={() => (options = true)}>
              <Icon name="SlidersHorizontal" />Viewer options
            </Button>
          </Layout>
        {/snippet}
      </PageHeader>
      <WindowControls {links} detached={panels.open.includes('windows')}>
        {#snippet actions()}<Detach {panels} name="windows" />{/snippet}
        <ReplayMods {p} />
        {#each panels.open as name (name)}
          <Button size="sm" variant="outline" onclick={() => panels.dock(name)}>
            <Icon name="PanelRightOpen" />Dock {titles[name].toLowerCase()}
          </Button>
        {/each}
      </WindowControls>
      <Playback {p} {viewer} {panels} bind:options compareLink={() => online(true)} />
    {:else if p.replay}
      <PageHeader
        title="Find the matching beatmap"
        description={p.replay.player +
          ' · ' +
          modes[p.replay.mode] +
          ' · ' +
          modText(p.replay) +
          ' · ' +
          p.replay.score.toLocaleString() +
          ' score · ' +
          p.replay.combo +
          '× · ' +
          p.replay.misses +
          ' misses'}
      />
      <Panel title="Beatmap revision unavailable" icon="Map">
        <Note>
          Choose the original .osu or .osz file. The viewer checks the recorded map checksum before
          playback.
        </Note>
        <code>{p.replay.hash}</code>
        <Layout kind="row">
          <Button onclick={() => p.locate()} disabled={p.pending}>
            Locate beatmap
          </Button>{@render openFile()}
        </Layout>
      </Panel>
    {:else}
      <PageHeader
        title="Replay Viewer"
        description="Search your saved plays or drop a replay (.osr), skin (.osk) or skin folder here."
      >
        {#snippet actions()}
          <Layout kind="row">
            {@render openFile(true)}<Button variant="outline" onclick={() => online()}>
              <Icon name="ExternalLink" />Open score link
            </Button>
          </Layout>
        {/snippet}
      </PageHeader>
      {@render attempts()}
    {/if}
    <Modal
      bind:open={
        () => !!p.proposal,
        (v) => {
          if (!v) p.cancelAlignment();
        }
      }
      title={'Align replay ' + session.target}
      description="Check both waveforms before starting playback."
    >
      {#if p.proposal}
        <Layout kind="inset">
          <strong>
            Review different audio · {p.proposal.map.artist} – {p.proposal.map.title} [{p.proposal
              .map.version}]
          </strong>
          <Note>
            Check the start and end. A single offset cannot correct different tempos or edits.
          </Note>
          <WaveformAlign
            {...p.proposal.waves}
            target={session.target}
            initial={p.proposal.waves.suggestion}
            position={p.time}
            apply={(v) => p.applyOffset(v)}
            cancel={() => p.cancelAlignment()}
          />
        </Layout>
      {/if}
    </Modal>
    <Modal
      bind:open={
        () => !!session.adjusting,
        (v) => {
          if (!v) session.adjusting = undefined;
        }
      }
      title={'Align audio · ' + (session.adjusting?.track.id ?? '')}
      description="Align the selected replay to the main soundtrack."
    >
      {#if session.adjusting}
        <Layout kind="inset">
          <strong>
            {session.adjusting.track.map.version} · {session.adjusting.track.replay.player}
          </strong>
          <WaveformAlign
            {...session.adjusting.waves}
            target={session.adjusting.track.id}
            initial={session.adjusting.track.shift}
            position={p.time}
            apply={(v) => session.apply(v)}
            cancel={() => (session.adjusting = undefined)}
          />
        </Layout>
      {/if}
    </Modal>
    <Modal
      bind:open={
        () => !!pendingRecording,
        (v) => {
          if (!v) pendingRecording = undefined;
        }
      }
      title="Replace current replay?"
      description="Replay Manager has a new recording ready."
    >
      <Note>Opening it replaces the current playback. Close to keep the current replay.</Note>
      {#snippet actions()}
        <Button onclick={() => pendingRecording && openRecording(pendingRecording)}>
          Replace replay
        </Button>
      {/snippet}
    </Modal>
    <DropPrompt
      {viewer}
      {p}
      onoffer={() => {
        if (p.searchB) session.cancelSearch();
        options = false;
        linkOpen = false;
      }}
    />
    {#if linkOpen}<ScoreLink
        bind:open={linkOpen}
        load={(url) => void p.load(() => viewer.online(url), compareOnline)}
      />{/if}
  </AppShell>
{/if}
