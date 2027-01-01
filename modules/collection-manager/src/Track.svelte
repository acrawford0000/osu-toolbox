<script lang="ts">
  import { MediaRow, Button, LabelValue, Icon, Note, playback, songTitle } from '@osu-toolbox/ui';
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
    actions: extras,
    media,
    preview,
    disabled = false,
    activate,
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
    media?: { id: string; label: string; result?: boolean };
    preview?: (revision: string) => void;
    disabled?: boolean;
    activate?: () => void;
    detail?: string;
    ready?: boolean;
  } = $props();
  let error = $state('');
  const playing = $derived(playback.playing && playback.track?.id === hash);
  async function play(song: Difficulty) {
    activate?.();
    error = '';
    try {
      if (playback.track?.id === song.revision) await playback.toggle();
      else if (
        !(await playback.playSong({
          id: song.revision,
          title: song.title,
          artist: song.artist,
          titleReading: song.titleReading,
          titleRomanized: song.titleRomanized,
        }))
      )
        error = 'Audio unavailable. Refresh game folders and try again.';
    } catch (e) {
      error = String(e);
    }
  }
  let src = $state<string>();
  const title = $derived(
    map?.title ? songTitle(map) : !ready ? 'Unresolved entry' : 'Missing difficulty',
  );
  const mediaLabel = $derived(
    media?.result || !map ? media?.label : 'Entry ' + pos + ' · ' + title + ' · ' + map.difficulty,
  );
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
  compact
>
  {#snippet actions()}
    {#if !media?.result}{@render extras?.()}{/if}
    {#if media && map}
      {@const label = playing ? 'Pause song' : 'Play song'}
      <Button
        id={'play-' + media.id}
        size={media.result ? 'sm' : 'icon-sm'}
        variant={media.result ? 'outline' : 'ghost'}
        title={map.hasAudio ? label : 'Audio unavailable'}
        aria-label={label + ' · ' + mediaLabel}
        disabled={disabled || !map.hasAudio}
        onclick={() => map && play(map)}
      >
        <Icon name={playing ? 'Pause' : 'Play'} />{#if media.result}{label}{/if}
      </Button>
      <Button
        id={'preview-' + media.id}
        size={media.result ? 'sm' : 'icon-sm'}
        variant={media.result ? 'outline' : 'ghost'}
        title="Preview map"
        aria-label={'Preview map · ' + mediaLabel}
        disabled={disabled || !preview}
        onclick={() => {
          activate?.();
          preview?.(hash);
        }}
      >
        <Icon name="Eye" />{#if media.result}Preview map{/if}
      </Button>
    {/if}
    {#if media?.result}{@render extras?.()}{/if}
  {/snippet}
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
{#if error}<Note live>{error}</Note>{/if}
