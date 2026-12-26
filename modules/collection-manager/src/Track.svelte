<script lang="ts">
  import { MediaRow, Button, LabelValue } from '@osu-toolbox/ui';
  import type { Snippet } from 'svelte';
  import type { Manager, Difficulty } from './desktop';
  import { short } from './draft.svelte';
  let {
    api,
    map,
    hash,
    pos,
    selected = false,
    select,
    actions,
    detail = '',
    ready = true,
  }: {
    api: Manager;
    map?: Difficulty;
    hash: string;
    pos: number;
    selected?: boolean;
    select?: () => void;
    actions?: Snippet;
    detail?: string;
    ready?: boolean;
  } = $props();
  let src = $state<string>();
  const title = $derived(map?.title || (!ready ? 'Unresolved entry' : 'Missing difficulty'));
  $effect(() => {
    const id = hash;
    let url: string | undefined,
      live = true;
    if (map?.hasBackground)
      void api
        .cover(id)
        .then((data) => {
          if (live && data.byteLength) {
            url = URL.createObjectURL(new Blob([data]));
            src = url;
          }
        })
        .catch(() => {});
    return () => {
      live = false;
      if (url) URL.revokeObjectURL(url);
      src = undefined;
    };
  });
</script>

<MediaRow
  heading={title}
  byline={map
    ? [map.artist, map.difficulty, detail].filter(Boolean).join(' · ')
    : 'MD5 ' + short(hash)}
  {src}
  {selected}
  {actions}
>
  {#snippet leading()}
    {#if select}
      <Button
        size="icon-sm"
        variant={selected ? 'secondary' : 'ghost'}
        aria-pressed={selected}
        aria-label={'Select ' + pos + ' · ' + title}
        title={'Select entry ' + pos}
        id={'entry-' + pos}
        onclick={select}
      >
        {pos}
      </Button>
    {:else}<LabelValue tone="muted">{pos}</LabelValue>{/if}
  {/snippet}
</MediaRow>
