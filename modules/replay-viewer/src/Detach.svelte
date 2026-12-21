<script lang="ts">
  import { Button, Icon } from '@osu-toolbox/ui';
  import { titles, type Panel, type Panels } from './panels.svelte';
  let { panels, name }: { panels: Panels; name: Panel } = $props();
  const label = $derived('Pop out ' + titles[name].toLowerCase());
</script>

{#if panels.links.viewer.popout}
  <Button
    variant="ghost"
    size="icon-sm"
    aria-label={label}
    title={label}
    onclick={() => panels.detach(name)}
  >
    <Icon name="ArrowUpRight" />
  </Button>
{/if}
