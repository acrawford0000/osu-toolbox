<script lang="ts">
  import { Layout, MediaControl } from '@osu-toolbox/ui';
  import { WindowControls } from '@osu-toolbox/module-replay-viewer/studio';
  import type { Studio } from './studio.svelte';
  let { s }: { s: Studio } = $props();
</script>

<Layout kind="compact">
  <Layout kind="duo">
    <MediaControl label="Music" bind:value={s.p.music} />
    <MediaControl label="Hitsounds" bind:value={s.p.effects} />
  </Layout>
  {#if s.links.comparing && s.p.reference}
    <Layout kind="duo">
      <MediaControl label="Current skin volume" bind:value={s.links.main} />
      <MediaControl label="Comparison skin volume" bind:value={s.links.other} />
    </Layout>
  {/if}
  <WindowControls links={s.links} installed={s.installed} />
</Layout>
