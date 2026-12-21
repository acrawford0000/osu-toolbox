<script lang="ts">
  import { Button } from './ui/button';
  import Icon from './Icon.svelte';
  import MediaControl from './MediaControl.svelte';
  let {
    a,
    b,
    duration,
    position,
    initial,
    suggestion,
    target = 'B',
    apply,
    cancel,
  }: {
    a: readonly number[];
    b: readonly number[];
    duration: number;
    position: number;
    initial: number;
    suggestion: number;
    target?: string;
    apply: (shift: number) => void;
    cancel: () => void;
  } = $props();
  // A dialog creates a fresh draft on each open. Playback can continue
  // without moving the editor underneath the pointer.
  import { untrack } from 'svelte';
  let offset = $state(untrack(() => initial));
  let span = $state(untrack(() => Math.min(16000, duration)));
  let center = $state(untrack(() => Math.min(duration, Math.max(0, position))));
  const range = $derived(Math.max(1, Math.ceil(duration)));
  function move(n: number) {
    if (Number.isFinite(n)) offset = Math.round(Math.min(range, Math.max(-range, n)));
  }
  const start = $derived(Math.max(0, Math.min(duration - span, center - span / 2)));
  function trace(peaks: readonly number[], shift: number) {
    const scale = peaks.length / duration;
    let path = '';
    for (let i = 0; i < 600; i++) {
      const at = (start + shift + (i * span) / 600) * scale;
      const end = Math.min(peaks.length, Math.ceil(at + (span / 600) * scale));
      let peak = 0;
      for (let j = Math.max(0, Math.floor(at)); j < end; j++) peak = Math.max(peak, peaks[j] ?? 0);
      const h = Math.round(peak * 27);
      path += 'M' + i + ' ' + (30 - h) + 'v' + 2 * h;
    }
    return path;
  }
  let drag: { x: number; offset: number; id: number } | undefined;
  function key(e: KeyboardEvent) {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    e.preventDefault();
    e.stopPropagation();
    move(offset + (e.key === 'ArrowLeft' ? 1 : -1) * (e.shiftKey ? 10 : 1));
  }
</script>

<div class="grid min-w-0 gap-4">
  {#if a.length && b.length}
    <div class="flex flex-wrap items-center justify-between gap-2">
      <span class="text-sm font-medium tabular-nums">
        {(start / 1000).toFixed(2)}s – {((start + span) / 1000).toFixed(2)}s
      </span>
      <div class="flex gap-1">
        <Button
          variant="outline"
          size="sm"
          onclick={() => (center = Math.min(duration, Math.max(0, position)))}
        >
          At playhead
        </Button>
        <Button
          variant="outline"
          size="icon-sm"
          aria-label="Zoom out waveforms"
          disabled={span >= duration}
          onclick={() => (span = Math.min(duration, span * 2))}
        >
          <Icon name="Minus" />
        </Button>
        <Button
          variant="outline"
          size="icon-sm"
          aria-label="Zoom in waveforms"
          disabled={span <= 1000}
          onclick={() => (span = Math.max(1000, span / 2))}
        >
          <Icon name="Plus" />
        </Button>
      </div>
    </div>
    <div class="relative grid gap-1 rounded-lg border bg-field p-2 text-xs">
      <span>A · Music</span>
      <svg
        class="h-16 w-full text-primary"
        aria-hidden="true"
        viewBox="0 0 600 60"
        preserveAspectRatio="none"
      >
        <path d={trace(a, 0)} stroke="currentColor" />
      </svg>
      <span>{target} · Drag to align</span>
      <div
        role="slider"
        tabindex="0"
        aria-label={'Drag waveform ' + target}
        aria-valuetext={offset + ' milliseconds'}
        aria-valuemin={-range}
        aria-valuemax={range}
        aria-valuenow={offset}
        class="cursor-grab touch-none rounded-md outline-offset-2 focus-visible:outline-2 focus-visible:outline-ring active:cursor-grabbing"
        onkeydown={key}
        onpointerdown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId);
          drag = { id: e.pointerId, x: e.clientX, offset };
        }}
        onpointermove={(e) => {
          if (drag && drag.id === e.pointerId)
            move(drag.offset - ((e.clientX - drag.x) * span) / e.currentTarget.clientWidth);
        }}
        onlostpointercapture={() => (drag = undefined)}
      >
        <svg
          class="h-16 w-full text-foreground"
          aria-hidden="true"
          viewBox="0 0 600 60"
          preserveAspectRatio="none"
        >
          <path d={trace(b, offset)} stroke="currentColor" />
        </svg>
      </div>
      <div
        class="pointer-events-none absolute inset-y-2 left-1/2 border-l border-dashed border-foreground/70"
      ></div>
    </div>
    <MediaControl
      label="Inspect song at"
      min={0}
      max={duration}
      step={1}
      unit="time"
      bind:value={center}
    />
  {/if}
  <div class="flex flex-wrap items-end gap-2">
    <label class="grid gap-1 text-sm font-medium">
      {target} offset (ms)
      <input
        type="number"
        class="h-9 w-36 rounded-lg border border-input bg-field px-2 tabular-nums"
        min={-range}
        max={range}
        step="1"
        bind:value={offset}
      />
    </label>
    {#each [-10, -1, 1, 10] as delta (delta)}
      <Button size="sm" variant="outline" onclick={() => move((offset ?? 0) + delta)}>
        {delta > 0 ? '+' : ''}{delta}
      </Button>
    {/each}
    <Button size="sm" variant="ghost" onclick={() => move(0)}>Zero</Button>
    <Button size="sm" variant="ghost" onclick={() => move(suggestion)}>
      Suggested · {suggestion} ms
    </Button>
  </div>
  <p class="text-sm text-muted-foreground">
    A positive offset advances {target}. Drag {target} to the left to make its notes arrive earlier. Check
    the beginning and end for drift.
  </p>
  <div class="flex justify-end gap-2">
    <Button variant="outline" onclick={cancel}>Cancel</Button>
    <Button
      disabled={!Number.isInteger(offset) || Math.abs(offset) > range}
      onclick={() => apply(offset)}
    >
      Apply offset
    </Button>
  </div>
</div>
