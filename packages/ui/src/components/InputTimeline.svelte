<script module lang="ts">
  export type Lane = {
    channel: number;
    label: string;
    slot: string;
    color: string;
    slotColor?: string;
    segments: { start: number; end: number }[];
  };
</script>

<script lang="ts">
  import InputBars from './InputBars.svelte';
  let {
    lanes,
    position,
    format,
    dense = false,
  }: {
    lanes: Lane[];
    position: number;
    format: (t: number, precise?: boolean) => string;
    dense?: boolean;
  } = $props();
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
  const slots = $derived(Array.from(new Map(lanes.map((l) => [l.slot, l.slotColor ?? l.color]))));
</script>

<div class:dense class="lane-grid border-t pt-2" role="group" aria-label="Inputs · 4 seconds">
  {#if !dense}<div class="flex flex-wrap items-center gap-x-2 text-muted-foreground">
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
  {/if}{#each groups as [channel, tracks] (channel)}
    {@const label = [...new Set(tracks.map((t) => t.label))].join(' / ')}
    <span class="truncate">{label}</span>
    <div class="lane" role="group" aria-label={label}>
      {#each tracks as lane (lane.slot)}
        <div class="track" role="group" aria-label={lane.slot + ' · ' + lane.label}>
          {#if lane.segments.length > 96 && /^#[0-9a-f]{6}(?:[0-9a-f]{2})?$/i.test(lane.color)}
            <InputBars {lane} />
          {:else}
            {#each lane.segments as bar, i (i)}<i
                style:background={lane.color}
                style:left={bar.start + '%'}
                style:width={bar.end - bar.start + '%'}
              ></i>{/each}{/if}
        </div>
      {/each}
    </div>
  {/each}
</div>

<style>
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

  .lane-grid.dense {
    grid-template-columns: 3.2rem minmax(0, 1fr);
    padding-top: 0.25rem;
    gap: 0.12rem 0.3rem;
    font-size: 0.69rem;
  }
  .dense .lane {
    min-height: 0.68rem;
  }
  .dense .track {
    height: 0.54rem;
  }
  @media (max-width: 520px) {
    .lane-grid {
      font-size: 0.625rem;
    }
  }
</style>
