<script lang="ts">
  import { devicePixelRatio } from 'svelte/reactivity/window';
  import type { Lane } from './InputTimeline.svelte';

  let { lane }: { lane: Lane } = $props();
  let canvas: HTMLCanvasElement;
  let size = $state<DOMRectReadOnly>();
  $effect(() => {
    if (!size?.width || !size.height) return;
    const ratio = devicePixelRatio.current ?? 1;
    const width = Math.round(size.width * ratio);
    const height = Math.round(size.height * ratio);
    if (canvas.width !== width) canvas.width = width;
    if (canvas.height !== height) canvas.height = height;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.setTransform(width / size.width, 0, 0, height / size.height, 0, 0);
    ctx.clearRect(0, 0, size.width, size.height);
    ctx.fillStyle = lane.color;
    // Match the sparse bars, including their one CSS pixel minimum.
    for (const bar of lane.segments) {
      ctx.beginPath();
      ctx.roundRect(
        (bar.start * size.width) / 100,
        0,
        Math.max(1, ((bar.end - bar.start) * size.width) / 100),
        size.height,
        1,
      );
      ctx.fill();
    }
  });
</script>

<canvas
  aria-hidden="true"
  class="absolute inset-0 size-full"
  bind:this={canvas}
  bind:contentRect={size}
></canvas>
