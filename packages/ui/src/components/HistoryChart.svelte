<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';
  import StateView from './StateView.svelte';
  import { Button } from './ui/button';
  import {
    clampRange,
    extent,
    formatValue,
    nearestPoint,
    nextTime,
    preparePoints,
    samplePoints,
    timeScale,
    timestampLabel,
    valueScale,
    type HistoryLine,
    type TimeRange,
  } from './historyChart';

  let {
    lines,
    metric,
    decimals,
    suffix,
    inverted,
    onToggle,
    range = $bindable(),
    title,
    description,
    toolbar,
    source,
  }: {
    lines: readonly HistoryLine[];
    metric: string;
    decimals: number;
    suffix: string;
    inverted: boolean;
    onToggle: (key: number) => void;
    range?: TimeRange;
    title?: string;
    description?: string;
    toolbar?: Snippet;
    source?: string;
  } = $props();

  const id = $props.id();
  const symbols = [
    'M-5 0a5 5 0 1 0 10 0a5 5 0 1 0 -10 0',
    'M0 -6L6 0 0 6 -6 0Z',
    'M-5 -5H5V5H-5Z',
    'M0 -6L6 5H-6Z',
    'M-6 -2H-2V-6H2V-2H6V2H2V6H-2V2H-6Z',
    'M0 6L6 -5H-6Z',
    'M-6 0L-3 -5H3L6 0 3 5H-3Z',
  ];
  const patterns = [undefined, '9 4', '3 4', '10 4 2 4', '5 3', '14 4', '2 5'];
  let indexed = $derived(
    lines.map((line, i) => ({
      ...line,
      points: preparePoints(line.points),
      color: lines.length === 1 ? 'var(--primary)' : 'var(--chart-' + ((i % 5) + 1) + ')',
      symbol: symbols[i % symbols.length]!,
      dash: patterns[Math.floor(i / 5)],
    })),
  );
  let shown = $derived(indexed.filter((line) => line.visible && line.points.length));
  let bounds = $derived(extent(indexed));
  let view = $derived(range ? clampRange(bounds, range) : bounds);
  let duration = $derived(view[1] - view[0]);
  let zoomed = $derived(duration < bounds[1] - bounds[0]);
  let width = $state(800);
  let height = $state(400);
  let axis = $derived(timeScale(view, width));
  let samples = $derived(
    shown.map((line) => ({
      ...line,
      points: samplePoints(line.points, view, Math.max(1, width)),
    })),
  );
  let scale = $derived(valueScale(samples, decimals, Math.max(3, Math.round(height / 85))));
  let valueFormat = $derived(new Intl.NumberFormat('en-US', { maximumFractionDigits: decimals }));
  let axisFormat = $derived(
    new Intl.NumberFormat('en-US', {
      notation: Math.abs(scale.max) >= 100_000 ? 'compact' : 'standard',
      maximumSignificantDigits: 6,
    }),
  );
  let ticks = $derived(
    scale.ticks.map((value) => ({ value, text: axisFormat.format(value) + suffix })),
  );
  let gutter = $derived(Math.max(42, ...ticks.map(({ text }) => text.length * 8 + 12)));

  function x(time: number) {
    return ((time - view[0]) * width) / duration;
  }

  function y(value: string | number) {
    const fraction = (Number(value) - scale.min) / (scale.max - scale.min);
    return (inverted ? fraction : 1 - fraction) * height;
  }

  // Keep the path geometry independent from pointer updates.
  let paths = $derived(
    samples.map((line) => {
      const stride = Math.max(1, Math.ceil((line.points.length * 10) / Math.max(1, width)));
      return {
        ...line,
        path: line.points
          .map((p) => x(p.timestamp).toFixed(2) + ',' + y(p.value).toFixed(2))
          .join(' '),
        marks: line.points.filter((_, i) => i % stride === 0 || i === line.points.length - 1),
      };
    }),
  );

  let cursor = $state<number>();
  let pointerY = $state<number>();
  let tipHeight = $state(0);
  let time = $derived(
    cursor === undefined ? undefined : Math.max(view[0], Math.min(view[1], cursor)),
  );
  let cursorX = $derived(time === undefined ? 0 : x(time));
  let readings = $derived.by(() => {
    const target = time;
    if (target === undefined) return [];
    return shown.map((line) => {
      const point = nearestPoint(line.points, target)!;
      return {
        line,
        point,
        text: formatValue(point.value, valueFormat) + suffix,
        date: timestampLabel(point.timestamp),
      };
    });
  });
  const tipWidth = 304;
  let dock = $derived(
    width < 2 * (tipWidth + 40) ||
      height < 88 + readings.reduce((h, row) => h + (row.text.length > 12 ? 88 : 64), 0),
  );
  let tipLeft = $derived(cursorX < width / 2 ? cursorX + 36 : cursorX - tipWidth - 36);
  let tipTop = $derived(
    Math.max(0, Math.min(height - tipHeight, (pointerY ?? height / 2) - tipHeight / 2)),
  );

  function offset(event: MouseEvent) {
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    return Math.max(0, Math.min(1, (event.clientX - box.left) / box.width));
  }

  function changeView(next: TimeRange) {
    const clipped = clampRange(bounds, next);
    range = clipped[0] === bounds[0] && clipped[1] === bounds[1] ? undefined : clipped;
  }

  function zoom(factor: number, anchor = 0.5) {
    const delta = Math.max(1, Math.round(duration * factor)) - duration;
    changeView([view[0] - delta * anchor, view[1] + delta * (1 - anchor)]);
  }

  let drag = $state.raw<{ id: number; fraction: number; initial: TimeRange }>();

  function inspect(event: MouseEvent) {
    const fraction = offset(event);
    cursor = Math.round(view[0] + duration * fraction);
    pointerY = event.clientY - (event.currentTarget as HTMLElement).getBoundingClientRect().top;
  }

  function startDrag(event: PointerEvent) {
    if (!event.isPrimary || event.button !== 0) return;
    const plot = event.currentTarget as HTMLElement;
    plot.focus({ preventScroll: true });
    plot.setPointerCapture(event.pointerId);
    if (zoomed) drag = { id: event.pointerId, fraction: offset(event), initial: view };
    inspect(event);
  }

  function move(event: PointerEvent) {
    if (!event.isPrimary) return;
    if (drag && drag.id === event.pointerId) {
      const delta = (drag.fraction - offset(event)) * duration;
      changeView([drag.initial[0] + delta, drag.initial[1] + delta]);
    }
    inspect(event);
  }

  function wheel(event: WheelEvent) {
    if (event.ctrlKey || event.metaKey || !event.deltaY) return;
    event.preventDefault();
    zoom(event.deltaY < 0 ? 0.8 : 1.25, offset(event));
    inspect(event);
  }

  function keyboard(event: KeyboardEvent) {
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    switch (event.key) {
      case 'ArrowRight':
      case 'ArrowUp':
        cursor = nextTime(shown, time ?? view[0] - 1, true, view);
        break;
      case 'ArrowLeft':
      case 'ArrowDown':
        cursor = nextTime(shown, time ?? view[1] + 1, false, view);
        break;
      case 'Home':
        cursor = view[0];
        break;
      case 'End':
        cursor = view[1];
        break;
      case 'PageUp':
      case 'PageDown': {
        const shift = (duration / 2) * (event.key === 'PageUp' ? -1 : 1);
        changeView([view[0] + shift, view[1] + shift]);
        cursor = view[0] + Math.round(duration / 2);
        break;
      }
      case '+':
      case '=':
        zoom(0.5);
        break;
      case '-':
        zoom(2);
        break;
      case '0':
        range = undefined;
        break;
      default:
        return;
    }
    pointerY = undefined;
    event.preventDefault();
  }
