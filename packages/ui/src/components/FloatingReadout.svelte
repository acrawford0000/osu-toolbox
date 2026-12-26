<script lang="ts">
  import type { Snippet } from 'svelte';

  let {
    opaque = false,
    label,
    x,
    y,
    move,
    children,
  }: {
    opaque?: boolean;
    label: string;
    x: number;
    y: number;
    move: (x: number, y: number) => void;
    children: Snippet;
  } = $props();

  let panel: HTMLDivElement;
  const clamp = (n: number) => Math.max(0, Math.min(1, n));
  let drag = $state<{ id: number; dx: number; dy: number; x: number; y: number }>();
  // Matching percentages of the stage and panel keep both edges in bounds on resize.
  const left = $derived((drag?.x ?? x) * 100 + '%');
  const top = $derived((drag?.y ?? y) * 100 + '%');

  function start(e: PointerEvent & { currentTarget: HTMLButtonElement }) {
    if (e.button !== 0 || drag) return;
    const box = panel.getBoundingClientRect();
    e.currentTarget.setPointerCapture(e.pointerId);
    drag = { id: e.pointerId, dx: e.clientX - box.left, dy: e.clientY - box.top, x, y };
  }
  function slide(e: PointerEvent) {
    if (!drag || drag.id !== e.pointerId) return;

    const stage = panel.parentElement!.getBoundingClientRect();
    const width = stage.width - panel.offsetWidth;
    const height = stage.height - panel.offsetHeight;
    if (width > 0) drag.x = clamp((e.clientX - stage.left - drag.dx) / width);
    if (height > 0) drag.y = clamp((e.clientY - stage.top - drag.dy) / height);
  }
  function finish(e: PointerEvent) {
    if (drag?.id !== e.pointerId) return;
    move(drag.x, drag.y);
    drag = undefined;
  }
  function nudge(e: KeyboardEvent) {
    const dx = Number(e.key === 'ArrowRight') - Number(e.key === 'ArrowLeft');
    const dy = Number(e.key === 'ArrowDown') - Number(e.key === 'ArrowUp');
    if (!dx && !dy) return;
    e.preventDefault();
    const step = e.shiftKey ? 0.1 : 0.01;
    move(clamp(x + dx * step), clamp(y + dy * step));
  }
</script>

<div
  bind:this={panel}
  class="panel"
  class:opaque
  style:left
  style:top
  style:translate={'-' + left + ' -' + top}
>
  <div class="content">
    {@render children()}
    <button
      type="button"
      data-grid-move
      aria-label={'Move ' + label}
      title="Drag or use arrow keys to move"
      onpointerdown={start}
      onpointermove={slide}
      onlostpointercapture={finish}
      onkeydown={nudge}
    ></button>
  </div>
</div>

<style>
  .panel {
    pointer-events: auto;
    position: absolute;
    z-index: 1;
    width: min(18rem, 48%);
    max-height: 100%;
    overflow: auto;
    background: color-mix(in srgb, var(--card) 88%, transparent);
    border-radius: var(--radius);
  }
  .panel.opaque {
    background: var(--card);
    border: 1px solid var(--border);
    box-shadow: var(--shadow-md);
  }
  .panel:focus-within {
    z-index: 2;
    outline: 2px solid var(--ring);
    outline-offset: -2px;
  }
  .content {
    position: relative;
    padding: 0.5rem;
  }
  button {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    background: transparent;
    border: 0;
    touch-action: none;
    cursor: grab;
  }
  button:active {
    cursor: grabbing;
  }
</style>
