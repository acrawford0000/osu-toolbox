<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';
  import { Button } from './ui/button';
  import { onMount } from 'svelte';
  type Lane = { label: string; color: string; segments: { start: number; end: number }[] };
  let {
    canvas = $bindable(),
    side,
    controls,
    overlay,
    background = '',
    dim = 0.55,
    skinHud = false,
    mode = 'study',
    playing = false,
    position = 0,
    duration = 1,
    markers = [],
    selected = -1,
    density = [],
    format,
    seek,
    scrub,
    jump,
    volume = $bindable(0.7),
    loopStart,
    loopEnd,
    looping = false,
    lanes = [],
    summary = '',
    waveform = false,
  }: {
    canvas?: HTMLCanvasElement;
    side?: Snippet;
    controls: Snippet;
    overlay?: Snippet;
    background?: string;
    dim?: number;
    skinHud?: boolean;
    mode?: 'study' | 'theater' | 'compare';
    playing?: boolean;
    position?: number;
    duration?: number;
    markers?: number[];
    selected?: number;
    density?: number[];
    format: (t: number, precise?: boolean) => string;
    seek: (t: number) => void;
    scrub: (value: boolean) => void;
    jump: (index: number) => void;
    volume?: number;
    loopStart?: number;
    loopEnd?: number;
    looping?: boolean;
    lanes?: Lane[];
    summary?: string;
    waveform?: boolean;
  } = $props();
  let outer: HTMLDivElement;
  let full = $state(false);
  let dragging = false;
  let progress = $derived((100 * position) / Math.max(1, duration));
  let visible = $derived.by(() => {
    const result: number[] = [];
    const step = Math.max(1, Math.ceil(markers.length / 80));
    for (let i = 0; i < markers.length; i += step) if (i !== selected) result.push(i);
    if (selected >= 0 && selected < markers.length) result.push(selected);
    return result;
  });
  let plot = $derived.by(() => {
    const max = Math.max(1, ...density);
    return density
      .map((n, i) => {
        const h = Math.max(1, 20 * Math.sqrt(n / max));
        return 'M' + (i * 4 + 2) + ' ' + (22 - h) + 'v' + 2 * h;
      })
      .join('');
  });
  function finish() {
    if (dragging) {
      dragging = false;
      scrub(false);
    }
  }
  onMount(() => {
    function change() {
      full = document.fullscreenElement === outer;
    }
    document.addEventListener('fullscreenchange', change);
    return () => {
      document.removeEventListener('fullscreenchange', change);
      finish();
    };
  });
  async function fullscreen() {
    if (full) {
      if (document.fullscreenElement === outer) await document.exitFullscreen();
      full = false;
    } else {
      try {
        await outer.requestFullscreen();
      } catch {
        full = true;
      }
    }
  }
</script>

<svelte:window
  onpointerup={finish}
  onpointercancel={finish}
  onblur={finish}
  onkeydown={(e) => {
    if (e.key === 'Escape' && full) void fullscreen();
  }}
/>
<div
  bind:this={outer}
  data-view={mode}
  class={['replay-workspace', full && 'fullscreen', skinHud && 'skin-hud']}
