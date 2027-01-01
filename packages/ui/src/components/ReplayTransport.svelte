<script lang="ts">
  import { Button } from './ui/button';
  import Icon from './Icon.svelte';
  import RangeValue from './RangeValue.svelte';
  import { groupMarkers, type ReplayMarker } from './replay-markers';
  let {
    playing,
    auto = false,
    minimal = false,
    position,
    duration,
    format,
    markers,
    seek,
    toggle,
    step,
    move,
    volume,
    seekBar = false,
    previous = true,
    next = true,
  }: {
    playing: boolean;
    auto?: boolean;
    minimal?: boolean;
    position: number;
    duration: number;
    format: (time: number, precise?: boolean) => string;
    markers: ReplayMarker[];
    seek: (n: number) => void;
    toggle: () => void;
    step: (dir: -1 | 1) => void;
    move: (dir: -1 | 1) => void;
    seekBar?: boolean;
    volume?: { value: number; set: (n: number) => void };
    previous?: boolean;
    next?: boolean;
  } = $props();
  let width = $state(0);
  const groups = $derived(volume || seekBar ? groupMarkers(markers, duration, width) : []);
  let last = $state.raw<{ markers: ReplayMarker[]; index: number }>();
</script>

<div class="transport" class:windowed={!!volume || seekBar} class:seekbar={seekBar && !volume}>
  <div class="buttons">
    {#if !minimal}
      <Button
        size="sm"
        variant="ghost"
        aria-label="Prev event"
        title="Previous miss or break"
        disabled={!markers.length}
        onclick={() => move(-1)}
      >
        <Icon name="SkipBack" /><span>Prev event</span>
      </Button>
      <Button
        size="icon-sm"
        variant="ghost"
        aria-label={auto ? 'Previous Auto frame' : 'Previous recorded frame'}
        title="Previous frame"
        disabled={!previous}
        onclick={() => step(-1)}
      >
        <Icon name="StepBack" />
      </Button>
    {/if}
    <Button aria-label={playing ? 'Pause' : 'Play'} onclick={toggle}>
      <Icon name={playing ? 'Pause' : 'Play'} /><span>{playing ? 'Pause' : 'Play'}</span>
    </Button>
    {#if !minimal}
      <Button
        size="icon-sm"
        variant="ghost"
        aria-label={auto ? 'Next Auto frame' : 'Next recorded frame'}
        title="Next frame"
        disabled={!next}
        onclick={() => step(1)}
      >
        <Icon name="StepForward" />
      </Button>
      <Button
        size="sm"
        variant="ghost"
        aria-label="Next event"
        title="Next miss or break"
        disabled={!markers.length}
        onclick={() => move(1)}
      >
        <span>Next event</span><Icon name="SkipForward" />
      </Button>
    {/if}
  </div>
  <div class="time">
    <RangeValue
      label="Replay position"
      unit="time"
      value={position}
      max={duration}
      step={1}
      set={seek}
    />
    <span>/ {format(duration, false)}</span>
  </div>
  {#if volume || seekBar}
    <div class="rail" class:marked={markers.length > 0} bind:clientWidth={width}>
      <input
        type="range"
        min="0"
        max={duration}
        step="1"
        aria-label="Seek"
        aria-valuetext={format(position) + ' of ' + format(duration, false)}
        class="w-full min-w-0 accent-primary cursor-pointer"
        disabled={duration <= 0}
        value={position}
        oninput={(e) => seek(e.currentTarget.valueAsNumber)}
      />
      {#if markers.length}
        <section
          aria-label="Replay events"
          class="absolute inset-y-0 inset-x-2 pointer-events-none"
        >
          {#each groups as group (group[0])}
            {@const first = group[0]!}
            {@const current = last?.markers === markers ? group.indexOf(last.index) : -1}
            {@const index = group[(current + 1) % group.length]!}
            {@const marker = markers[index]!}
            {@const name = marker.name + ' · ' + format(marker.time)}
            {@const isBreak = marker.kind === 'break'}
            <Button
              size="icon-sm"
              variant="ghost"
              aria-label={name}
              aria-pressed={group.some((i) => Math.abs(markers[i]!.time - position) < 0.001)}
              title={name + (group.length > 1 ? ' · Click to cycle through ' + group.length : '')}
              class={[
                'pointer-events-auto absolute -translate-x-1/2 size-4 rounded-sm aria-pressed:text-background',
                isBreak
                  ? 'top-0 text-warning aria-pressed:bg-warning'
                  : 'bottom-0 text-destructive aria-pressed:bg-destructive',
              ]}
              style={'left:' +
                (100 * markers[first]!.time) / Math.max(duration, 1) +
                '%' +
                (marker.color ? ';color:' + marker.color : '')}
              onclick={() => {
                last = { index, markers };
                seek(marker.time);
              }}
            >
              <Icon name={isBreak ? 'TriangleAlert' : 'X'} size={14} />
            </Button>
          {/each}
        </section>
      {/if}
    </div>
  {/if}{#if volume}
    <div class="gain" title="Window hitsounds">
      <Icon name="Volume2" />
      <input
        type="range"
        aria-label="Window hitsounds"
        min="0"
        max="1"
        step="0.01"
        value={volume.value}
        class="min-w-0 w-full accent-primary cursor-pointer"
        oninput={(e) => volume!.set(e.currentTarget.valueAsNumber)}
      />
      <RangeValue label="Window hitsounds" value={volume.value} set={volume.set} />
    </div>
  {/if}
</div>

<style>
  .transport,
  .buttons,
  .time,
  .gain,
  .rail {
    display: flex;
    align-items: center;
    gap: 0.375rem;
    min-width: 0;
  }
  .transport {
    flex-wrap: wrap;
    font-variant-numeric: tabular-nums;
    font-size: 0.8125rem;
  }
  .time {
    white-space: nowrap;
  }
  .buttons {
    gap: 0.25rem;
  }
  .windowed {
    display: grid;
    grid-template-columns: auto auto minmax(0, 1fr) minmax(8rem, 22%);
    gap: 0.625rem;
  }
  .windowed.seekbar {
    grid-template-columns: auto auto minmax(0, 1fr);
  }
  @container (width < 39rem) {
    .windowed.seekbar {
      grid-template-columns: minmax(0, 1fr) 8rem;
    }
    .seekbar .rail {
      grid-column: 1/-1;
    }
  }
  .gain :global(svg) {
    flex: none;
  }
  .rail {
    position: relative;
  }
  .marked {
    height: 3rem;
  }
  @container (width < 65rem) {
    .transport:not(.windowed) .buttons span {
      display: none;
    }
    .transport:not(.windowed) .buttons :global(button) {
      width: 2rem;
      padding: 0;
    }
  }
  @container (width < 54rem) {
    .windowed .buttons span {
      display: none;
    }
    .windowed .buttons :global(button) {
      width: 2rem;
      padding: 0;
    }
    .windowed {
      gap: 0.375rem;
    }
  }
  @container (width < 39rem) {
    .windowed {
      grid-template-columns: minmax(0, 1fr) 8rem;
      row-gap: 0.125rem;
    }
    .windowed .time {
      justify-content: end;
      font-size: 0.75rem;
    }
    .windowed .buttons {
      gap: 0.125rem;
    }
  }
  @container (width < 21rem) {
    .windowed .time span {
      display: none;
    }
    .windowed {
      grid-template-columns: minmax(0, 1fr) 7rem;
    }
    .windowed .buttons :global(button) {
      width: 1.7rem;
    }
  }
  @media (width < 480px) {
    .buttons span {
      display: none;
    }
    .buttons :global(button) {
      width: 2rem;
      padding: 0;
    }
  }
</style>
