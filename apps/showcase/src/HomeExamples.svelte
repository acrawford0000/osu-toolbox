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
