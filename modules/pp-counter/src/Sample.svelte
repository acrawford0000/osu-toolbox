<script lang="ts">
  import { PreviewFrame } from '@osu-toolbox/ui';
  import { preview, type Counter } from './counters';
  import background from './valley.svg';
  let { counter, compact = false }: { counter: Counter; compact?: boolean } = $props();
  let canvas = $state<HTMLCanvasElement>();
  $effect(() => {
    if (canvas) preview(canvas, counter, compact);
  });
</script>

<PreviewFrame
  label={counter.name + ' sample preview'}
  bind:canvas
  {background}
  dim={compact ? 0.15 : 0}
  ratio={compact ? 1200 / 380 : 16 / 9}
/>
