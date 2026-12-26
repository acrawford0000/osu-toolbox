<script lang="ts">
  import { devicePixelRatio } from 'svelte/reactivity/window';
  import { onDestroy } from 'svelte';
  import { dotLayer } from './atlas/gpu';
  import { startDraw, finishDraw } from '../meters';
  import { Button } from './ui/button';
  import Icon from './Icon.svelte';
  import Select from './Select.svelte';
  import {
    clamp,
    fit,
    frame,
    maxZoom,
    position,
    scene,
    type AtlasCamera,
    type AtlasData,
  } from './atlas/view';
  import { gestures } from './atlas/gesture';
  import { painter, labelCandidates } from './atlas/paint';

  let {
    label,
    noun = 'play',
    loadLabels,
    data,
    matches,
    selected = -1,
    caption,
    selectionDescription,
    related,
    camera = $bindable(),
    onselect,
    onopen,
  }: {
    label: string;
    noun?: string;
    loadLabels?: (indices: number[]) => Promise<string[]>;
    data: AtlasData;
    matches: Uint32Array;
    selected?: number;
    caption: string;
    selectionDescription?: string;
    related?: Uint32Array;
    camera?: AtlasCamera;
    onselect: (index: number) => void;
    onopen: (index: number) => void;
  } = $props();

  let w = $state(0),
    h = $state(0);
  const instructions = $props.id();
  let over = $state(-1);
  const model = $derived(scene(data, matches));
  let recovered = $state(false);
  const gpu = dotLayer(() => {
    recovered = true;
  });
  onDestroy(gpu.dispose);
  const paint = $derived(painter(model, recovered ? undefined : gpu));
  $effect(() => {
    const active = paint;
    return () => active.dispose();
  });
  const current = $derived(camera ?? fit(data));
  const view = $derived(frame(data, current, w, h));
  const marker = $derived(model.present[selected] ? position(data, view, selected) : undefined);
  const hovered = $derived(
    over !== selected && model.present[over] ? position(data, view, over) : undefined,
  );
  const options = $derived(
    data.regions.flatMap((r, i) =>
      model.counts[i]
        ? [
            {
              value: String(i),
              label: r.mode + '   /   ' + r.label + ' (' + model.counts[i]!.toLocaleString() + ')',
            },
          ]
        : [],
    ),
  );
  const group = $derived(data.group[selected]);

  function center(index: number, zoom: number) {
    if (model.present[index]) camera = { x: data.x[index]!, y: data.y[index]!, zoom };
  }

  // Keep the caption on the side with fewer visible siblings.
  const above = $derived.by(() => {
    if (!marker || marker.y < 60) return false;
    if (marker.y > h - 94) return true;
    if (!related || current.zoom < 3) return false;
    let side = 0;
    for (const i of related) {
      if (i === selected || !model.present[i]) continue;
      const { x, y } = position(data, view, i);
      if (Math.abs(x - marker.x) < 116 && Math.abs(y - marker.y) < 55)
        side += Math.sign(y - marker.y);
    }
    return side > 0;
  });

  // Zoom labels arrive after the camera settles. Preserve the spatial index,
  // paths and overview canvas while replacing just the current annotations.
  let annotations = $state(0);
  $effect(() => {
    const request = loadLabels;
    if (!request) return;
    const target = model,
      viewport = view;
    let cancelled = false;
    const timer = setTimeout(async () => {
      const ids = labelCandidates(target, viewport);
      if (!ids.length) return;
      try {
        const labels = await request(ids);
        if (cancelled) return;
        target.labels.clear();
        ids.forEach((i, j) => {
          if (labels[j]) target.labels.set(i, labels[j]!);
        });
        annotations++;
      } catch {
        // Labels are optional. Explicit selection reports stale or unavailable data.
      }
    }, 120);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  });

  function render(canvas: HTMLCanvasElement) {
    void annotations;
    void devicePixelRatio.current;
    const draw = paint,
      viewport = view,
      point = marker,
      highlighted = related,
      placement = { above, group };
    const handle = requestAnimationFrame(() => {
      const start = startDraw(canvas);
      draw(
        canvas,
        viewport,
        point,
        highlighted,
        getComputedStyle(canvas).getPropertyValue('--primary'),
        placement,
      );
      finishDraw(start);
    });
    return () => cancelAnimationFrame(handle);
  }

  function jump(value: string) {
    const g = Number(value);
    const region = data.regions[g];
    if (!region) return;
    let best = Infinity,
      target = -1;
    for (const i of matches)
      if (data.group[i] === g) {
        const d = (data.x[i]! - region.x) ** 2 + (data.y[i]! - region.y) ** 2;
        if (d < best) {
          target = i;
          best = d;
        }
      }
    if (target < 0) return;
    onselect(target);
    center(
      target,
      clamp(0.85 * Math.min(data.width / region.width, data.height / region.height), 1.5, 16),
    );
  }

  function move(dx: number, dy: number, factor: number, anchor: { x: number; y: number }) {
    const zoom = clamp(current.zoom * factor, 1, maxZoom);
    const ratio = current.zoom / zoom;
    const x = current.x + ((anchor.x - w / 2) * (1 - ratio) - dx * ratio) / view.scale;
    const y = current.y + ((anchor.y - h / 2) * (1 - ratio) - dy * ratio) / view.scale;
    camera =
      zoom === 1 && factor < 1
        ? fit(data)
        : { x: clamp(x, 0, data.width), y: clamp(y, 0, data.height), zoom };
  }
  function zoomBy(factor: number) {
    const zoom = clamp(current.zoom * factor, 1, maxZoom);
    if (zoom === 1) camera = fit(data);
    else if (marker && marker.x >= 0 && marker.x < w && marker.y >= 0 && marker.y < h)
      center(selected, zoom);
    else camera = { ...current, zoom };
  }

  const interaction = gestures(
    () => view,
    move,
    (p, radius) => {
      const index = model.hit(view, p.x, p.y, radius);
      if (index >= 0) onselect(index);
    },
    (p) => {
      over = p ? model.hit(view, p.x, p.y, 7) : -1;
    },
  );

  function keydown(event: KeyboardEvent) {
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    const key = event.key;
    if (key === '+' || key === '=') zoomBy(1.5);
    else if (key === '-') zoomBy(1 / 1.5);
    else if (key === 'Home' || key === '0') camera = fit(data);
    else if (key === 'Enter' && model.present[selected]) onopen(selected);
    else if (key.startsWith('Arrow')) {
      const dx = Number(key === 'ArrowRight') - Number(key === 'ArrowLeft');
      const dy = Number(key === 'ArrowDown') - Number(key === 'ArrowUp');
      const next = model.neighbor(selected, dx, dy);
      if (next !== undefined) {
        onselect(next);
        const { x, y } = position(data, view, next);
        if (x < 52 || x > w - 52 || y < 60 || y > h - 60) center(next, current.zoom);
      }
    } else return;
    over = -1;
    event.preventDefault();
  }
