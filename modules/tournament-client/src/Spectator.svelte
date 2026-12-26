<script lang="ts">
  import { onMount } from 'svelte';
  import { Scoreboard, LabelValue, PreviewFrame } from '@osu-toolbox/ui';
  import type { Box } from './studio';
  import type { Frame } from './output';
  let { session }: { session: string } = $props();
  let frame = $state.raw<Frame>();
  let surface = $state<HTMLCanvasElement>();
  let playing = $state(false);
  onMount(() => {
    const channel = new BroadcastChannel('scoreboard-' + session);
    let last = 0;
    let lastPicture = 0;
    let chat: Box | undefined;
    channel.onmessage = ({ data }) => {
      // Cover the last displayed chat immediately, even if the next frame stalls.
      if (data === 'hide-chat') {
        if (surface && chat) {
          const { width, height } = surface;
          surface
            .getContext('2d')
            ?.clearRect(
              Math.floor(chat.x * width) - 2,
              Math.floor(chat.y * height) - 2,
              Math.ceil(chat.width * width) + 4,
              Math.ceil(chat.height * height) + 4,
            );
        }
        return;
      }
      if (data === 'score-only') {
        playing = false;
        return;
      }
      if (typeof ImageBitmap !== 'undefined' && data?.image instanceof ImageBitmap) {
        const image: ImageBitmap = data.image;
        try {
          if (
            !surface ||
            !frame?.board ||
            frame.board.phase !== data.phase ||
            (frame.board.phase !== 'Live' && data.titleScreen !== true)
          )
            return;
          if (surface.width !== image.width || surface.height !== image.height) {
            surface.width = image.width;
            surface.height = image.height;
          }
          const ctx = surface.getContext('2d', { alpha: false });
          if (!ctx) return;
          ctx.drawImage(image, 0, 0);
          chat = data.chat;
          lastPicture = Date.now();
          playing = true;
          channel.postMessage({ painted: data.sequence });
        } finally {
          image.close();
        }
        return;
      }
      if (!data || typeof data.theme !== 'string') return;
      last = Date.now();
      if (frame?.board?.phase !== data.board?.phase) playing = false;
      frame = data;
      const root = document.documentElement;
      root.dataset.theme = data.theme;
      root.dataset.scheme = data.scheme;
    };
    function request() {
      if (Date.now() - last > 10000) frame = undefined;
      if (!frame || Date.now() - lastPicture > 2500) playing = false;
      channel.postMessage('ready');
    }
    request();
    const timer = setInterval(request, 2000);
    const leave = () => channel.postMessage('closed');
    window.addEventListener('pagehide', leave);
    return () => {
      window.removeEventListener('pagehide', leave);
      leave();
      clearInterval(timer);
      channel.close();
    };
  });
</script>

<main>
  <div hidden={!playing}>
    <PreviewFrame fullscreen label="Live gameplay" bind:canvas={surface} />
  </div>
  {#if playing}
    <!-- The composite includes the current team scores. -->
  {:else if frame?.board}<Scoreboard board={frame.board} large />
  {:else}<LabelValue size="headline">
      {frame ? 'Waiting for a match' : 'Waiting for the operator'}
    </LabelValue>{/if}
</main>