</script>

<svelte:window
  onkeydown={(event) => {
    if (event.key === 'Escape') cursor = undefined;
  }}
/>

{#snippet marker(symbol: string, color: string)}
  <svg width="12" height="12" viewBox="-6 -6 12 12" aria-hidden="true">
    <path d={symbol} fill={color} />
  </svg>
{/snippet}

<section
  class="min-w-0 rounded-xl border bg-chart-background"
  aria-labelledby={id}
  onpointerleave={(event) => {
    if (event.pointerType !== 'touch' && pointerY !== undefined) cursor = undefined;
  }}
>
  <div class="flex flex-wrap items-center justify-between gap-3 border-b px-4 py-4 sm:px-5">
    <div>
      <h2 {id} class="text-lg font-semibold tracking-tight">{title ?? metric}</h2>
      {#if description}<p class="text-muted-foreground">{description}</p>{/if}
    </div>
    <div class="flex min-w-0 flex-wrap items-center gap-x-4 gap-y-2">
      {#if toolbar}
        <div class="flex min-w-0 items-center gap-3">
          <span class="text-muted-foreground" aria-hidden="true">Metric</span>
          <div class="w-48 min-w-0">{@render toolbar()}</div>
        </div>
      {/if}
      <div class={['flex items-center gap-2', toolbar && 'sm:border-l sm:pl-4']}>
        <Button
          variant="outline"
          size="icon-sm"
          aria-label="Zoom out"
          disabled={!zoomed}
          onclick={() => zoom(2)}
        >
          <Icon name="Minus" />
        </Button>
        <Button
          variant="outline"
          size="icon-sm"
          aria-label="Zoom in"
          disabled={!shown.length || duration === 1}
          onclick={() => zoom(0.5)}
        >
          <Icon name="Plus" />
        </Button>
        <Button variant="outline" disabled={!zoomed} onclick={() => (range = undefined)}>
          <Icon name="RotateCcw" /> Reset zoom
        </Button>
      </div>
    </div>
  </div>
  <div class="px-4 sm:px-5">
    <div class="flex flex-wrap items-center justify-between gap-x-4 gap-y-1 pt-3 pb-5">
      <div
        class="-mx-1 flex min-w-0 flex-wrap gap-x-3 gap-y-1"
        role="group"
        aria-label="Chart legend"
      >
        {#each indexed as line (line.key)}
          <Button
            class="min-h-8 max-w-full flex-wrap gap-2 px-1"
            variant="ghost"
            size="auto"
            aria-pressed={line.visible}
            onclick={() => onToggle(line.key)}
          >
            {@render marker(line.symbol, line.color)}
            <span
              class={[
                'max-w-full truncate font-semibold',
                !line.visible && 'text-muted-foreground line-through',
              ]}
            >
              {line.label}
            </span>
            <span class="text-[13px] text-muted-foreground">{line.detail}</span>
            {#if !line.points.length}<span class="text-xs text-muted-foreground">No data</span>{/if}
          </Button>
        {/each}
      </div>
      {#if shown.length}
        <span class="flex items-center gap-2 text-[13px] text-muted-foreground">
          <Icon name="CalendarDays" size={14} />{axis.rangeText}
        </span>
      {/if}
    </div>
    {#if !shown.length}
      {#if indexed.length && indexed.every((line) => !line.visible)}
        <StateView
          title="All series hidden"
          description="Select a name in the legend to show its history."
        />
      {:else}
        <StateView
          title="No saved values for {metric}"
          description="Choose another metric or show a different series."
        />
      {/if}
    {:else}
      <div class="relative mr-7 mt-2 mb-12 sm:mr-9" style:margin-left={gutter + 'px'}>
        <div
          role="slider"
          tabindex="0"
          data-testid="history-plot"
          aria-label="{metric} history"
          aria-describedby={id + '-help'}
          aria-valuemin={view[0]}
          aria-valuemax={view[1]}
          aria-valuenow={time ?? view[0]}
          aria-valuetext={time === undefined
            ? axis.rangeText
            : [
                timestampLabel(time, false),
                ...readings.map((r) => [r.line.label, r.line.detail, r.text, r.date].join(' ')),
              ].join('. ')}
          class={[
            'h-[max(16rem,calc(100dvh-31rem))] touch-pan-y select-none sm:h-[max(16rem,calc(100dvh-27rem))] min-[1200px]:h-[max(16rem,calc(100dvh-23.75rem))]',
            drag ? 'cursor-grabbing' : 'cursor-crosshair',
          ]}
          bind:clientWidth={width}
          bind:clientHeight={height}
          onpointerdown={startDrag}
          onpointermove={move}
          onwheel={wheel}
          onkeydown={keyboard}
          onlostpointercapture={() => (drag = undefined)}
          onpointerleave={(event) => {
            if (event.pointerType !== 'touch' && !dock) cursor = undefined;
          }}
          onblur={() => (cursor = undefined)}
        >
          <svg
            class="pointer-events-none block size-full overflow-visible text-[13px] tabular-nums"
            aria-hidden="true"
          >
            <defs>
              <clipPath id={id + '-plot'}>
                <rect x="-4" y="-5" width={width + 8} height={height + 10} />
              </clipPath>
            </defs>
            {#each ticks as tick (tick.value)}
              <line x2={width} y1={y(tick.value)} y2={y(tick.value)} stroke="var(--chart-grid)" />
              <text
                x="-12"
                y={y(tick.value)}
                dy="0.35em"
                fill="var(--chart-axis)"
                text-anchor="end"
              >
                {tick.text}
              </text>
            {/each}
            {#each axis.ticks as timestamp (timestamp)}
              {#if time === undefined || Math.abs(cursorX - x(timestamp)) > 94}
                <text
                  x={x(timestamp)}
                  y={height + 30}
                  fill="var(--chart-axis)"
                  text-anchor="middle"
                >
                  {axis.label(timestamp)}
                </text>
              {/if}
            {/each}
            <g clip-path={'url(#' + id + '-plot)'}>
              {#each paths as line (line.key)}
                <g fill={line.color} stroke-linejoin="round" stroke-linecap="round">
                  <polyline
                    points={line.path}
                    fill="none"
                    stroke="var(--chart-background)"
                    stroke-width="5"
                    stroke-dasharray={line.dash}
                  />
                  <polyline
                    points={line.path}
                    fill="none"
                    stroke={line.color}
                    stroke-width="2.5"
                    stroke-dasharray={line.dash}
                  />
                  {#each line.marks as point (point)}
                    <path
                      d={line.symbol}
                      transform="translate({x(point.timestamp)} {y(point.value)}) scale(.55)"
                    />
                  {/each}
                </g>
              {/each}
            </g>
            {#if time !== undefined}
              <line
                x1={cursorX}
                x2={cursorX}
                y1="-5"
                y2={height}
                stroke="var(--chart-cursor)"
                stroke-width="1.5"
                stroke-dasharray="4 4"
              />
              {#each readings as { line, point } (line.key)}
                {#if point.timestamp >= view[0] && point.timestamp <= view[1]}
                  <g transform="translate({x(point.timestamp)} {y(point.value)})">
                    <circle
                      r="8"
                      stroke={line.color}
                      fill="var(--chart-background)"
                      stroke-width="1.5"
                    />
                    <path d={line.symbol} fill={line.color} transform="scale(.86)" />
                  </g>
                {/if}
              {/each}
            {/if}
          </svg>
          {#if time !== undefined}
            <span
              class="pointer-events-none absolute top-full mt-3 -translate-x-1/2 rounded-md bg-accent px-2 py-1 text-[13px] font-semibold whitespace-nowrap text-accent-foreground"
              style:left={Math.min(width - 30, Math.max(30, cursorX)) + 'px'}
            >
              {axis.label(time)}
            </span>
          {/if}
        </div>
        {#if time !== undefined && !dock}
          <div
            class="pointer-events-none absolute z-10"
            style:left={tipLeft + 'px'}
            style:top={tipTop + 'px'}
            style:width={tipWidth + 'px'}
            bind:clientHeight={tipHeight}
          >
            {@render tooltip(time)}
          </div>
        {/if}
      </div>
      {#if !ticks.length}
        <p class="pb-3 text-center text-muted-foreground">
          No snapshots in view. Reset zoom to see all dates.
        </p>
      {/if}
      {#if time !== undefined && dock}
        <div class="pb-3">{@render tooltip(time)}</div>
      {/if}
    {/if}
  </div>
  <footer
    class="flex flex-wrap items-center justify-between gap-x-3 gap-y-1 border-t px-4 py-3.5 text-[13px] text-muted-foreground sm:px-5"
  >
    <span id={id + '-help'} class="flex flex-wrap items-center gap-x-2">
      <Icon name="Mouse" size={14} />Scroll to zoom · Drag to pan · ← → to inspect
      <span class="sr-only">Page Up and Page Down pan. Press Escape to dismiss the readings.</span>
    </span>
    {#if source}<span>{source}</span>{/if}
  </footer>
</section>

{#snippet tooltip(timestamp: number)}
  <div
    role="tooltip"
    class={[
      'rounded-xl border border-input/70 bg-secondary px-4 pt-3.5 pb-2 text-secondary-foreground',
      !dock && 'shadow-xl',
    ]}
  >
    <strong class="text-[15px] font-semibold">{timestampLabel(timestamp, false)}</strong>
    <p class="mb-2.5 text-[13px]">Nearest saved snapshots</p>
    <div class={[dock && 'grid gap-x-5 md:grid-cols-2 xl:grid-cols-3']}>
      {#each readings as { line, point, text, date } (line.key)}
        <div
          data-series={line.key}
          class="grid grid-cols-[auto_minmax(0,1fr)] items-center gap-x-2 border-t border-input/40 py-2"
        >
          {@render marker(line.symbol, line.color)}
          <div class="flex flex-wrap items-center justify-between gap-x-2">
            <div class="flex flex-wrap items-baseline gap-x-2">
              <strong class="font-semibold [overflow-wrap:anywhere]">{line.label}</strong>
              <span class="text-[13px]">{line.detail}</span>
            </div>
            <strong class="ml-auto text-base font-semibold tabular-nums [overflow-wrap:anywhere]">
              {text}
            </strong>
          </div>
          <time
            class="col-start-2 text-[13px] tabular-nums"
            datetime={new Date(point.timestamp).toISOString()}
          >
            {date}
          </time>
        </div>
      {/each}
    </div>
  </div>
{/snippet}
