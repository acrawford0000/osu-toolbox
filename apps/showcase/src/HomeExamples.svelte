<script lang="ts">
  import {
    AppCarousel,
    HomeCards,
    SearchField,
    Select,
    defaultShortcuts,
    type HomeApp,
  } from '@osu-toolbox/ui';
  const apps: HomeApp[] = [
    {
      id: 'score-explorer',
      illustration: 'scores',
      icon: 'ChartNoAxesCombined',
      href: '#components',
      title: 'Score Explorer',
      description: 'Review your best plays.',
      caption: 'Browse scores',
      group: 'Track progress',
    },
    {
      id: 'replay-viewer',
      illustration: 'replay',
      icon: 'CirclePlay',
      href: '#patterns',
      title: 'Replay Viewer',
      description: 'Compare two attempts.',
      caption: 'Watch replays',
      group: 'Review plays',
    },
    {
      id: 'skin-studio',
      illustration: 'studio',
      icon: 'Palette',
      href: '#tokens',
      title: 'Skin Studio',
      description: 'Preview your skin.',
      caption: 'Mix elements',
      group: 'Create',
    },
    {
      id: 'mapset-verifier',
      illustration: 'timing',
      icon: 'Layers',
      href: '#components',
      title: 'Mapset Verifier',
      description: 'Inspect timing conflicts.',
      caption: 'Check a mapset',
      group: 'Explore maps',
    },
    {
      id: 'playstyle-analyzer',
      illustration: 'skills',
      icon: 'Crosshair',
      href: '#components',
      title: 'Playstyle Analyzer',
      description: 'Review skills and aim.',
      caption: 'Explore your playstyle',
      group: 'Track progress',
    },
    {
      id: 'score-downloader',
      illustration: 'download',
      icon: 'Download',
      href: '#history',
      title: 'Score Downloader',
      description: 'Save replays from online scores.',
      caption: 'Download scores',
      group: 'Review plays',
    },
    {
      id: 'lyric-storyboard',
      illustration: 'lyrics',
      icon: 'TextCursorInput',
      href: '#patterns',
      title: 'Lyrics to Storyboard Generator',
      description: 'Time and preview lines.',
      caption: 'Create a lyric storyboard',
      group: 'Create',
    },
    {
      id: 'tournament-client',
      illustration: 'tournament',
      icon: 'Trophy',
      href: '#components',
      title: 'Tournament Client',
      description: 'Keep score and share the result.',
      caption: 'Run a match',
      group: 'Create',
    },
  ];
  let query = $state('');
  let shortcuts = $state(defaultShortcuts.slice());
  let favorites = $state(defaultShortcuts.slice());
  let layout = $state('cards');
</script>

<Select
  label="Launcher example"
  options={[
    { value: 'carousel', label: 'Carousel' },
    { value: 'groups', label: 'Grouped cards' },
    { value: 'cards', label: 'Compact cards' },
    { value: 'shortcuts', label: 'Shortcuts' },
  ]}
  bind:value={layout}
/>
{#if layout === 'carousel'}
  <AppCarousel {apps} bind:query {favorites} onfavorites={(ids) => (favorites = ids)} />
{:else}
  <HomeCards
    {apps}
    layout={layout === 'groups' || layout === 'shortcuts' ? layout : 'cards'}
    {query}
    {shortcuts}
    onshortcuts={(ids) => (shortcuts = ids)}
    onclear={() => (query = '')}
  >
    {#snippet search()}<SearchField label="Search launcher example" bind:value={query} />{/snippet}
  </HomeCards>
{/if}
