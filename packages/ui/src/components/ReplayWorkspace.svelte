<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';
  import RangeValue from './RangeValue.svelte';
  import { Button } from './ui/button';
  import { onMount } from 'svelte';
  type Lane = {
    channel: number;
    label: string;
    slot: string;
    color: string;
    segments: { start: number; end: number }[];
  };
  import { groupMarkers, type ReplayMarker as Marker } from './replay-markers';
  let {
    canvas = $bindable(),
    side,
    controls,
    timelineAction,
    inputStrip,
    timelineOnly = false,
    hideTimeline = false,
    hideSide = false,
    overlay,
    fullActions,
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
    compact = $bindable(false),
  }: {
    canvas?: HTMLCanvasElement;
    side?: Snippet;
    controls: Snippet;
    timelineAction?: Snippet;
    inputStrip?: Snippet;
    hideTimeline?: boolean;
    hideSide?: boolean;
    timelineOnly?: boolean;
    overlay?: Snippet;
    fullActions?: Snippet;
    background?: string;
    dim?: number;
    skinHud?: boolean;
    mode?: 'study' | 'theater' | 'compare';
    playing?: boolean;
    position?: number;
    duration?: number;
    markers?: Marker[];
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
    compact?: boolean;
  } = $props();
  let outer: HTMLDivElement;
  let full = $state(false);
  let dragging = false;
  let progress = $derived((100 * position) / Math.max(1, duration));
  // Keep both recordings against one input label, even when a mode has
  // asymmetric controls or one side is idle during the visible interval.
  const groups = $derived.by(() => {
    const rows = new Map<number, Lane[]>();
    for (const lane of lanes) {
      const row = rows.get(lane.channel);
      if (row) row.push(lane);
      else rows.set(lane.channel, [lane]);
    }
    return Array.from(rows).sort(([a], [b]) => a - b);
  });
  const slots = $derived(Array.from(new Map(lanes.map((l) => [l.slot, l.color]))));
  let railWidth = $state(0);
  let lastJump = $state.raw<{ index: number; markers: Marker[] }>();
  const hasBreaks = $derived(markers.some((marker) => marker.kind === 'break'));
  const visible = $derived(groupMarkers(markers, duration, railWidth));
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
  class={['replay-workspace', hideTimeline && 'roomy', full && 'fullscreen', skinHud && 'skin-hud']}
