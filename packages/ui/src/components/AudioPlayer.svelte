<script lang="ts" module>
  // The host switches shells on navigation. Remember the popout position for this window.
  const origin = $state({ x: 260, y: 100 });

  function clamp(value: number, viewport: number, size: number) {
    return Math.max(8, Math.min(viewport - size - 8, value));
  }

  function time(seconds: number) {
    return Math.floor(seconds / 60) + ':' + String(Math.floor(seconds % 60)).padStart(2, '0');
  }
</script>

<script lang="ts">
  import { tick } from 'svelte';
  import RangeValue from './RangeValue.svelte';
  import { innerHeight, innerWidth } from 'svelte/reactivity/window';
  import { Button } from './ui/button';
  import Icon from './Icon.svelte';
  import Modal from './Modal.svelte';
  import MusicBrowser from './MusicBrowser.svelte';
  import { playback } from './playback.svelte';
  import { songTitle } from '../song-titles.svelte';

  let {
    onplace,
    horizontal = false,
  }: { horizontal?: boolean; onplace?: (floating: boolean) => void } = $props();
  const id = $props.id();
  let browsing = $state(false);
  let browseButton = $state<HTMLButtonElement | null>(null);
  let previousButton = $state<HTMLButtonElement | null>(null);
  let nextButton = $state<HTMLButtonElement | null>(null);
  let queue = $derived(playback.queue);
  let width = $state(288);
  let height = $state(220);
  let left = $derived(clamp(origin.x, innerWidth.current ?? 0, width));
  let top = $derived(clamp(origin.y, innerHeight.current ?? 0, height));
  let drag: { id: number; dx: number; dy: number } | undefined;

  function move(x: number, y: number) {
    origin.x = clamp(x, window.innerWidth, width);
    origin.y = clamp(y, window.innerHeight, height);
  }

  function moveByKey(event: KeyboardEvent) {
    const step = event.shiftKey ? 4 : 16;
    switch (event.key) {
      case 'ArrowLeft':
        move(left - step, top);
        break;
      case 'ArrowRight':
        move(left + step, top);
        break;
      case 'ArrowUp':
        move(left, top - step);
        break;
      case 'ArrowDown':
        move(left, top + step);
        break;
      default:
        return;
    }
    event.preventDefault();
  }

  async function place() {
    playback.floating = !playback.floating;
    if (playback.floating) playback.expanded = true;
    onplace?.(playback.floating);
    await tick();
    document.querySelector<HTMLElement>('[data-player-placement]')?.focus();
  }

  async function step(direction: 1 | -1) {
    const trigger = direction === 1 ? nextButton : previousButton;
    const focused = document.activeElement === trigger;
    await playback.advance(direction);
    await tick();
    if (!focused || !trigger?.isConnected || document.activeElement !== document.body) return;
    const other = direction === 1 ? previousButton : nextButton;
    (trigger.disabled ? other : trigger)?.focus();
  }

  async function stop() {
    playback.stop();
    await tick();
    const controls = document.querySelector<HTMLElement>('[data-player-expand]');
    const menuItem = document.querySelector<HTMLElement>('[role="dialog"] [data-rail-item]');
    const target = [controls, menuItem, document.getElementById('main')].find(
      (el) => el?.getClientRects().length,
    );
    target?.focus({ preventScroll: target.id === 'main' });
  }
</script>

