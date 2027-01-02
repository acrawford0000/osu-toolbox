<script lang="ts">
  import { Button, Icon, songTitle } from '@osu-toolbox/ui';
  import type { EntryList, Row } from './draft.svelte';

  let { entries, row }: { entries: EntryList; row: Row } = $props();
  const map = $derived(entries.maps[row.hash]);
  const key = $derived(map?.setKey);
  const group = $derived(key && entries.view.sets.get(key));
  const collapsed = $derived(!!key && entries.collapsed.has(key));
</script>

{#if key && group && group[0]?.row.key === row.key}
  <Button
    size="sm"
    variant="secondary"
    aria-expanded={!collapsed}
    aria-label={(collapsed ? 'Expand ' : 'Collapse ') + (map ? songTitle(map) : '')}
    onclick={() => entries.toggle(key)}
  >
    <Icon name={collapsed ? 'ChevronRight' : 'ChevronDown'} />
    {new Set(group.map((x) => x.row.hash)).size} difficulties
  </Button>
{/if}
