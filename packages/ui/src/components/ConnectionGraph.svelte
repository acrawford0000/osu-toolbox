<script lang="ts">
  import { tick } from 'svelte';
  import { Button } from './ui/button';

  type Node = { label: string; value: number; detail: string };
  type Neighbor = Node & { id: string };
  let {
    label,
    center,
    neighbors,
    select,
  }: {
    label: string;
    center: Node;
    neighbors: readonly Neighbor[];
    select: (id: string) => void;
  } = $props();

  let width = $state(0);
  const centerId = $props.id();
  // Keep labels at text size and the buttons independently focusable. Only
  // the connecting lines stretch with the chart. Positions are percentages.
  const corners = [
    [22, 21],
    [78, 21],
    [22, 76],
    [78, 76],
  ];
  const sides = [
    [11, 50],
    [89, 50],
  ];
  const poles = [
    [50, 11],
    [50, 78],
  ];
  const compact = [
    [24, 16],
    [76, 16],
    [24, 79],
    [76, 79],
  ];
  let narrow = $derived(width < 520);
  let nodes = $derived.by(() => {
    const ordered = [...neighbors].sort((a, b) => b.value - a.value);
    const positions = narrow
      ? compact
      : ordered.length <= 2
        ? sides
        : [...corners, ...poles, ...sides];
    return ordered.slice(0, positions.length).map((node, index) => {
      const [x, y] = positions[index]!;
      const weight = Math.sqrt(node.value / Math.max(1, ordered[0]!.value));
      return { ...node, x: x + '%', y: y + '%', weight, size: 36 + weight * (narrow ? 12 : 22) };
    });
  });

  async function choose(event: MouseEvent, id: string) {
    select(id);
    // The chosen button moves into the center and leaves the tab order.
    if (event.detail === 0) {
      await tick();
      document.getElementById(centerId)?.focus({ preventScroll: true });
    }
  }
</script>

<div
  role="group"
  aria-label={label}
  bind:clientWidth={width}
  class={[
    'relative mx-auto w-full max-w-3xl rounded-xl border bg-chart-background tabular-nums',
    !nodes.length || (!narrow && nodes.length <= 2) ? 'h-44' : narrow ? 'h-72' : 'h-84',
  ]}
>
  <svg class="absolute inset-0 size-full" aria-hidden="true">
    {#each nodes as node (node.id)}
      <line
        x1="50%"
        y1="50%"
        x2={node.x}
        y2={node.y}
        class="stroke-chart-1"
        stroke-width={1 + 7 * node.weight}
        opacity={0.35 + 0.45 * node.weight}
      />
    {/each}
  </svg>
  <div
    id={centerId}
    tabindex="-1"
    title={center.detail}
    class={[
      'absolute top-1/2 left-1/2 flex -translate-1/2 flex-col items-center justify-center gap-1 rounded-full bg-primary p-2 text-center text-primary-foreground ring-4 ring-primary/25 ring-offset-4 ring-offset-chart-background',
      narrow ? 'size-24 text-xs' : 'size-28 text-sm',
    ]}
  >
    <strong class="max-w-full leading-tight wrap-anywhere">{center.label}</strong>
    <span class="font-medium">{center.value.toLocaleString()}</span>
  </div>
  {#each nodes as node (node.id)}
    <div
      class="absolute -translate-1/2 focus-within:z-10"
      style:left={node.x}
      style:top={node.y}
      style:width={node.size + 'px'}
      style:height={node.size + 'px'}
    >
      <Button
        variant="ghost"
        size="auto"
        title={node.detail}
        aria-label={node.detail}
        class={[
          'group relative size-full rounded-full border-2 bg-popover p-0 font-bold text-popover-foreground ring-4 ring-chart-background hover:border-primary hover:bg-primary hover:text-primary-foreground focus-visible:outline-offset-4',
          node.weight === 1 ? 'border-chart-2' : 'border-chart-1',
          node.value >= 10000 ? 'text-[11px]' : 'text-xs',
        ]}
        onclick={(event) => choose(event, node.id)}
      >
        {node.value.toLocaleString()}
        <span
          class={[
            'absolute top-full mt-1 text-center font-semibold whitespace-normal text-foreground group-hover:text-primary',
            narrow ? 'w-24 text-xs' : 'w-28 text-[13px] leading-4',
          ]}
        >
          <span class="rounded bg-chart-background px-0.5 box-decoration-clone">{node.label}</span>
        </span>
      </Button>
    </div>
  {/each}
</div>