>
  <div class="workspace-row">
    <div class="replay-stage">
      {#if background}<img src={background} alt="" style:opacity={1 - dim} />{/if}
      <canvas bind:this={canvas} aria-label="Replay playfield"></canvas>
      <div
        class="absolute inset-3 flex flex-col justify-between gap-2 pointer-events-none sm:inset-4"
      >
        {#if !skinHud}<div class="flex items-start justify-between gap-2">
            <div class="hud">
              <Icon name={playing ? 'Play' : 'Pause'} size={14} />{playing ? 'Playing' : 'Paused'}
            </div>
            {@render overlay?.()}
          </div>{/if}
        <div class={skinHud ? 'flex justify-end mt-auto' : 'flex items-end justify-between'}>
          {#if !skinHud}<div class="hud">{format(position)}</div>{/if}
          {#if !skinHud && (mode === 'theater' || full) && markers[selected] !== undefined}
            {@const distance = Math.round(markers[selected]! - position)}
            <div class="hud text-center">
              Estimated miss {distance >= 0 ? 'in ' + distance + ' ms' : -distance + ' ms ago'}
            </div>
          {/if}
          <div class="hud pointer-events-auto">
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label={full ? 'Exit full screen' : 'Full screen'}
              onclick={fullscreen}
            >
              <Icon name="Maximize2" />
            </Button>
          </div>
        </div>
      </div>
    </div>
    {#if side && mode !== 'theater' && !full}<aside
        aria-label={mode === 'study' ? 'Replay inspector' : 'Replay comparison'}
      >
        {@render side()}
      </aside>{/if}
  </div>
  <section aria-label="Replay timeline" class="tape">
    {#if mode !== 'theater' && !full}
      <div class="flex flex-wrap justify-between items-center gap-2 text-xs text-muted-foreground">
        <div class="flex flex-wrap items-center gap-3">
          <strong class="text-foreground text-sm">Replay timeline</strong>{summary}
        </div>
        <span>
          {waveform ? 'Waveform' : 'Object density'} · {format(duration - position)} remaining
        </span>
      </div>
    {/if}
    <div>
      <div class="relative h-12 seek-wrapper">
        <svg
          class="absolute inset-0 h-full w-full text-muted-foreground/60"
          aria-hidden="true"
          viewBox="0 0 1200 44"
          preserveAspectRatio="none"
        >
          <defs>
            <clipPath id="played"><rect x="0" width={progress * 12} height="44" /></clipPath>
          </defs>
          <path stroke="currentColor" stroke-width="2.4" stroke-linecap="round" d={plot} />
          <path
            class="text-primary"
            stroke="currentColor"
            stroke-width="2.4"
            stroke-linecap="round"
            d={plot}
            clip-path="url(#played)"
          />
        </svg>
        {#if loopStart !== undefined}<div
            class={['absolute h-full border-l-2 border-success', looping && 'bg-success/20']}
            style:left={(loopStart / duration) * 100 + '%'}
            style:width={(((loopEnd ?? loopStart) - loopStart) / duration) * 100 + '%'}
          ></div>{/if}
        {#if loopEnd !== undefined}<div
            class="absolute h-full border-r-2 border-success"
            style:left={(loopEnd / duration) * 100 + '%'}
          ></div>{/if}
        <div class="needle" style:left={progress + '%'}></div>
        <input
          type="range"
          class="seek"
          aria-label="Replay position"
          aria-valuetext={format(position)}
          min="0"
          max={duration}
          step="1"
          value={position}
          onpointerdown={(e) => {
            if (e.button === 0) {
              dragging = true;
              scrub(true);
            }
          }}
          oninput={(e) => seek(e.currentTarget.valueAsNumber)}
          onkeydown={(e) => {
            if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
              e.preventDefault();
              seek(position + (e.key === 'ArrowLeft' ? -1 : 1) * (e.shiftKey ? 1000 : 10));
            }
          }}
        />
        {#each visible as i (i)}
          <Button
            variant="secondary"
            size="icon-sm"
            class="absolute bottom-0 size-4.5 translate-y-1/3 -translate-x-1/2 border border-destructive rounded-sm bg-card text-destructive aria-pressed:bg-destructive aria-pressed:text-background"
            style={'left:' + (markers[i]! / duration) * 100 + '%'}
            aria-pressed={i === selected}
            tabindex={i === selected ? 0 : -1}
            aria-label={'Estimated miss ' + (i + 1) + ' at ' + format(markers[i]!)}
            onclick={() => jump(i)}
          >
            <Icon name="X" size={14} />
          </Button>
        {/each}
      </div>
      <div class="mt-2 flex justify-between text-[11px] text-muted-foreground">
        {#each [0, 1, 2, 3, 4, 5, 6] as tick (tick)}<span>
            {format((tick * duration) / 6, duration < 6000)}
          </span>{/each}
      </div>
    </div>
    {#if lanes.length && !full}
      <div class="lane-grid border-t pt-2">
        <span class="text-muted-foreground">Inputs · 4 seconds</span>
        <div class="flex justify-between text-muted-foreground">
          <span>{format(position - 2000)}</span><strong class="text-primary">
            {format(position)}
          </strong><span>{format(position + 2000)}</span>
        </div>
        {#each lanes as lane (lane.label)}
          <span class="truncate">{lane.label}</span>
          <div class="lane">
            {#each lane.segments as bar (bar.start)}<i
                style:background={lane.color}
                style:left={bar.start + '%'}
                style:width={bar.end - bar.start + '%'}
              ></i>{/each}
          </div>
        {/each}
      </div>
    {/if}
    <div class="flex flex-wrap items-center justify-between gap-x-2 gap-y-1">
      {@render controls()}
      <label class="flex items-center gap-2">
        <Icon name="Volume2" /><input
          type="range"
          min="0"
          max="1"
          step="0.01"
          aria-label="Replay volume"
          bind:value={volume}
          class="w-16 accent-primary"
        />
      </label>
    </div>
  </section>
</div>

<style>
  .replay-workspace {
    display: flex;
    flex-direction: column;
    min-width: 0;
    gap: 1rem;
    height: max(39rem, calc(100dvh - 9rem));
    font-variant-numeric: tabular-nums;
  }
  .workspace-row {
    flex: 1;
    display: flex;
    gap: 1rem;
    min-height: 0;
  }
  aside {
    width: 22rem;
    max-width: 38%;
    border-radius: var(--radius-xl, 0.85rem);
    border: 1px solid var(--border);
    overflow-y: auto;
    background: var(--card);
    padding: 1.1rem;
    scrollbar-width: thin;
  }
  [data-view='compare'] aside {
    width: 25rem;
  }
  .replay-stage {
    flex: 1;
    position: relative;
    isolation: isolate;
    overflow: hidden;
    min-width: 0;
    background: radial-gradient(
      ellipse at 50% 120%,
      color-mix(in srgb, var(--primary) 25%, var(--replay-stage)),
      var(--replay-stage) 76%
    );
    border: 1px solid var(--border);
    border-radius: 0.9rem;
  }
  .replay-stage img,
  .replay-stage canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .skin-hud .replay-stage:has(img) {
    background: var(--replay-dim);
  }
  .skin-hud.fullscreen {
    padding: 0;
    gap: 0;
  }
  .skin-hud.fullscreen .replay-stage {
    border: none;
    border-radius: 0;
  }
  .skin-hud.fullscreen .tape {
    position: absolute;
    inset: auto 0 0;
    opacity: 0;
    max-height: 80%;
    overflow-y: auto;
  }
  .skin-hud.fullscreen .replay-stage .hud {
    position: absolute;
    top: 0;
    left: 50%;
    opacity: 0;
  }
  .skin-hud.fullscreen .tape:is(:hover, :focus-within),
  .skin-hud.fullscreen .replay-stage .hud:is(:hover, :has(:global(:focus-visible))) {
    opacity: 1;
  }
  .hud {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: 0.8rem;
    line-height: 1.4;
    font-weight: 600;
    background: color-mix(in srgb, var(--replay-stage) 75%, transparent);
    color: var(--replay-text);
    border: 1px solid color-mix(in srgb, var(--replay-text) 10%, transparent);
    padding: 0.4rem 0.65rem;
    border-radius: 0.6rem;
  }
  .hud:has(:global(button)) {
    padding: 0;
  }
  .tape {
    display: grid;
    min-width: 0;
    gap: 0.65rem;
    background: var(--card);
    border: 1px solid var(--border);
    border-radius: 0.9rem;
    padding: 0.9rem 1.1rem;
  }
  .seek {
    cursor: pointer;
    opacity: 0;
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
  }
  .seek-wrapper:has(.seek:focus-visible) {
    outline: 2px solid var(--ring);
    outline-offset: 3px;
  }
  .needle {
    position: absolute;
    top: 0;
    bottom: 0;
    border-left: 2px solid var(--primary);
  }
  .needle:before {
    content: '';
    position: absolute;
    background: var(--primary);
    width: 0.75rem;
    height: 0.75rem;
    left: -0.42rem;
    top: -0.15rem;
    border: 2px solid var(--card);
    border-radius: 100%;
  }
  .lane-grid {
    display: grid;
    grid-template-columns: minmax(6rem, 12%) 1fr;
    align-items: center;
    font-size: 0.76rem;
    gap: 0.25rem 0.5rem;
    max-height: 8rem;
    overflow: auto;
  }
  .lane {
    position: relative;
    height: 1.2rem;
    background: var(--field);
    border-top: 1px solid var(--border);
  }
  .lane:after {
    content: '';
    position: absolute;
    inset: 0 auto 0 50%;
    border-left: 2px solid var(--primary);
  }
  .lane i {
    position: absolute;
    top: 20%;
    height: 60%;
    border-radius: 2px;
  }
  .fullscreen {
    position: fixed;
    inset: 0;
    height: 100dvh;
    z-index: 50;
    background: var(--background);
    padding: 0.5rem;
    gap: 0.5rem;
    overflow: auto;
  }
  @media (max-width: 1150px), (max-height: 680px) {
    .replay-workspace:not(.fullscreen) {
      height: auto;
    }
    .workspace-row {
      display: contents;
    }
    .replay-stage {
      flex: none;
      height: clamp(16rem, 52vh, 44rem);
    }
    .fullscreen .replay-stage {
      flex: 1;
      min-height: 12rem;
    }
    aside,
    [data-view='compare'] aside {
      order: 3;
      width: 100%;
      max-width: none;
      max-height: none;
    }
  }
</style>
