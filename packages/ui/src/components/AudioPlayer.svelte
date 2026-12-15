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
  import { innerHeight, innerWidth } from 'svelte/reactivity/window';
  import { Button } from './ui/button';
  import Icon from './Icon.svelte';
  import { playback } from './playback.svelte';

  let { onplace }: { onplace?: (floating: boolean) => void } = $props();
  const id = $props.id();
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

<section
  aria-label="Music player"
  bind:offsetWidth={width}
  bind:offsetHeight={height}
  style:left={playback.floating ? left + 'px' : undefined}
  style:top={playback.floating ? top + 'px' : undefined}
  class={[
    'grid min-w-0 grid-cols-1 gap-2 rounded-xl border bg-card p-2.5 text-card-foreground',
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
  <div class="flex items-center gap-2 text-xs" aria-live="polite" aria-atomic="true">
    <span class="shrink-0 text-primary"><Icon name="Music" /></span>
    <div class="grid min-w-0 gap-0.5">
      <strong class="truncate font-semibold" title={playback.track?.title}>
        {playback.track?.title || 'Your soundtrack'}
      </strong>
      <span class="truncate text-muted-foreground" title={playback.track?.artist}>
        {playback.loading ? 'Loading audio…' : playback.track?.artist || 'Choose a song to play'}
      </span>
    </div>
  </div>
  <div class="flex flex-wrap items-center gap-0.5">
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
    <span class="mx-auto text-xs text-muted-foreground tabular-nums">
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
      disabled={!playback.track}
      aria-label={playback.floating ? 'Dock music player' : 'Float music player'}
      title={playback.floating ? 'Dock music player' : 'Float music player'}
      onclick={place}
    >
      <Icon name={playback.floating ? 'PanelLeftOpen' : 'ArrowUpRight'} />
    </Button>
  </div>
  <div id={id + '-controls'} hidden={!playback.expanded} class="grid gap-1 text-xs tabular-nums">
    <label class="grid gap-0.5">
      <span class="flex justify-between gap-1">
        Song position <span class="text-muted-foreground">
          {time(playback.position)} / {time(playback.duration)}
        </span>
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
    </label>
    <label class="grid gap-0.5">
      <span class="flex justify-between">
        Volume <span class="text-muted-foreground">{Math.round(playback.volume * 100)}%</span>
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
    </label>
  </div>
  {#if playback.problem}
    <p role="status" class="text-xs text-destructive">{playback.problem}</p>
  {/if}
</section>
