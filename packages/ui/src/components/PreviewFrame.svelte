<script lang="ts">
  import RangeValue from './RangeValue.svelte';
  let {
    label,
    ratio = 16 / 9,
    zoom,
    canvas = $bindable(),
    secondary = $bindable(),
    split = $bindable(),
    grid = false,
    detached = false,
    fullscreen = false,
    points = [],
    select,
    inspect,
    actions,
    move,
    resize,
    adjust,
    hit,
    hover,
    background,
    dim,
  }: {
    label: string;
    ratio?: number;
    zoom?: number;
    canvas?: HTMLCanvasElement;
    secondary?: HTMLCanvasElement;
    split?: number;
    grid?: boolean;
    detached?: boolean;
    fullscreen?: boolean;
    background?: string;
    dim?: number;
    points?: {
      id: string;
      name: string;
      x: number;
      y: number;
      width?: number;
      height?: number;
      matrix?: [number, number, number, number];
      handleX?: number;
      handleY?: number;
      selected: boolean;
      movable: boolean;
    }[];
    select?: (id: string) => void;
    actions?: (id: string, trigger: HTMLButtonElement) => void;
    inspect?: (id: string) => void;
    move?: (id: string, x: number, y: number, keyboard?: boolean) => void;
    resize?: (id: string, x: number, y: number, keyboard?: boolean) => void;
    adjust?: (id: string, x: number, y: number) => [number, number];
    hit?: (x: number, y: number) => void;
    hover?: (point?: [number, number]) => void;
  } = $props();
  const fit = $derived(
    'calc(' +
      (detached
        ? 'var(--preview-height, max(13rem, 100dvh - 14rem))'
        : 'max(13rem, 100dvh - 30rem)') +
      ' * ' +
      ratio +
      ')',
  );
  let frame = $state<HTMLDivElement>();
  const gridTexture =
    'linear-gradient(to right, var(--foreground) 1px, transparent 1px), linear-gradient(to bottom, var(--foreground) 1px, transparent 1px)';
  let drag = $state<{
    id: string;
    x: number;
    y: number;
    dx: number;
    dy: number;
    pointer: number;
    sizing: boolean;
  }>();
  function start(e: PointerEvent, id: string, movable: boolean, sizing = false) {
    if (drag || e.button !== 0) return;
    select?.(id);
    if (!movable) return;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    drag = { id, pointer: e.pointerId, x: e.clientX, y: e.clientY, dx: 0, dy: 0, sizing };
  }
  function motion(e: PointerEvent) {
    if (!drag || drag.pointer !== e.pointerId || !frame) return;
    const height = frame.getBoundingClientRect().height;
    const x = e.clientX - drag.x,
      y = e.clientY - drag.y;
    if (drag.sizing || !adjust || !height || (!x && !y)) [drag.dx, drag.dy] = [x, y];
    else {
      const [nextX, nextY] = adjust(drag.id, x / height, y / height);
      [drag.dx, drag.dy] = [nextX * height, nextY * height];
    }
  }
  function finish(event: PointerEvent) {
    if (!drag || drag.pointer !== event.pointerId || !frame) return;
    motion(event);
    const { dx, dy, id, sizing } = drag;
    const height = frame.getBoundingClientRect().height;
    drag = undefined;
    if ((dx || dy) && height) (sizing ? resize : move)?.(id, dx / height, dy / height);
  }
</script>

