<script lang="ts">
  import { PreviewFrame } from '@osu-toolbox/ui';
  import type { Counter } from './counters';
  import { animate, animated, draw, sample } from './counter.js';
  let { counter }: { counter: Counter } = $props();
  let canvas = $state<HTMLCanvasElement>();
  $effect(() => {
    if (!canvas) return;
    canvas.width = counter.width;
    canvas.height = counter.height;
    const ctx = canvas.getContext('2d');
    const node = canvas,
      id = counter.id;
    const render = () => {
      if (ctx) {
        ctx.clearRect(0, 0, node.width, node.height);
        draw(ctx, id, sample);
      }
    };
    render();
    document.title = 'Sample · ' + counter.name;
    if (animated(id)) return animate(render);
  });
</script>

<svelte:window
  onkeydown={(event) => {
    if (event.key === 'Escape') window.close();
  }}
/>
<PreviewFrame fullscreen label={counter.name + ' PP counter'} bind:canvas />
