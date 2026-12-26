<script lang="ts">
  import { Button, Icon, LabelValue, Layout, MediaCover, Note, Pager } from '@osu-toolbox/ui';
  import { artwork } from './artwork.svelte';
  import type { Manager, Recording } from './desktop';
  import { accuracy, modes, sourceLabel, title } from './library';

  let {
    row,
    copy,
    cards,
    choose,
    manager,
    favorite,
    saving,
    open,
    opening,
    error,
  }: {
    row: Recording;
    cards: boolean;
    copy: string;
    choose: (id: string) => void;
    manager: Manager;
    favorite: () => void;
    saving: boolean;
    open: () => void;
    opening: boolean;
    error: string;
  } = $props();

  const play = $derived(row.attempt);
  const chosen = $derived(row.copies.find((item) => item.id === copy));
  const copySize = 8;
  let offset = $state<number>();
  const copyPage = $derived(
    Math.max(
      0,
      Math.min(
        offset ?? Math.floor(row.copies.findIndex((item) => item.id === copy) / copySize),
        Math.ceil(row.copies.length / copySize) - 1,
      ),
    ),
  );
  const start = $derived(copyPage * copySize);
  const src = artwork(
    () => manager.cover,
    () => play.hash,
  );
</script>

{#snippet mapSummary()}
  <Layout kind="tight">
    <MediaCover
      size="compact"
      src={src()}
      heading={title(row)}
      byline={play.artist || 'Unknown artist'}
      detail={play.difficulty}
      tag={modes[play.mode]}
    />
    <LabelValue size="small">
      {play.player || 'Unknown player'} · {play.modsDisplay || 'NM'} · {accuracy(play.accuracy)} · {play.combo}×
    </LabelValue>
    <LabelValue size="tiny" tone="muted">
      {play.date ? play.date.replace('T', ' ').replace(/(\.\d+)?Z$/, ' UTC') : 'Unknown date'}
    </LabelValue>
  </Layout>
{/snippet}

<Layout kind={cards ? 'stack' : 'details'}>
  {#if cards}{@render mapSummary()}{/if}
  <Layout kind="tight">
    <Layout kind="between">
      <strong>
        {row.copies.length === 1 ? '1 location' : row.copies.length + ' identical copies'}
      </strong>
      {#if row.copies.length > 1}
        <Layout kind="line">
          <Icon name="Check" size={14} /><LabelValue tone="positive" size="small">
            Verified
          </LabelValue>
        </Layout>
      {/if}
    </Layout>
    {#if row.copies.length > copySize}
      <Pager
        page={copyPage}
        size={copySize}
        total={row.copies.length}
        noun="copies"
        change={async (index) => {
          offset = index;
        }}
      />
    {/if}
    {#each row.copies.slice(start, start + copySize) as item, i (item.id)}
      {@const label = sourceLabel(item)}
      {@const repeated = row.copies.some(
        (other) => other.id !== item.id && sourceLabel(other) === label,
      )}
      <Button
        variant="row"
        aria-pressed={copy === item.id}
        disabled={opening || saving}
        onclick={() => choose(item.id)}
      >
        <Icon name={copy === item.id ? 'CircleDot' : 'CircleDashed'} />
        {label}{#if repeated}
          · Copy {start + i + 1}{item.filename ? ' · ' + item.filename : ''}{/if}
      </Button>
    {/each}
    {#if chosen?.filename}<LabelValue size="tiny" tone="muted">{chosen.filename}</LabelValue>{/if}
  </Layout>
  {#if !cards}{@render mapSummary()}{/if}

  <Layout>
    <LabelValue size="small" tone={row.mapAvailable ? 'positive' : 'normal'}>
      {row.mapAvailable === null
        ? 'Replay Viewer will check the beatmap.'
        : row.mapAvailable
          ? 'Exact beatmap found' + (row.mapInstallation ? ' · ' + row.mapInstallation : '')
          : 'Choose a matching .osu or .osz in Replay Viewer.'}
    </LabelValue>
    <Button
      id="replay-favorite"
      variant="outline"
      aria-pressed={row.favorite}
      disabled={saving}
      onclick={favorite}
    >
      <Icon name="Star" />{row.favorite ? 'Unfavorite' : 'Favorite'}
    </Button>
    <Button disabled={!chosen || opening || saving} onclick={open} id="replay-preview">
      <Icon name={row.mapAvailable === false ? 'FolderOpen' : 'Play'} />
      {opening
        ? 'Checking copy…'
        : row.mapAvailable === false
          ? 'Locate beatmap'
          : 'Open in Replay Viewer'}
    </Button>
    {#if !chosen}
      <Note live>Choose an available copy to open this replay.</Note>
    {/if}
    {#if error}
      <p role="alert">{error}</p>
    {/if}
  </Layout>
</Layout>
