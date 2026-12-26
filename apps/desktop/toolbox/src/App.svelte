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
    ToolCard,
    Button,
    Icon,
    Dialog,
    Layout,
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

  async function navigate() {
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
  <RailGroup label="Workspace">
    <RailItem href="#tools" icon="LayoutGrid" current={hash === '#tools'}>Tools</RailItem>
  </RailGroup>
{/snippet}

<UpdateHost>
  {#if hash === '#tools' || hash === '#api'}
    <AppShell
      {rail}
      backToToolbox={hash === '#api' ? '#tools' : undefined}
      settings={{ current: hash === '#api', label: 'Global Settings', href: '#api' }}
    >
      {#if hash === '#api'}
        <PageHeader
          title="Global Settings"
          description="Manage game folders, updates, your default player, API connection and performance across apps."
        />
        <GlobalSettings {library} />
      {:else}
        <PageHeader title="Tools">
          {#snippet actions()}
            <Dialog
              trigger="About"
              icon="Info"
              title="osu! Toolbox"
              description={'Version ' + version}
            >
              <p>A desktop home for tools that work with osu!stable and osu!lazer.</p>
              <Note>Local libraries stay on this device. Online features are optional.</Note>
            </Dialog>
          {/snippet}
        </PageHeader>
        <Layout kind="grid">
          <ToolCard
            title="Score Explorer"
            icon="ChartNoAxesCombined"
            description="Find near misses, compare personal bests and follow your progress across osu!stable and osu!lazer."
          >
            {#snippet actions()}
              <Button href="#score-explorer">Open Score Explorer<Icon name="ArrowRight" /></Button>
            {/snippet}
          </ToolCard>
          <ToolCard
            title="osu! Chart"
            icon="ChartLine"
            illustration="chart"
            description="Compare players over time using saved stats from osu!track across all four game modes."
          >
            {#snippet actions()}
              <Button href="#chart">Open osu! Chart<Icon name="ArrowRight" /></Button>
            {/snippet}
          </ToolCard>
          <ToolCard
            title="Mapset Verifier"
            icon="Layers"
            illustration="timing"
            description="Check saved beatmaps, inspect timing conflicts and compare difficulties across an entire mapset."
          >
            {#snippet actions()}
              <Button href="#mapset-verifier">
                Open Mapset Verifier<Icon name="ArrowRight" />
              </Button>
            {/snippet}
          </ToolCard>
          <ToolCard
            title="Beatmap Explorer"
            icon="Map"
            illustration="atlas"
            description="Explore every installed difficulty by mode and gameplay tag, including maps you haven’t played."
          >
            {#snippet actions()}
              <Button href="#beatmap-explorer">
                Open Beatmap Explorer<Icon name="ArrowRight" />
              </Button>
            {/snippet}
          </ToolCard>
          <ToolCard
            title="Replay Viewer"
            icon="CirclePlay"
            illustration="replay"
            description="Watch a replay, loop a tricky section or compare two attempts on the same beatmap."
          >
            {#snippet actions()}
              <Button href="#replay-viewer">Open Replay Viewer<Icon name="ArrowRight" /></Button>
            {/snippet}
          </ToolCard>
          <ToolCard
            title="Score Downloader"
            icon="Download"
            illustration="replay"
            description="Explore best, pinned and #1 scores. Save replays or watch them in Replay Viewer."
          >
            {#snippet actions()}<Button href="#score-downloader">
                Open Score Downloader<Icon name="ArrowRight" />
              </Button>{/snippet}
          </ToolCard>
          <ToolCard
            title="Skin Studio"
            icon="Palette"
            illustration="studio"
            description="Build a skin for stable or lazer, mix favorite elements and compare the results in motion."
          >
            {#snippet actions()}<Button href="#skin-studio">
                Open Skin Studio<Icon name="ArrowRight" />
              </Button>{/snippet}
          </ToolCard>
          <ToolCard
            title="Collection Manager"
            icon="List"
            illustration="collections"
            description="Organize local copies of stable and lazer collections. Preview maps, review changes and restore backups."
          >
            {#snippet actions()}
              <Button href="#collection-manager">
                Open Collection Manager<Icon name="ArrowRight" />
              </Button>
            {/snippet}
          </ToolCard>
          <ToolCard
            title="Medal Browser"
            icon="Trophy"
            illustration="medals"
            description="Browse medals, check earned dates and find the next challenge for your default player."
          >
            {#snippet actions()}<Button href="#medal-browser">
                Open Medal Browser<Icon name="ArrowRight" />
              </Button>{/snippet}
          </ToolCard>
          <ToolCard
            illustration="recordings"
            title="Replay Manager"
            icon="List"
            description="Find local recordings, inspect identical copies and save favorites across installations."
          >
            {#snippet actions()}
              <Button href="#replay-manager">Open Replay Manager<Icon name="ArrowRight" /></Button>
            {/snippet}
          </ToolCard>
          <ToolCard
            illustration="audit"
            title="Beatmap Auditor"
            icon="CircleCheck"
            description="Check indexed beatmaps for missing files, changed revisions and matching copies across installations."
          >
            {#snippet actions()}<Button href="#beatmap-auditor">
                Open Beatmap Auditor<Icon name="ArrowRight" />
              </Button>{/snippet}
          </ToolCard>
        </Layout>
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
