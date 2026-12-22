<script lang="ts">
  import { Select } from '@osu-toolbox/ui';
  import type { Player } from './player.svelte';
  let { p, compact = false }: { p: Pick<Player, 'quality'>; compact?: boolean } = $props();
</script>

<Select
  {compact}
  label="Render quality"
  options={[
    { value: '1', label: '100% · Full quality' },
    { value: '0.75', label: '75% · Balanced' },
    { value: '0.5', label: '50% · Performance' },
  ]}
  bind:value={() => String(p.quality), (value) => (p.quality = Number(value))}
/>