{#snippet metadata()}
  <span class="shrink-0 text-primary"><Icon name="Music" /></span>
  <span id={id + '-track'} class="grid min-w-0 flex-1 gap-0.5">
    <strong class="truncate font-semibold" title={playback.track?.title}>
      {(playback.track && songTitle(playback.track)) || 'Your soundtrack'}
    </strong>
    <span
      class={[
        'truncate',
        playback.track || !playback.library ? 'text-muted-foreground' : 'text-primary',
      ]}
      title={playback.track?.artist}
    >
      {playback.loading
        ? 'Loading audio…'
        : playback.track?.artist || (playback.library ? 'Browse music' : 'Choose a song to play')}
    </span>
  </span>
  {#if playback.library}
    <span class="shrink-0 text-muted-foreground"><Icon name="Search" size={14} /></span>
  {/if}
{/snippet}

<section
  aria-label="Music player"
  bind:offsetWidth={width}
  bind:offsetHeight={height}
  style:left={playback.floating ? left + 'px' : undefined}
  style:top={playback.floating ? top + 'px' : undefined}
  class={[
    'grid min-w-0 grid-cols-1 gap-2 rounded-xl border bg-card p-2.5 text-card-foreground',
    horizontal &&
      'w-112 grid-cols-[minmax(0,1fr)_14rem] items-center gap-x-3 py-1 [&>div:nth-child(n+3)]:col-span-2',
    playback.floating &&
      'fixed z-40 max-h-[calc(100dvh-1rem)] w-72 max-w-[calc(100vw-1rem)] overflow-y-auto shadow-lg',
  ]}
>
  {#if playback.floating}
    <span class="sr-only" id={id + '-help'}>
      Drag or use the arrow keys. Hold Shift for smaller steps.
    </span>
    <Button
      variant="ghost"
      size="sm"
      aria-label="Move music player"
      aria-describedby={id + '-help'}
      title="Drag or use the arrow keys to move"
      class="touch-none cursor-grab select-none justify-start px-1 text-muted-foreground active:cursor-grabbing"
      onpointerdown={(event) => {
        if (event.button !== 0 || !event.isPrimary) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        drag = { id: event.pointerId, dx: event.clientX - left, dy: event.clientY - top };
      }}
      onpointermove={(event) => {
        if (drag?.id === event.pointerId) move(event.clientX - drag.dx, event.clientY - drag.dy);
      }}
      onlostpointercapture={() => (drag = undefined)}
      onkeydown={moveByKey}
    >
      <Icon name="GripHorizontal" />Music player
    </Button>
  {/if}
  <div class="min-w-0 text-xs" aria-live="polite" aria-atomic="true">
    {#if playback.library}
      <Button
        size="auto"
        variant="ghost"
        class="w-full min-w-0 justify-start px-0.5 text-left text-xs"
        aria-label="Browse music"
        aria-describedby={id + '-track'}
        aria-haspopup="dialog"
        title="Browse music"
        bind:ref={browseButton}
        onclick={() => (browsing = true)}
      >
        {@render metadata()}
      </Button>
    {:else}
      <div class="flex items-center gap-2">{@render metadata()}</div>
    {/if}
  </div>
  <div
    class={queue
      ? 'flex flex-wrap items-center justify-between'
      : 'flex flex-wrap items-center gap-0.5'}
  >
    {#if queue}
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label="Previous song"
        bind:ref={previousButton}
        title="Previous song"
        disabled={!playback.canPrevious || playback.loading}
        onclick={() => step(-1)}
      >
        <Icon name="SkipBack" />
      </Button>
    {/if}
    <Button
      variant="secondary"
      size="icon-sm"
      disabled={!playback.track}
      aria-label={playback.playing ? 'Pause audio' : 'Play audio'}
      title={playback.playing ? 'Pause audio' : 'Play audio'}
      onclick={() => playback.toggle()}
    >
      <Icon name={playback.playing ? 'Pause' : 'Play'} />
    </Button>
    {#if queue}
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label="Next song"
        bind:ref={nextButton}
        title="Next song"
        disabled={!playback.canNext || playback.loading}
        onclick={() => step(1)}
      >
        <Icon name="SkipForward" />
      </Button>
    {/if}
    <Button
      variant="ghost"
      size="icon-sm"
      disabled={!playback.track && !playback.loading}
      aria-label="Stop audio"
      title="Stop audio"
      onclick={stop}
    >
      <Icon name="Square" size={14} />
    </Button>
    {#if queue}
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label="Shuffle"
        title={queue.seed ? 'Return to library order' : 'Shuffle upcoming songs'}
        aria-pressed={!!queue.seed}
        disabled={queue.total < 2 || playback.loading}
        class="aria-pressed:bg-accent aria-pressed:text-primary"
        onclick={() => playback.shuffle()}
      >
        <Icon name="Shuffle" />
      </Button>
      <div class="flex w-full items-center gap-1 text-xs text-muted-foreground">
        <span class="min-w-0 flex-1 truncate" title={queue.label}>{queue.label}</span>
        <span class="tabular-nums">{queue.index + 1} of {queue.total.toLocaleString()}</span>
      </div>
    {/if}
    <span class={['text-xs text-muted-foreground tabular-nums', queue ? 'mr-auto' : 'mx-auto']}>
      {time(playback.position)}
    </span>
    <Button
      data-player-expand=""
      variant="ghost"
      size="icon-sm"
      aria-label={playback.expanded ? 'Collapse music controls' : 'Expand music controls'}
      title={playback.expanded ? 'Collapse music controls' : 'Expand music controls'}
      aria-expanded={playback.expanded}
      aria-controls={id + '-controls'}
      onclick={() => (playback.expanded = !playback.expanded)}
    >
      <Icon name={playback.expanded ? 'ChevronDown' : 'ChevronUp'} />
    </Button>
    <Button
      data-player-placement=""
      variant="ghost"
      size="icon-sm"
      disabled={!playback.track && !playback.library}
      aria-label={playback.floating ? 'Dock music player' : 'Float music player'}
      title={playback.floating ? 'Dock music player' : 'Float music player'}
      onclick={place}
    >
      <Icon name={playback.floating ? 'PanelLeftOpen' : 'ArrowUpRight'} />
    </Button>
  </div>
  <div id={id + '-controls'} hidden={!playback.expanded} class="grid gap-1 text-xs tabular-nums">
    <div class="grid gap-0.5">
      <span class="flex items-center justify-between gap-1">
        <RangeValue
          label="Song position"
          unit="seconds"
          value={playback.position * 1000}
          max={playback.duration * 1000}
          step={1000}
          disabled={!playback.duration}
          set={(n) => playback.seek(n / 1000)}
        />
        <span class="text-muted-foreground">/ {time(playback.duration)}</span>
      </span>
      <input
        aria-label="Song position"
        aria-valuetext={time(playback.position) + ' of ' + time(playback.duration)}
        class="h-6 min-w-0 w-full accent-primary cursor-pointer disabled:cursor-default"
        type="range"
        min="0"
        max={playback.duration || 1}
        step="0.1"
        disabled={!playback.duration}
        value={playback.position}
        oninput={(e) => playback.seek(e.currentTarget.valueAsNumber)}
      />
    </div>
    <div class="grid gap-0.5">
      <span class="flex items-center justify-between">
        Volume <RangeValue
          label="Music volume"
          value={playback.volume}
          set={(n) => playback.setVolume(n)}
        />
      </span>
      <input
        aria-label="Music volume"
        aria-valuetext={Math.round(playback.volume * 100) + '%'}
        class="h-6 min-w-0 w-full accent-primary cursor-pointer"
        type="range"
        min="0"
        max="1"
        step="0.01"
        value={playback.volume}
        oninput={(e) => playback.setVolume(e.currentTarget.valueAsNumber)}
      />
    </div>
  </div>
  {#if playback.problem}
    <p role="status" class="text-xs text-destructive">{playback.problem}</p>
  {:else if playback.notice}
    <p role="status" class="text-xs text-muted-foreground">{playback.notice}</p>
  {/if}
</section>

{#if playback.library}
  <Modal
    title="Music library"
    description="Find songs in your osu! installations. Play one song or a whole collection."
    bind:open={browsing}
    returnFocus={() => browseButton}
  >
    {#if browsing}
      <MusicBrowser library={playback.library} done={() => (browsing = false)} />
    {/if}
  </Modal>
{/if}
