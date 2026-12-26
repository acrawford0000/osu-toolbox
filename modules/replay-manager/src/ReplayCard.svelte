<script lang="ts">
  import { Badge, Button, Icon, LabelValue, MediaRow } from '@osu-toolbox/ui';
  import type { Manager, Recording } from './desktop';
  import { artwork } from './artwork.svelte';
  import { accuracy, title } from './library';

  let {
    row,
    manager,
    selected,
    inspect,
    index,
  }: {
    row: Recording;
    manager: Manager;
    selected: boolean;
    inspect: (row: Recording) => void;
    index: number;
  } = $props();

  const play = $derived(row.attempt);
  const src = artwork(
    () => manager.cover,
    () => play.hash,
  );
</script>

<MediaRow
  {selected}
  src={src()}
  heading={title(row) + (play.difficulty ? ' [' + play.difficulty + ']' : '')}
  byline={[
    play.player || 'Unknown player',
    play.date.slice(0, 16).replace('T', ' ') || 'Unknown date',
    play.modsDisplay || 'NM',
  ].join(' · ')}
  tag={row.favorite ? 'Favorite' : undefined}
>
  {#snippet metrics()}
    {#if row.copies.length > 1}<Badge>{row.copies.length} copies</Badge>{/if}
    {#if row.mapAvailable === false}<Badge variant="warning">Missing beatmap</Badge>{/if}
    <LabelValue size="small"><strong>{accuracy(play.accuracy)}</strong></LabelValue>
  {/snippet}
  {#snippet actions()}
    <Button
      id={'replay-row-' + index}
      size="sm"
      variant={selected ? 'outline' : 'secondary'}
      aria-label={(selected ? 'Hide ' : 'Inspect ') +
        title(row) +
        ' by ' +
        play.player +
        ' ' +
        play.date}
      aria-expanded={selected}
      aria-controls={selected ? 'replay-details' : undefined}
      onclick={() => inspect(row)}
    >
      {#if selected}<Icon name="Check" size={14} />Hide{:else}Inspect{/if}
    </Button>
  {/snippet}
</MediaRow>