>
  {#if !timelineOnly}<div class="workspace-row">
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
              {@const marker = markers[selected]!}
              {@const distance = Math.round(marker.time - position)}
              <div class="hud text-center">
                Estimated {marker.name.toLowerCase()}
                {distance >= 0 ? 'in ' + distance + ' ms' : -distance + ' ms ago'}
              </div>
            {/if}
            <div class="hud pointer-events-auto">
              {#if full && fullActions}{@render fullActions()}{/if}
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
      {#if side && !hideSide && mode !== 'theater' && !full}<aside
          aria-label={mode === 'study' ? 'Replay inspector' : 'Replay comparison'}
        >
          {@render side()}
        </aside>{/if}
    </div>
  {/if}
  {#if !full}{@render inputStrip?.()}{/if}
  {#if !hideTimeline}
    <section aria-label="Replay timeline" class={['tape', { compact }]}>
      {#if mode !== 'theater' && !full && !compact}
        <div
          class="flex flex-wrap justify-between items-center gap-2 text-xs text-muted-foreground"
        >
          <div class="flex flex-wrap items-center gap-3">
            <strong class="text-foreground text-sm">Replay timeline</strong>{summary}
          </div>
          <span class="flex items-center gap-2">
            {waveform ? 'Waveform' : 'Object density'} · {format(duration - position)} remaining
            {@render timelineAction?.()}
          </span>
        </div>
      {/if}
      <div class="flex items-center gap-3">
        <Button
          variant="ghost"
          size="icon-sm"
          aria-expanded={!compact}
          aria-label={compact ? 'Expand timeline' : 'Collapse timeline'}
          title={compact ? 'Expand timeline' : 'Collapse timeline'}
          onclick={() => (compact = !compact)}
        >
          <Icon name={compact ? 'ChevronDown' : 'ChevronUp'} />
        </Button>
        {#if compact || mode === 'theater' || full}{@render timelineAction?.()}{/if}
        <div class="min-w-0 flex-1">
          <div
            bind:clientWidth={railWidth}
            class={['relative seek-wrapper', { marked: visible.length > 0, breaks: hasBreaks }]}
          >
            {#if compact}
              <div class="rail">
                <div class="h-full rounded-full bg-primary" style:width={progress + '%'}></div>
              </div>
            {:else}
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
            {/if}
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
            {#each visible as group (group[0])}
              {@const first = group[0]!}
              {@const active = group.indexOf(selected)}
              {@const current = active >= 0}
              {@const next =
                current &&
                active < group.length - 1 &&
                lastJump?.markers === markers &&
                lastJump.index === selected
                  ? group[active + 1]!
                  : first}
              {@const marker = markers[next]!}
              {@const isBreak = marker.kind === 'break'}
              {@const hint =
                'Estimated ' +
                marker.name.toLowerCase() +
                ' at ' +
                format(marker.time) +
                (group.length > 1
                  ? ' · Click to cycle through ' + group.length + (isBreak ? ' breaks' : ' misses')
                  : '')}
              <Button
                variant="secondary"
                size="icon-sm"
                class={[
                  'absolute size-4.5 -translate-x-1/2 border rounded-sm bg-card aria-pressed:text-background',
                  isBreak
                    ? 'top-0 border-warning text-warning aria-pressed:bg-warning'
                    : [
                        'bottom-0 border-destructive text-destructive aria-pressed:bg-destructive',
                        !compact && 'translate-y-1/3',
                      ],
                ]}
                style={'left:' + (markers[first]!.time / duration) * 100 + '%'}
                aria-pressed={current}
                tabindex={current ? 0 : -1}
                aria-label={hint}
                title={hint}
                onclick={() => {
                  const index = next;
                  lastJump = { index, markers };
                  jump(index);
                }}
              >
                <Icon name={isBreak ? 'TriangleAlert' : 'X'} size={14} />
                {#if group.length > 1}<span
                    aria-hidden="true"
                    class={[
                      'absolute -top-0.5 -right-0.5 size-1.5 rounded-full ring-1 ring-card',
                      isBreak ? 'bg-warning' : 'bg-destructive',
                    ]}
                  ></span>{/if}
              </Button>
            {/each}
          </div>
          {#if !compact}<div class="mt-2 flex justify-between text-[11px] text-muted-foreground">
              {#each [0, 1, 2, 3, 4, 5, 6] as tick (tick)}<span>
                  {format((tick * duration) / 6, duration < 6000)}
                </span>{/each}
            </div>{/if}
        </div>
      </div>
      {#if lanes.length && !full}
        <div class="lane-grid border-t pt-2" role="group" aria-label="Inputs · 4 seconds">
          <div class="flex flex-wrap items-center gap-x-2 text-muted-foreground">
            <span>Inputs · 4s</span>
            {#each slots as [slot, color] (slot)}
              <span class="inline-flex items-center gap-1 text-foreground">
                <i class="size-2 rounded-sm" style:background={color}></i>{slot}
              </span>
            {/each}
          </div>
          <div class="flex justify-between text-muted-foreground">
            <span>{format(position - 2000)}</span><strong class="text-primary">
              {format(position)}
            </strong><span>{format(position + 2000)}</span>
          </div>
          {#each groups as [channel, tracks] (channel)}
            {@const label = [...new Set(tracks.map((t) => t.label))].join(' / ')}
            <span class="truncate">{label}</span>
            <div class="lane" role="group" aria-label={label}>
              {#each tracks as lane (lane.slot)}
                <div class="track" role="group" aria-label={lane.slot + ' · ' + lane.label}>
                  {#each lane.segments as bar (bar.start)}<i
                      style:background={lane.color}
                      style:left={bar.start + '%'}
                      style:width={bar.end - bar.start + '%'}
                    ></i>{/each}
                </div>
              {/each}
            </div>
          {/each}
        </div>
      {/if}
      <div class="flex flex-wrap items-center justify-between gap-x-2 gap-y-1">
        {@render controls()}
        <div class="flex items-center gap-2">
          <Icon name="Volume2" /><input
            type="range"
            min="0"
            max="1"
            step="0.01"
            aria-label="Replay volume"
            bind:value={volume}
            class="w-16 accent-primary"
          />
          <RangeValue label="Replay volume" value={volume} set={(n) => (volume = n)} />
        </div>
      </div>
    </section>
  {/if}
</div>

<style>
  .replay-workspace {
    display: flex;
    flex-direction: column;
    min-width: 0;
    gap: 1rem;
    font-variant-numeric: tabular-nums;
  }
  .workspace-row {
    flex: 1 0 19rem;
    display: flex;
    gap: 1rem;
    min-height: 19rem;
  }
  /* Use the available width to size gameplay. Expanding linked windows or
     input lanes can grow the page, but cannot take height from the canvas. */
  .replay-workspace:not(.fullscreen) .workspace-row {
    flex: none;
    min-height: 0;
  }
  .replay-workspace:not(.fullscreen) .replay-stage {
    align-self: center;
    aspect-ratio: 16 / 9;
    max-width: max(32rem, calc((100dvh - 24rem) * 16 / 9));
    margin-inline: auto;
  }
  .replay-workspace.roomy:not(.fullscreen) .replay-stage {
    max-width: max(32rem, calc((100dvh - 15rem) * 16 / 9));
  }
  aside {
    contain: size;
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
    transform: translateX(-50%);
    width: max-content;
    max-width: 100%;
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
    container-type: inline-size;
    display: grid;
    flex: none;
    min-width: 0;
    gap: 0.65rem;
    background: var(--card);
    border: 1px solid var(--border);
    border-radius: 0.9rem;
    padding: 0.9rem 1.1rem;
  }
  .tape.compact {
    gap: 0.45rem;
    padding-block: 0.6rem;
  }
  .seek-wrapper {
    height: 3rem;
  }
  .compact .seek-wrapper {
    height: 2rem;
    --rail-center: 50%;
  }
  .compact .seek-wrapper.marked {
    height: 2.5rem;
    --rail-center: 0.7rem;
  }
  .compact .seek-wrapper.breaks {
    height: 3.25rem;
    --rail-center: 50%;
  }
  .rail {
    position: absolute;
    inset: var(--rail-center) 0 auto;
    height: 0.3rem;
    transform: translateY(-50%);
    background: var(--muted);
    border-radius: 1rem;
  }
  .compact .needle {
    top: var(--rail-center);
    bottom: auto;
  }
  .compact .needle:before {
    top: -0.425rem;
    width: 0.85rem;
    height: 0.85rem;
    left: -0.49rem;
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
    grid-template-columns: clamp(4.25rem, 12%, 10rem) minmax(0, 1fr);
    align-items: center;
    font-size: 0.76rem;
    gap: 0.25rem 0.5rem;
  }
  .lane {
    position: relative;
    display: flex;
    flex-direction: column;
    justify-content: center;
    min-height: 1.2rem;
    border-radius: 0.18rem;
    overflow: hidden;
    background: var(--field);
  }
  .track {
    position: relative;
    height: 0.625rem;
  }
  .lane:after {
    content: '';
    position: absolute;
    inset: 0 auto 0 50%;
    border-left: 2px solid var(--primary);
  }
  .lane i {
    position: absolute;
    top: 0;
    height: 100%;
    min-width: 1px;
    border-radius: 1px;
  }
  .fullscreen {
    position: fixed;
    inset: 0;
    height: 100dvh;
    min-height: 0;
    z-index: 50;
    background: var(--background);
    padding: 0.5rem;
    gap: 0.5rem;
    overflow: auto;
  }
  @media (max-width: 1150px), (max-height: 680px) {
    .replay-workspace:not(.fullscreen) {
      min-height: 0;
    }
    .workspace-row {
      display: contents;
    }
    .replay-workspace:not(.fullscreen) .replay-stage {
      flex: none;
      width: 100%;
      max-width: 100%;
    }
    .fullscreen .replay-stage {
      flex: 1;
      min-height: 12rem;
    }
    aside,
    [data-view='compare'] aside {
      contain: none;
      order: 3;
      width: 100%;
      max-width: none;
      max-height: none;
    }
  }
  @media (max-width: 520px) {
    .lane-grid {
      font-size: 0.625rem;
    }
    .tape {
      padding-inline: 0.75rem;
    }
  }
</style>
