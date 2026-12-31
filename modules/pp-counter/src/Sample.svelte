<script lang="ts">
  import { PreviewFrame } from '@osu-toolbox/ui';
  import { preview, type Counter } from './counters';
  import { animate, animated } from './counter.js';
  import background from './valley.svg';
  let { counter, compact = false }: { counter: Counter; compact?: boolean } = $props();
  let canvas = $state<HTMLCanvasElement>();
  $effect(() => {
    const node = canvas;
    if (!node) return;
    const selected = counter;
    const paint = () => preview(node, selected, compact);
    if (!compact && animated(selected.id)) return animate(paint);
    paint();
  });
</script>

<PreviewFrame
  label={counter.name + ' sample preview'}
  bind:canvas
  {background}
  dim={compact ? 0.15 : 0}
  ratio={compact ? 1200 / 380 : 16 / 9}
/>
