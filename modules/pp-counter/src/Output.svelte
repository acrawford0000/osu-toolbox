<script lang="ts">
  import { PreviewFrame } from '@osu-toolbox/ui';
  import type { Host } from './host';
  import type { Counter } from './counters';
  import { animate, animated, draw, play, sample } from './counter.js';
  let { host, counter }: { host: Host; counter: Counter } = $props();
  let canvas = $state<HTMLCanvasElement>();
  $effect(() => {
    if (!canvas) return;
    canvas.width = counter.width;
    canvas.height = counter.height;
    if (host.native) return play(canvas, counter.id, undefined, host.ready);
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