</script>

<div
  class="relative isolate min-h-[22rem] flex-1 overflow-hidden rounded-[0.875rem] border bg-(--atlas-water)"
  bind:clientWidth={w}
  bind:clientHeight={h}
>
  <span class="sr-only" id={instructions}>
    Arrow keys select nearby points. Enter opens details. Plus and minus zoom. Home fits the map.
  </span>
  <span class="sr-only" aria-live="polite">{selectionDescription ?? caption}</span>
  <canvas
    {@attach render}
    class="absolute inset-0 size-full touch-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring {over >=
    0
      ? 'cursor-pointer'
      : 'cursor-grab active:cursor-grabbing'}"
    aria-label={label}
    tabindex="0"
    aria-describedby={instructions}
    onpointerdown={interaction.down}
    onpointermove={interaction.drag}
    onpointerup={interaction.up}
    onpointercancel={interaction.up}
    onlostpointercapture={interaction.up}
    onpointerleave={() => (over = -1)}
    onwheel={interaction.wheel}
    onkeydown={keydown}
  ></canvas>
  {#if hovered}
    <div
      aria-hidden="true"
      class="pointer-events-none absolute size-3 -translate-1/2 rounded-full border-2 border-(--media-ink)"
      style:left={hovered.x + 'px'}
      style:top={hovered.y + 'px'}
    ></div>
  {/if}
  {#if marker && marker.x >= 0 && marker.x < w && marker.y >= 0 && marker.y < h}
    <div
      aria-hidden="true"
      data-atlas-selection
      class="pointer-events-none absolute grid size-7 -translate-1/2 place-items-center rounded-full border-2 border-primary bg-primary/35 shadow-md"
      style:left={marker.x + 'px'}
      style:top={marker.y + 'px'}
    >
      <div class="size-3.5 rounded-full border-2 border-(--media-ink) bg-primary"></div>
    </div>
    {#if caption}
      <div
        class="pointer-events-none absolute max-w-[min(14rem,85%)] -translate-x-1/2 truncate rounded-lg border border-primary/80 bg-popover/95 px-2.5 py-1 text-xs font-semibold text-popover-foreground shadow-md"
        style:left={clamp(marker.x, Math.min(118, w / 2), Math.max(w - 118, w / 2)) + 'px'}
        style:top={(above ? marker.y - 50 : marker.y + 20) + 'px'}
      >
        {caption}
      </div>
    {/if}
  {/if}
  <div class="absolute top-3 left-3 w-[min(17.5rem,90%)] rounded-lg shadow-lg">
    <Select label="Jump to region" {options} compact bind:value={() => String(group ?? ''), jump} />
  </div>
  {#if w > 575}
    <span
      class="pointer-events-none absolute bottom-3 left-3 rounded-md bg-(--atlas-water)/80 px-2 py-1.5 text-xs font-medium text-(--media-ink)/85"
    >
      Drag to pan　·　Scroll to zoom　·　Select a {noun}
    </span>
  {/if}
  <div class="absolute right-3 bottom-3 flex items-center rounded-lg border bg-field/95 shadow-lg">
    <Button
      size="icon-sm"
      variant="ghost"
      aria-label="Zoom out"
      aria-disabled={current.zoom <= 1}
      class="aria-disabled:opacity-50 aria-disabled:cursor-default"
      onclick={() => current.zoom > 1 && zoomBy(1 / 1.5)}
    >
      <Icon name="Minus" />
    </Button>
    <span class="min-w-11 text-center text-xs font-semibold tabular-nums">
      {Math.round(current.zoom * 100)}%
    </span>
    <Button
      size="icon-sm"
      variant="ghost"
      aria-label="Zoom in"
      aria-disabled={current.zoom >= maxZoom}
      class="aria-disabled:opacity-50 aria-disabled:cursor-default"
      onclick={() => current.zoom < maxZoom && zoomBy(1.5)}
    >
      <Icon name="Plus" />
    </Button>
    <span class="h-4 border-l"></span>
    <Button size="sm" variant="ghost" onclick={() => (camera = fit(data))}>
      <Icon name="Maximize2" size={14} />Fit map
    </Button>
  </div>
</div>
