<script lang="ts">
  import { Layout, MediaControl } from '@osu-toolbox/ui';
  import { WindowControls, PlaybackLevels } from '@osu-toolbox/module-replay-viewer/studio';
  import type { Studio } from './studio.svelte';
  let { s }: { s: Studio } = $props();
</script>

<Layout kind="compact">
  <Layout kind="duo">
    <PlaybackLevels p={s.p} />
  </Layout>
  {#if s.links.comparing && s.p.reference}
    <Layout kind="duo">
      <MediaControl label="Current skin volume" bind:value={s.links.main} />
      <MediaControl label="Skin 2 volume" bind:value={s.links.other} />
    </Layout>
  {/if}
  <WindowControls links={s.links} installed={s.installed} />
</Layout>
