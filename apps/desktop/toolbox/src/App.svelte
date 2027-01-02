<script lang="ts">
  import MappingTools from '@osu-toolbox/module-mapping-tools';
  import { mapping } from '@osu-toolbox/score-bridge/mapping';
  import { saveStoryboard } from '@osu-toolbox/score-bridge/storyboard';
  import UpdateHost from '@osu-toolbox/api-bridge/update-host';
  import LyricStoryboard from '@osu-toolbox/module-lyric-storyboard';
  import BeatmapAuditor from '@osu-toolbox/module-beatmap-auditor';
  import BeatmapSync from '@osu-toolbox/module-beatmap-sync';
  import { auditor, beatmapSync } from '@osu-toolbox/score-bridge';
  import PPCounter from '@osu-toolbox/module-pp-counter';
  import { groups } from '@osu-toolbox/module-pp-counter/groups';
  import { ppHost } from './pp-counter';
  import TournamentClient from '@osu-toolbox/module-tournament-client';
  import MedalBrowser from '@osu-toolbox/module-medal-browser';
  import PPRecommender from '@osu-toolbox/module-pp-recommender';
  import { recommender } from '@osu-toolbox/score-bridge';
  import ScoreDownloader from '@osu-toolbox/module-score-downloader';
  import { downloader, startScoreUpdates } from '@osu-toolbox/score-bridge';
  import { onMount, tick } from 'svelte';
  import {
    AppShell,
    playback,
    songTitles,
    PageHeader,
    AppCarousel,
    HomeCards,
    Layout,
    animateLaunch,
    SearchField,
    Select,
    Button,
    Dialog,
    Note,
    RailGroup,
    RailItem,
  } from '@osu-toolbox/ui';
  import { invoke, isTauri } from '@tauri-apps/api/core';
  import StatsSignature from '@osu-toolbox/module-stats-signature';

  import { chart } from '@osu-toolbox/chart-bridge';
  import ReplayManager from '@osu-toolbox/module-replay-manager';
  import { replayManager, selectedRecording } from '@osu-toolbox/score-bridge';
  import ReplayViewer, { returnFromViewer } from '@osu-toolbox/module-replay-viewer';
  const loadStudio = () => import('@osu-toolbox/module-skin-studio');
  import type { InstalledSkin } from '@osu-toolbox/module-replay-viewer/desktop';
  import {
    library,
    playstyle,
    music,
    verifier,
    explorer,
    collectionManager,
    viewer,
    studio,
    studioViewer,
  } from '@osu-toolbox/score-bridge';
  import BeatmapExplorer from '@osu-toolbox/module-beatmap-explorer';
  import CollectionManager from '@osu-toolbox/module-collection-manager';
  import MapsetVerifier from '@osu-toolbox/module-mapset-verifier';
  import PlaystyleAnalyzer from '@osu-toolbox/module-playstyle-analyzer';
  import Chart from '@osu-toolbox/module-chart';
  import type { NearbyAward } from '@osu-toolbox/module-score-explorer/model';
  import ScoreExplorer from '@osu-toolbox/module-score-explorer';
  import GlobalSettings from '@osu-toolbox/api-bridge/global';
  import MirrorSettings from './MirrorSettings.svelte';
  import {
    apps,
    homeLayouts,
    readHome,
    saveHome,
    validLayout,
    type HomePreferences,
  } from './catalog';
  import { version } from '../package.json';

  onMount(() => startScoreUpdates(() => playback.invalidate()));
  onMount(() => songTitles.watch());
  onMount(() => {
    const syncMusic = () => playback.invalidate();
    window.addEventListener('toolbox-scores-updated', syncMusic);
    return () => window.removeEventListener('toolbox-scores-updated', syncMusic);
  });
  playback.configure(music);
  const titles: Record<string, string> = {
    '#tools': 'osu! Toolbox',
    '#api': 'Global Settings · osu! Toolbox',
    ...Object.fromEntries(apps.map((app) => [app.href, app.title + ' · osu! Toolbox'])),
  };
  async function openSignature(url: string) {
    if (isTauri()) return invoke<void>('open_stats_signature', { url });
    const tab = window.open('about:blank', '_blank');
    if (!tab) throw new Error('Popup blocked');
    tab.opener = null;
    tab.location.replace(url);
  }

  function currentRoute() {
    return Object.hasOwn(titles, location.hash) ? location.hash : '#tools';
  }

  // The initial launcher and its Tools rail link must be the same history step.
  const initial = currentRoute();
  if (initial !== location.hash) history.replaceState(null, '', initial);
  let hash = $state(initial);
  let studioModule = $state.raw(initial === '#skin-studio' ? loadStudio() : undefined);
  let edit = $state.raw<InstalledSkin>();
  let counterGroups = $state.raw(groups());
  let counterRequest = $state.raw<{ id: string; favorite: boolean }>();
  function editCounter(id: string, favorite: boolean) {
    edit = undefined;
    counterRequest = { id, favorite };
    location.hash = '#skin-studio';
  }
  function editSkin(skin: InstalledSkin) {
    counterRequest = undefined;
    edit = { ...skin };
    location.hash = '#skin-studio';
  }
  let nearby = $state<NearbyAward>();
  function openNearby(award: Omit<NearbyAward, 'minutes' | 'page'>) {
    nearby = { ...award, minutes: '15', page: 0 };
    location.hash = '#score-explorer';
  }
  let watch = $state<
    | { id: string; online?: boolean; url?: string; analyzerClient?: 'stable' | 'lazer' }
    | { revision: string }
    | ReturnType<typeof selectedRecording>
  >();
  function watchReplay(id: string, online = false) {
    watch = { id, online };
    location.hash = '#replay-viewer';
  }
  // Restore each program and the launcher after its content has mounted.
  history.scrollRestoration = 'manual';
  const positions: Partial<Record<string, number>> = {};

  let home = $state(readHome());
  let saved = $state(true);
  let query = $state('');
  let selection = $state(apps.find((app) => app.href === initial)?.id ?? 'replay-viewer');
  let favoritesOnly = $state(false);
  let alphabetical = $state(false);
  let collapsed = $state<string[]>([]);
  const reel = [...apps].sort((a, b) => a.carouselOrder - b.carouselOrder);
  function update(change: Partial<HomePreferences>) {
    home = { ...home, ...change };
    saved = saveHome(home);
  }

  // Hash changes create visits. Keep the exact launcher and scroll offset for
  // Back/Forward separately from each app's latest session on explicit reopen.
  function launcher() {
    return { query, selection, favoritesOnly, alphabetical, collapsed: [...collapsed] };
  }
  const visits = new WeakMap<
    NavigationHistoryEntry,
    {
      top: number;
      home?: ReturnType<typeof launcher>;
    }
  >();
  onMount(() => {
    function leaving({ from }: NavigationCurrentEntryChangeEvent) {
      if (currentRoute() === hash || !from.url || new URL(from.url).hash !== hash) return;
      visits.set(from, { top: window.scrollY, home: hash === '#tools' ? launcher() : undefined });
    }
    window.navigation?.addEventListener('currententrychange', leaving);
    return () => window.navigation?.removeEventListener('currententrychange', leaving);
  });

  let navigation: AbortController | undefined;
  async function navigate() {
    navigation?.abort();
    navigation = new AbortController();
    const { signal } = navigation;
    const next = currentRoute();
    const returning = next === '#tools';
    const app = apps.find((item) => item.href === (returning ? hash : next));
    if (home.layout !== 'carousel' || !app || (!returning && hash !== '#tools')) {
      await swap();
      return;
    }
    if (!returning && selection !== app.id) {
      selection = app.id;
      await tick();
    }
    if (signal.aborted) return;
    await animateLaunch(app.id, returning, signal, swap);
  }

  async function swap() {
    const previous = hash;
    positions[hash] = window.scrollY;
    const entry = window.navigation?.currentEntry;
    const visit = entry && visits.get(entry);
    hash = currentRoute();
    if (hash === '#tools' && visit?.home) {
      ({ query, selection, favoritesOnly, alphabetical, collapsed } = visit.home);
    }
    if (hash !== '#score-explorer') nearby = undefined;
    if (hash === '#skin-studio') studioModule ??= loadStudio();
    await tick();
    const main = document.getElementById('main');
    const card =
      hash === '#tools' && home.layout !== 'carousel'
        ? main?.querySelector<HTMLAnchorElement>(`a[data-home-app][href="${previous}"]`)
        : null;
    (card ?? main)?.focus({ preventScroll: true });
    window.scrollTo(0, visit?.top ?? (nearby ? 0 : (positions[hash] ?? 0)));
    // A number shortcut can launch a card above the saved scroll position.
    card?.scrollIntoView({ block: 'nearest' });
  }
