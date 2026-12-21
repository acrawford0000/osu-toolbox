<script lang="ts">
  import { Button, Layout, MediaControl, LabelValue } from '@osu-toolbox/ui';
  import { defaultManiaSpeed, recordedScroll } from './mania-layout';
  import type { Replay, Beatmap } from './model';
  let {
    replay,
    map,
    time,
    value = $bindable(),
  }: { replay: Replay; map: Beatmap; time: number; value?: number } = $props();
  const recorded = $derived(recordedScroll(replay, map, time));
  const speed = $derived(value ?? recorded ?? defaultManiaSpeed);
  function key(e: KeyboardEvent) {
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
    value = Math.max(1, Math.min(40, Math.round(speed + dir)));
  }
</script>

<svelte:window onkeydown={key} />
<Layout kind="row">
  <MediaControl
    label="Mania scroll speed"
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
    title="Reset this window to the recorded speed or fallback"
  >
    {value === undefined ? (recorded === undefined ? 'Default' : 'Recorded') : 'Reset'}
  </Button>
  <LabelValue size="tiny" tone="muted">F3 / F4 · Ctrl − / +</LabelValue>
</Layout>
