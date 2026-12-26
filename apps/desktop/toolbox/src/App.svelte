<script lang="ts">
  import UpdateHost from '@osu-toolbox/api-bridge/update-host';
  import BeatmapAuditor from '@osu-toolbox/module-beatmap-auditor';
  import { auditor } from '@osu-toolbox/score-bridge';
  import MedalBrowser from '@osu-toolbox/module-medal-browser';
  import ScoreDownloader from '@osu-toolbox/module-score-downloader';
  import { downloader, startScoreUpdates } from '@osu-toolbox/score-bridge';
  import { onMount, tick } from 'svelte';
  import {
    AppShell,
    playback,
    PageHeader,
    AppCarousel,
    HomeCards,
    animateLaunch,
    SearchField,
    Select,
    Button,
    Dialog,
    Note,
    RailGroup,
    RailItem,
  } from '@osu-toolbox/ui';
  import { chart } from '@osu-toolbox/chart-bridge';
  import ReplayManager from '@osu-toolbox/module-replay-manager';
  import { replayManager, selectedRecording } from '@osu-toolbox/score-bridge';
  import ReplayViewer from '@osu-toolbox/module-replay-viewer';
  const loadStudio = () => import('@osu-toolbox/module-skin-studio');
  import type { InstalledSkin } from '@osu-toolbox/module-replay-viewer/desktop';
  import {
    library,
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
  import Chart from '@osu-toolbox/module-chart';
  import type { NearbyAward } from '@osu-toolbox/module-score-explorer/model';
  import ScoreExplorer from '@osu-toolbox/module-score-explorer';
  import GlobalSettings from '@osu-toolbox/api-bridge/global';
  import {
    apps,
    homeLayouts,
    readHome,
    saveHome,
    validLayout,
    type HomePreferences,
  } from './catalog';
  import { version } from '../package.json';

  onMount(startScoreUpdates);
  playback.configure(music);
  const titles = {
    '#beatmap-auditor': 'Beatmap Auditor · osu! Toolbox',
    '#medal-browser': 'Medal Browser · osu! Toolbox',
    '#score-downloader': 'Score Downloader · osu! Toolbox',
    '#skin-studio': 'Skin Studio · osu! Toolbox',
    '#tools': 'osu! Toolbox',
    '#replay-manager': 'Replay Manager · osu! Toolbox',
    '#replay-viewer': 'Replay Viewer · osu! Toolbox',
    '#api': 'Global Settings · osu! Toolbox',
    '#score-explorer': 'Score Explorer · osu! Toolbox',
    '#chart': 'osu! Chart · osu! Toolbox',
    '#beatmap-explorer': 'Beatmap Explorer · osu! Toolbox',
    '#collection-manager': 'Collection Manager · osu! Toolbox',
    '#mapset-verifier': 'Mapset Verifier · osu! Toolbox',
  };
  type Route = keyof typeof titles;
  function currentRoute(): Route {
    return Object.hasOwn(titles, location.hash) ? (location.hash as Route) : '#tools';
  }

  // The initial launcher and its Tools rail link must be the same history step.
  const initial = currentRoute();
  if (initial !== location.hash) history.replaceState(null, '', initial);
  let hash = $state(initial);
  let studioModule = $state.raw(initial === '#skin-studio' ? loadStudio() : undefined);
  let edit = $state.raw<InstalledSkin>();
  function editSkin(skin: InstalledSkin) {
    edit = { ...skin };
    location.hash = '#skin-studio';
  }
  let nearby = $state<NearbyAward>();
  function openNearby(award: Omit<NearbyAward, 'minutes' | 'page'>) {
    nearby = { ...award, minutes: '15', page: 0 };
    location.hash = '#score-explorer';
  }
  let watch = $state<
    | { id: string; online?: boolean; url?: string }
    | { revision: string }
    | ReturnType<typeof selectedRecording>
  >();
  function watchReplay(id: string, online = false) {
    watch = { id, online };
    location.hash = '#replay-viewer';
  }
  // Restore each program and the launcher after its content has mounted.
  history.scrollRestoration = 'manual';
  const positions: Partial<Record<Route, number>> = {};

  let home = $state(readHome());
  let saved = $state(true);
  let query = $state('');
  let selection = $state('replay-viewer');
  let favoritesOnly = $state(false);
  let alphabetical = $state(false);
  let collapsed = $state<string[]>([]);
  const order = [
    'beatmap-auditor',
    'mapset-verifier',
    'beatmap-explorer',
    'collection-manager',
    'score-explorer',
    'replay-viewer',
    'replay-manager',
    'skin-studio',
    'medal-browser',
    'score-downloader',
    'chart',
  ];
  const reel = order.map((id) => apps.find((app) => app.id === id)!);
  const compact = apps.map((app) => ({ ...app, description: app.summary }));
  function update(change: Partial<HomePreferences>) {
    home = { ...home, ...change };
    saved = saveHome(home);
  }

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
    if (selection !== app.id) {
      selection = app.id;
      if (returning) {
        query = '';
        favoritesOnly = favoritesOnly && home.favorites.includes(app.id);
      }
      await tick();
    }
    if (signal.aborted) return;
    await animateLaunch(app.id, returning, signal, swap);
  }

  async function swap() {
    positions[hash] = window.scrollY;
    hash = currentRoute();
    if (hash !== '#score-explorer') nearby = undefined;
    if (hash === '#skin-studio') studioModule ??= loadStudio();
    await tick();
    document.getElementById('main')?.focus({ preventScroll: true });
    window.scrollTo(0, nearby ? 0 : (positions[hash] ?? 0));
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
        <Select
          label="Home layout"
          options={homeLayouts}
          bind:value={() => home.layout, (layout) => update({ layout: validLayout(layout) })}
        />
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
            apps={compact}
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
  <BeatmapAuditor {auditor} visible={hash === '#beatmap-auditor'} backToToolbox="#tools" />
  <MedalBrowser {openNearby} visible={hash === '#medal-browser'} backToToolbox="#tools" />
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
      ? () => {
          location.hash = '#replay-manager';
        }
      : undefined}
    returnToCollections={watch && 'revision' in watch
      ? () => {
          location.hash = '#collection-manager';
        }
      : undefined}
    returnToScores={watch && 'url' in watch && watch.url
      ? () => {
          location.hash = '#score-downloader';
        }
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
  <Chart {chart} visible={hash === '#chart'} backToToolbox="#tools" />
  <MapsetVerifier {verifier} visible={hash === '#mapset-verifier'} backToToolbox="#tools" />
</UpdateHost>
