<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Badge, Button, Icon, LabelValue, Layout, MediaCard, MediaCover } from '@osu-toolbox/ui';
  import type { Manager, Recording } from './desktop';
  import { artwork } from './artwork.svelte';
  import { accuracy, title } from './library';

  let {
    row,
    manager,
    selected,
    inspect,
    mark,
    index,
  }: {
    row: Recording;
    manager: Manager;
    selected: boolean;
    mark: Snippet<[Recording]>;
    inspect: (row: Recording) => void;
    index: number;
  } = $props();

  const play = $derived(row.attempt);
  const src = artwork(
    () => manager.cover,
    () => play.hash,
  );
</script>

<MediaCard
  id={'replay-row-' + index}
  label={'Inspect ' + title(row) + ' by ' + play.player + ' ' + play.date}
  {selected}
  compact
  onclick={() => inspect(row)}
>
  <MediaCover
    src={src()}
    heading={title(row)}
    byline={play.artist || 'Unknown artist'}
    detail={play.difficulty}
    tag={play.modsDisplay || 'NM'}
    size="compact"
  />
  <Layout kind="summary">
    <Layout kind="split">
      <LabelValue truncate title={play.player}>{play.player || 'Unknown player'}</LabelValue>
      <LabelValue size="large">{accuracy(play.accuracy)}</LabelValue>
    </Layout>
    <Layout kind="split">
      <LabelValue size="tiny" tone="muted">
        {play.date.slice(0, 16).replace('T', ' ') || 'Unknown date'}
      </LabelValue>
      <LabelValue size="tiny" tone="muted">{play.combo}×</LabelValue>
    </Layout>
  </Layout>
  {#snippet footer()}
    {@render mark(row)}
    <Layout kind="row">
      {#if row.favorite}<LabelValue tone="accent" size="tiny">
          <Icon name="Star" size={14} /> Favorite
        </LabelValue>{/if}
      {#if row.mapAvailable === false}<Badge variant="warning">Missing beatmap</Badge>
      {:else if row.mapAvailable === null}<Badge>Unchecked</Badge>{/if}
      {#if row.copies.length > 1 || row.mapAvailable}
        <Badge>{row.copies.length === 1 ? '1 copy' : row.copies.length + ' copies'}</Badge>
      {/if}
    </Layout>
    <Button
      size="sm"
      variant={selected ? 'outline' : 'secondary'}
      aria-label={'Recording details for ' + title(row) + ' ' + play.date}
      aria-haspopup="dialog"
      onclick={() => inspect(row)}
    >
      {#if selected}<Icon name="Check" size={14} />{/if}Inspect
    </Button>
  {/snippet}
</MediaCard>
