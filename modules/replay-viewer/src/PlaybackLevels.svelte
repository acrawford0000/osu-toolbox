<script lang="ts">
  import { MediaControl } from '@osu-toolbox/ui';
  import type { Player } from './player.svelte';
  let { p }: { p: Player } = $props();
</script>

<MediaControl label="Music" bind:value={p.music} />
<MediaControl label="Hitsounds" bind:value={p.effects} />