{#if fullscreen}
  <canvas
    bind:this={canvas}
    aria-label={label}
    class="block h-dvh w-full bg-[var(--media-shade)] object-contain"
  ></canvas>
{:else if zoom !== undefined}
  <div class="relative mx-auto w-full" style:aspect-ratio={ratio} style:max-width={fit}>
    <div class={['absolute inset-0', zoom > 1 && 'overflow-auto']}>
      {@render surface()}
    </div>
  </div>
{:else}
  {@render surface()}
{/if}
{#snippet surface()}
  <div
    bind:this={frame}
    class="relative mx-auto isolate overflow-hidden rounded-md ring-1 ring-inset ring-border bg-muted bg-center bg-cover"
    style:max-width={zoom === undefined ? fit : undefined}
    style:width={(zoom ?? 1) * 100 + '%'}
    style:aspect-ratio={ratio}
    style:background-image={background
      ? dim === undefined
        ? 'linear-gradient(var(--replay-stage) 0 0), url("' + background + '")'
        : 'none'
      : 'radial-gradient(ellipse at 55% 125%,color-mix(in srgb,var(--primary) 32%,var(--replay-stage)),var(--replay-stage) 78%)'}
    style:background-color={background && dim !== undefined ? 'var(--replay-dim)' : undefined}
    style:background-blend-mode={background && dim === undefined ? 'soft-light' : 'normal'}
  >
    {#if background && dim !== undefined}
      <img
        src={background}
        alt=""
        class="absolute inset-0 size-full object-cover"
        style:opacity={1 - dim}
      />
    {/if}
    {#if split !== undefined}<canvas
        bind:this={secondary}
        aria-label={label + ' reference'}
        class="absolute inset-0 h-full w-full"
      ></canvas>{/if}
    <canvas
      bind:this={canvas}
      aria-label={label}
      class="absolute inset-0 h-full w-full"
      style:clip-path={split !== undefined
        ? 'inset(0 ' + (100 - split * 100) + '% 0 0)'
        : undefined}
    ></canvas>
    {#if hit}<button
        type="button"
        aria-label="Interact with preview"
        onpointermove={(e) => {
          if (!hover) return;
          const r = e.currentTarget.getBoundingClientRect();
          hover([(e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height]);
        }}
        onpointerleave={() => hover?.()}
        class="absolute inset-0 cursor-pointer"
        onclick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          hit?.((e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height);
        }}
      ></button>{/if}
    {#if grid}<div
        aria-hidden="true"
        class="pointer-events-none absolute inset-0 opacity-25"
        style:background-size="5% 5%"
        style:background-image={gridTexture}
      ></div>{/if}
    {#each points as point (point.id)}
      <button
        type="button"
        title={point.name}
        aria-label={'Position ' + point.name}
        aria-pressed={point.selected}
        class={[
          'absolute touch-none border border-primary opacity-45 hover:opacity-100 aria-pressed:opacity-100 aria-pressed:ring-1 aria-pressed:ring-primary',
          point.width
            ? point.matrix
              ? 'bg-transparent rounded-none p-0'
              : 'min-h-5 min-w-5 rounded-sm bg-transparent'
            : 'size-5 rounded-full bg-background/60',
          point.selected && !point.width && 'z-10',
        ]}
        style:transform-origin={point.matrix ? '0 0' : undefined}
        style:width={point.width ? point.width * 100 + '%' : undefined}
        style:height={point.height ? point.height * 100 + '%' : undefined}
        style:cursor={point.movable ? 'move' : 'pointer'}
        style:left={point.width
          ? point.x * 100 + '%'
          : 'clamp(10px,' + point.x * 100 + '%,100% - 10px)'}
        style:top={point.height
          ? point.y * 100 + '%'
          : 'clamp(10px,' + point.y * 100 + '%,100% - 10px)'}
        style:transform={(point.width ? '' : 'translate(-50%,-50%) ') +
          'translate(' +
          (drag?.id === point.id && !drag.sizing ? drag.dx : 0) +
          'px,' +
          (drag?.id === point.id && !drag.sizing ? drag.dy : 0) +
          'px)' +
          (point.matrix ? ' matrix(' + point.matrix.join(',') + ',0,0)' : '')}
        onpointerdown={(e) => start(e, point.id, point.movable)}
        onpointermove={motion}
        onpointerup={finish}
        onpointercancel={() => (drag = undefined)}
        onclick={() => select?.(point.id)}
        aria-haspopup={actions ? 'dialog' : undefined}
        oncontextmenu={(event) => {
          if (!actions) return;
          event.preventDefault();
          actions(point.id, event.currentTarget);
        }}
        ondblclick={() => inspect?.(point.id)}
        onkeydown={(e) => {
          if (actions && (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10'))) {
            e.preventDefault();
            actions(point.id, e.currentTarget);
            return;
          }
          if (e.key === 'Enter' && e.shiftKey) {
            e.preventDefault();
            inspect?.(point.id);
          }
          if (!point.movable || !e.key.startsWith('Arrow')) return;
          e.preventDefault();
          const step = (e.shiftKey ? 10 : 1) / 768;
          move?.(
            point.id,
            e.key === 'ArrowLeft' ? -step : e.key === 'ArrowRight' ? step : 0,
            e.key === 'ArrowUp' ? -step : e.key === 'ArrowDown' ? step : 0,
            true,
          );
        }}
      >
        {#if !point.width}<span class="mx-auto block size-1.5 rounded-full bg-primary"></span>{/if}
      </button>
      {#if resize && point.selected && point.movable && point.handleX !== undefined && point.handleY !== undefined}
        <button
          type="button"
          aria-label={'Resize ' + point.name}
          title={'Resize ' + point.name}
          class="absolute z-20 size-3 cursor-nwse-resize touch-none rounded-sm border border-primary bg-background ring-2 ring-primary hover:bg-primary"
          style:left={'clamp(6px,' + point.handleX * 100 + '%,100% - 6px)'}
          style:top={'clamp(6px,' + point.handleY * 100 + '%,100% - 6px)'}
          style:transform={'translate(-50%,-50%) translate(' +
            (drag?.id === point.id ? drag.dx : 0) +
            'px,' +
            (drag?.id === point.id ? drag.dy : 0) +
            'px)'}
          onpointerdown={(e) => start(e, point.id, true, true)}
          onpointermove={motion}
          onpointerup={finish}
          onpointercancel={() => (drag = undefined)}
          onkeydown={(e) => {
            if (!e.key.startsWith('Arrow')) return;
            e.preventDefault();
            const step = (e.shiftKey ? 10 : 1) / 768;
            resize?.(
              point.id,
              e.key === 'ArrowLeft' ? -step : e.key === 'ArrowRight' ? step : 0,
              e.key === 'ArrowUp' ? -step : e.key === 'ArrowDown' ? step : 0,
              true,
            );
          }}
        ></button>
      {/if}
    {/each}
    {#if split !== undefined}
      <div
        aria-hidden="true"
        class="absolute inset-y-0 w-0.5 bg-primary pointer-events-none"
        style:left={split * 100 + '%'}
      ></div>
      <input
        type="range"
        aria-label="Comparison split"
        class="absolute inset-x-0 top-1/2 w-full cursor-ew-resize accent-primary opacity-30 hover:opacity-100 focus:opacity-100"
        min="0"
        max="1"
        step=".005"
        bind:value={split}
      />
      <span
        class="absolute bottom-2 left-1/2 -translate-x-1/2 rounded-md bg-card px-1 text-card-foreground"
      >
        <RangeValue label="Comparison split" value={split} step={0.005} set={(n) => (split = n)} />
      </span>
    {/if}
  </div>
{/snippet}
