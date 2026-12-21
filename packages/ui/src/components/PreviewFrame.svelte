<script lang="ts">
  let {
    label,
    ratio = 16 / 9,
    canvas = $bindable(),
    secondary = $bindable(),
    split = $bindable(),
    grid = false,
    points = [],
    select,
    move,
    hit,
    background,
  }: {
    label: string;
    ratio?: number;
    canvas?: HTMLCanvasElement;
    secondary?: HTMLCanvasElement;
    split?: number;
    grid?: boolean;
    background?: string;
    points?: {
      id: string;
      name: string;
      x: number;
      y: number;
      selected: boolean;
      movable: boolean;
    }[];
    select?: (id: string) => void;
    move?: (id: string, x: number, y: number) => void;
    hit?: (x: number, y: number) => void;
  } = $props();
  let frame = $state<HTMLDivElement>();
  let drag = $state<{ id: string; x: number; y: number; dx: number; dy: number }>();
  function start(e: PointerEvent, id: string, movable: boolean) {
    select?.(id);
    if (!movable) return;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    drag = { id, x: e.clientX, y: e.clientY, dx: 0, dy: 0 };
  }
  function finish() {
    if (!drag || !frame) return;
    const { dx, dy, id } = drag;
    if (dx || dy) move?.(id, dx / frame.clientHeight, dy / frame.clientHeight);
    drag = undefined;
  }
</script>

<div
  bind:this={frame}
  class="relative mx-auto isolate w-full overflow-hidden rounded-md border bg-muted bg-center bg-cover"
  style:aspect-ratio={ratio}
  style:max-width={'calc(max(13rem, 100dvh - 30rem) * ' + ratio + ')'}
  style:background-image={background
    ? 'linear-gradient(var(--replay-stage) 0 0), url("' + background + '")'
    : 'radial-gradient(ellipse at 55% 125%,color-mix(in srgb,var(--primary) 32%,var(--replay-stage)),var(--replay-stage) 78%)'}
  style:background-blend-mode={background ? 'soft-light' : 'normal'}
>
  {#if split !== undefined}<canvas
      bind:this={secondary}
      aria-label={label + ' reference'}
      class="absolute inset-0 h-full w-full"
    ></canvas>{/if}
  <canvas
    bind:this={canvas}
    aria-label={label}
    class="absolute inset-0 h-full w-full"
    style:clip-path={split !== undefined ? 'inset(0 ' + (100 - split * 100) + '% 0 0)' : undefined}
  ></canvas>
  {#if hit}<button
      type="button"
      aria-label="Interact with preview"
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
      style:background-image={'linear-gradient(to right, var(--foreground) 1px, transparent 1px), linear-gradient(to bottom, var(--foreground) 1px, transparent 1px)'}
    ></div>{/if}
  {#each points as point (point.id)}
    <button
      type="button"
      title={point.name}
      aria-label={'Position ' + point.name}
      aria-pressed={point.selected}
      class="absolute size-5 touch-none rounded-full border border-primary bg-background/60 opacity-45 hover:opacity-100 aria-pressed:z-10 aria-pressed:opacity-100 aria-pressed:ring-2 aria-pressed:ring-primary"
      style:cursor={point.movable ? 'move' : 'pointer'}
      style:left={'clamp(10px,' + point.x * 100 + '%,100% - 10px)'}
      style:top={'clamp(10px,' + point.y * 100 + '%,100% - 10px)'}
      style:transform={'translate(-50%,-50%) translate(' +
        (drag?.id === point.id ? drag.dx : 0) +
        'px,' +
        (drag?.id === point.id ? drag.dy : 0) +
        'px)'}
      onpointerdown={(e) => start(e, point.id, point.movable)}
      onpointermove={(e) => {
        if (drag?.id === point.id) {
          drag.dx = e.clientX - drag.x;
          drag.dy = e.clientY - drag.y;
        }
      }}
      onpointerup={finish}
      onpointercancel={() => (drag = undefined)}
      onclick={() => select?.(point.id)}
      onkeydown={(e) => {
        if (!point.movable || !e.key.startsWith('Arrow')) return;
        e.preventDefault();
        const step = (e.shiftKey ? 10 : 1) / 768;
        move?.(
          point.id,
          e.key === 'ArrowLeft' ? -step : e.key === 'ArrowRight' ? step : 0,
          e.key === 'ArrowUp' ? -step : e.key === 'ArrowDown' ? step : 0,
        );
      }}
    >
      <span class="mx-auto block size-1.5 rounded-full bg-primary"></span>
    </button>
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
  {/if}
</div>
