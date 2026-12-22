<script module lang="ts">
  export function maniaShortcut(e: KeyboardEvent, speed: number) {
    if (
      e.defaultPrevented ||
      e.altKey ||
      e.metaKey ||
      (e.target as HTMLElement)?.closest('input,textarea,select,[contenteditable]') ||
      document.querySelector('[role="dialog"][data-state="open"]')
    )
      return;
    const dir =
      e.code === 'F3' || (e.ctrlKey && ['Minus', 'NumpadSubtract'].includes(e.code))
        ? -1
        : e.code === 'F4' || (e.ctrlKey && ['Equal', 'NumpadAdd'].includes(e.code))
          ? 1
          : 0;
    if (!dir) return;
    e.preventDefault();
    return Math.max(1, Math.min(40, Math.round(speed + dir)));
  }
</script>

<script lang="ts">
  import { Button, Layout, MediaControl, LabelValue } from '@osu-toolbox/ui';
  import { defaultManiaSpeed, recordedScroll } from './mania-layout';
  import type { Replay, Beatmap } from './model';
  let {
    label = 'Mania scroll speed',
    grid = false,
    replay,
    map,
    time,
    value = $bindable(),
  }: {
    label?: string;
    grid?: boolean;
    replay: Replay;
    map: Beatmap;
    time: number;
    value?: number;
  } = $props();
  const recorded = $derived(recordedScroll(replay, map, time));
  const speed = $derived(value ?? recorded ?? defaultManiaSpeed);
</script>

<svelte:window
  onkeydown={grid
    ? undefined
    : (e) => {
        const next = maniaShortcut(e, speed);
        if (next !== undefined) value = next;
      }}
/>
<Layout kind="row">
  <MediaControl
    {label}
    min={1}
    max={40}
    step={0.1}
    unit="frame"
    bind:value={() => speed, (v) => (value = Number(v))}
  />
  <Button
    size="sm"
    variant="ghost"
    onclick={() => (value = undefined)}
    disabled={value === undefined}
    aria-label={grid ? 'Reset ' + label : undefined}
    title="Reset to the recorded speed or fallback"
  >
    {value === undefined ? (recorded === undefined ? 'Default' : 'Recorded') : 'Reset'}
  </Button>
  {#if !grid}<LabelValue size="tiny" tone="muted">F3 / F4 · Ctrl − / +</LabelValue>{/if}
</Layout>
