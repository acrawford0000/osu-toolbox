<script lang="ts">
  import { Layout, MediaControl, Button } from '@osu-toolbox/ui';
  import { WindowControls } from '@osu-toolbox/module-replay-viewer/studio';
  import type { Studio } from './studio.svelte';
  let { s }: { s: Studio } = $props();
  function sound(main: number, other: number) {
    s.links.main = main;
    s.links.other = other;
  }
</script>

<Layout kind="compact">
  <Layout kind="duo">
    <MediaControl label="Music" bind:value={s.p.music} />
    <MediaControl label="Hitsounds" bind:value={s.p.effects} />
  </Layout>
  {#if s.p.reference}
    <Layout kind="row">
      <Button size="sm" variant="outline" onclick={() => sound(1, 0)}>Draft only</Button>
      <Button size="sm" variant="outline" onclick={() => sound(0, 1)}>Reference only</Button>
      <Button size="sm" variant="outline" onclick={() => sound(1, 1)}>Both skins</Button>
    </Layout>
    <Layout kind="duo">
      <MediaControl label="Draft gain" bind:value={s.links.main} />
      <MediaControl label="Reference gain" bind:value={s.links.other} />
    </Layout>
  {/if}
  <WindowControls links={s.links} installed={s.installed} />
</Layout>
