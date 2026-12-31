<script lang="ts">
  import { PreviewFrame } from '@osu-toolbox/ui';
  import type { Host } from './host';
  import type { Counter } from './counters';
  import { draw, play, sample } from './counter.js';
  let { host, counter }: { host: Host; counter: Counter } = $props();
  let canvas = $state<HTMLCanvasElement>();
  $effect(() => {
    if (!canvas) return;
    canvas.width = counter.width;
    canvas.height = counter.height;
    if (host.native) return play(canvas, counter.id, undefined, host.ready);
    const ctx = canvas.getContext('2d');
    if (ctx) draw(ctx, counter.id, sample);
    document.title = 'Sample · ' + counter.name;
  });
  function act(command: string) {
    if (host.native)
      void host.gesture(command).catch(() => {
        document.title = 'Use PP Counter in Toolbox to manage this overlay';
      });
    else if (command === 'close') window.close();
  }
  function keyboard(event: KeyboardEvent) {
    const key = event.key;
    if (key === 'ContextMenu' || (event.shiftKey && key === 'F10')) {
      event.preventDefault();
      act('menu');
    } else if (key === 'Escape') act('close');
    else if (['ArrowLeft', 'ArrowUp', 'ArrowRight', 'ArrowDown'].includes(key)) {
      event.preventDefault();
      act(key.slice(5).toLowerCase());
    }
  }
</script>

<svelte:window
  onkeydown={keyboard}
  oncontextmenu={(event) => {
    if (host.native) {
      event.preventDefault();
      act('menu');
    }
  }}
  onmousedown={(event) => {
    if (event.button === 0) act('drag');
  }}
/>
<PreviewFrame fullscreen label={counter.name + ' PP counter'} bind:canvas />
