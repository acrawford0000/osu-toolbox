<script lang="ts">
  import { Button } from './ui/button';
  import Icon from './Icon.svelte';
  type Mark = { id: number; time: number; label: string; urgent: boolean };
  let {
    items,
    duration,
    current,
    select,
  }: {
    items: Mark[];
    duration: number;
    current: number;
    select: (id: number) => void;
  } = $props();
  let width = $state(0);
  let end = $derived(Math.max(1000, duration, items.at(-1)?.time ?? 0));
  let groups = $derived.by(() => {
    const groups: Mark[][] = [];
    const spacing = 90 / Math.max(width - 84, 1);
    for (const mark of items) {
      const group = groups.at(-1);
      if (group && (Math.max(0, mark.time) - Math.max(0, group[0]!.time)) / end < spacing)
        group.push(mark);
      else groups.push([mark]);
    }
    return groups;
  });
  function stamp(ms: number, full = false) {
    const t = Math.abs(Math.trunc(ms));
    return (
      (ms < 0 ? '−' : '') +
      String(Math.floor(t / 60000)).padStart(2, '0') +
      ':' +
      String(Math.floor(t / 1000) % 60).padStart(2, '0') +
      (full ? ':' + String(t % 1000).padStart(3, '0') : '')
    );
  }
</script>

<div bind:clientWidth={width} class="min-w-0 px-11" role="group" aria-label="Timeline markers">
  <div class="relative h-28">
    <div class="absolute top-1/2 inset-x-0 border-t border-muted-foreground"></div>
    {#each Array.from({ length: 25 }, (_, i) => i) as i (i)}
      <span
        class={[
          'absolute top-1/2 -translate-y-1/2 border-l border-muted-foreground/65',
          i % 6 === 0 ? 'h-7' : 'h-2',
        ]}
        style:left={(i / 24) * 100 + '%'}
      ></span>
      {#if i % 6 === 0 && (width > 390 || i % 12 === 0)}
        <span
          class="absolute bottom-0 -translate-x-1/2 text-xs tabular-nums text-muted-foreground"
          style:left={(i / 24) * 100 + '%'}
        >
          {stamp((end * i) / 24)}
        </span>
      {/if}
    {/each}
    {#each groups as group (group[0]!.id)}
      {@const selected = group.findIndex((x) => x.id === current)}
      {@const point = group[Math.max(0, selected)]!}
      {@const count = group.length}
      <div
        class="absolute top-2 -translate-x-1/2"
        style:left={(Math.max(0, group[0]!.time) / end) * 100 + '%'}
      >
        <Button
          size="auto"
          variant="ghost"
          class="flex flex-col h-[5.6rem] gap-2.5 font-semibold text-xs tabular-nums aria-pressed:bg-accent aria-pressed:ring-1 aria-pressed:ring-primary"
          aria-label={stamp(point.time, true) +
            ' ' +
            point.label +
            (count > 1 ? ' · ' + count + ' nearby, cycle' : '')}
          aria-pressed={selected >= 0}
          onclick={() => select(group[(selected + 1) % count]!.id)}
        >
          <span class={point.urgent ? 'text-destructive' : 'text-warning'}>
            {stamp(point.time, true)}
          </span>
          <span
            class={['rounded-full bg-card p-1', point.urgent ? 'text-destructive' : 'text-warning']}
          >
            <Icon name={point.urgent ? 'CircleAlert' : 'TriangleAlert'} size={18} />
          </span>
          <span class="truncate max-w-20">{count > 1 ? count + ' nearby' : point.label}</span>
        </Button>
      </div>
    {/each}
  </div>
</div>