</script>

<svelte:window onhashchange={navigate} />
<svelte:head><title>{titles[hash]}</title></svelte:head>

{#snippet rail()}
  {#if home.layout === 'carousel' && hash === '#tools'}
    <RailItem href="#tools" icon="LayoutGrid" current>Tools</RailItem>
  {:else}
    <RailGroup label="Workspace">
      <RailItem href="#tools" icon="LayoutGrid" current={hash === '#tools'}>Tools</RailItem>
    </RailGroup>
  {/if}
{/snippet}

{#snippet about()}
  <Dialog trigger="About" icon="Info" title="osu! Toolbox" description={'Version ' + version}>
    <p>A desktop home for tools that work with osu!stable and osu!lazer.</p>
    <Note>Local libraries stay on this device. Online features are optional.</Note>
  </Dialog>
{/snippet}

{#snippet search()}
  <SearchField
    compact
    quick
    label="Find an app or task"
    placeholder="Find an app or task"
    bind:value={query}
  />
{/snippet}

<UpdateHost>
  {#if hash === '#tools' || hash === '#api'}
    <AppShell
      {rail}
      launcher={hash === '#tools' && home.layout === 'carousel'}
      actions={hash === '#tools' && home.layout === 'carousel' ? about : undefined}
      backToToolbox={hash === '#api' ? '#tools' : undefined}
      settings={{ current: hash === '#api', label: 'Global Settings', href: '#api' }}
    >
      {#if hash === '#api'}
        <PageHeader
          title="Global Settings"
          description="Manage game folders, updates, your default player, API connection and performance across apps."
        />
        <Layout kind="stackable-field-action">
          <Layout kind="filter-grid">
            <Select
              label="Home layout"
              options={homeLayouts}
              bind:value={() => home.layout, (layout) => update({ layout: validLayout(layout) })}
            />
            <Select
              label="Japanese song titles"
              options={songTitles.options}
              bind:value={() => songTitles.mode, songTitles.set}
            />
          </Layout>
          {#if isTauri()}<MirrorSettings />{/if}
        </Layout>
        {#if songTitles.mode !== 'original'}
          <Note>
            {songTitles.mode === 'supplied'
              ? 'Without a Latin title, only songs with kana use an offline estimate.'
              : 'Offline estimates take priority. Titles without kana keep the original alongside the estimate.'}
            Names and kanji can be misread. Search by original title or romaji.
          </Note>
        {/if}
        {#if !songTitles.saved}
          <Note live>
            Title changes apply only in this window because local storage is unavailable.
          </Note>
        {/if}
        {#if !saved}<Note>
            Changes to Home apply only in this window because local storage is unavailable.
          </Note>{/if}
        <GlobalSettings {library} />
      {:else}
        {#if !saved}<Note>
            Changes to Home apply only in this window because local storage is unavailable.
          </Note>{/if}
        {#if home.layout === 'carousel'}
          <AppCarousel
            apps={reel}
            bind:query
            bind:selection
            bind:favoritesOnly
            bind:alphabetical
            favorites={home.favorites}
            onfavorites={(favorites) => update({ favorites })}
            previewRoot="/previews"
          />
        {:else}
          <PageHeader title="Tools" actions={about} />
          <HomeCards
            bind:collapsed
            layout={home.layout}
            {apps}
            {query}
            {search}
            shortcuts={home.shortcuts}
            onshortcuts={(shortcuts) => update({ shortcuts })}
            onclear={() => (query = '')}
          />
        {/if}
      {/if}
    </AppShell>
  {/if}
  {#if studioModule}
    {#await studioModule then { default: SkinStudio }}
      <SkinStudio
        viewer={studioViewer}
        {studio}
        {counterGroups}
        {counterRequest}
        onCounterHandled={() => (counterRequest = undefined)}
        {edit}
        visible={hash === '#skin-studio'}
        backToToolbox="#tools"
      />
    {:catch}
      {#if hash === '#skin-studio'}<AppShell name="Skin Studio" backToToolbox="#tools" {rail}>
          <PageHeader title="Skin Studio could not load" /><Button
            onclick={() => (studioModule = loadStudio())}
          >
            Retry
          </Button>
        </AppShell>{/if}
    {/await}
  {/if}
  <MappingTools {mapping} visible={hash === '#mapping-tools'} backToToolbox="#tools" />
  <LyricStoryboard {saveStoryboard} visible={hash === '#lyric-storyboard'} backToToolbox="#tools" />
  <BeatmapSync sync={beatmapSync} visible={hash === '#beatmap-sync'} backToToolbox="#tools" />
  <BeatmapAuditor {auditor} visible={hash === '#beatmap-auditor'} backToToolbox="#tools" />
  <PPCounter
    catalogChanged={() => (counterGroups = groups())}
    {editCounter}
    host={ppHost}
    visible={hash === '#pp-counter'}
    backToToolbox="#tools"
  />
  <TournamentClient
    {viewer}
    popout={viewer.popout}
    visible={hash === '#tournament-client'}
    backToToolbox="#tools"
  />
  <MedalBrowser {openNearby} visible={hash === '#medal-browser'} backToToolbox="#tools" />
  <PPRecommender {recommender} visible={hash === '#pp-recommender'} backToToolbox="#tools" />
  <ScoreDownloader
    {downloader}
    visible={hash === '#score-downloader'}
    backToToolbox="#tools"
    watchReplay={(id) => {
      watch = { id, url: 'https://osu.ppy.sh/scores/' + id };
      location.hash = '#replay-viewer';
    }}
  />
  <ReplayManager
    manager={replayManager}
    preview={async (key, copy) => {
      watch = selectedRecording(key, copy);
      location.hash = '#replay-viewer';
    }}
    visible={hash === '#replay-manager'}
    backToToolbox="#tools"
  />
  <ReplayViewer
    returnToManager={watch && 'recording' in watch
      ? () => returnFromViewer('#replay-manager')
      : undefined}
    returnToCollections={watch && 'revision' in watch
      ? () => returnFromViewer('#collection-manager')
      : undefined}
    returnToAnalyzer={watch && 'id' in watch && watch.analyzerClient
      ? () => returnFromViewer('#playstyle-analyzer')
      : undefined}
    returnToScores={watch && 'id' in watch && !watch.analyzerClient
      ? () =>
          returnFromViewer(
            watch && 'url' in watch && watch.url ? '#score-downloader' : '#score-explorer',
          )
      : undefined}
    {editSkin}
    {viewer}
    {watch}
    visible={hash === '#replay-viewer'}
    backToToolbox="#tools"
  />
  <ScoreExplorer
    bind:nearby
    {watchReplay}
    {library}
    visible={hash === '#score-explorer'}
    backToToolbox="#tools"
  />
  <BeatmapExplorer {explorer} visible={hash === '#beatmap-explorer'} backToToolbox="#tools" />
  <CollectionManager
    manager={collectionManager}
    preview={(revision) => {
      watch = { revision };
      location.hash = '#replay-viewer';
    }}
    visible={hash === '#collection-manager'}
    backToToolbox="#tools"
  />
  <PlaystyleAnalyzer
    desktop={playstyle}
    watchReplay={(id, analyzerClient) => {
      watch = { id, analyzerClient };
      location.hash = '#replay-viewer';
    }}
    visible={hash === '#playstyle-analyzer'}
    backToToolbox="#tools"
  />
  <StatsSignature
    visible={hash === '#stats-signature'}
    backToToolbox="#tools"
    openSvg={openSignature}
  />
  <Chart {chart} visible={hash === '#chart'} backToToolbox="#tools" />
  <MapsetVerifier {verifier} visible={hash === '#mapset-verifier'} backToToolbox="#tools" />
</UpdateHost>
