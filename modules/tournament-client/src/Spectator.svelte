<script lang="ts">
  import { onMount } from 'svelte';
  import { Scoreboard, LabelValue } from '@osu-toolbox/ui';
  import type { Frame } from './output';
  let { session }: { session: string } = $props();
  let frame = $state.raw<Frame>();
  onMount(() => {
    const channel = new BroadcastChannel('scoreboard-' + session);
    let last = 0;
    channel.onmessage = ({ data }: { data: Frame }) => {
      if (!data || typeof data.theme !== 'string') return;
      last = Date.now();
      frame = data;
      const root = document.documentElement;
      root.dataset.theme = data.theme;
      root.dataset.scheme = data.scheme;
    };
    function request() {
      if (Date.now() - last > 10000) frame = undefined;
      channel.postMessage('ready');
    }
    request();
    const timer = setInterval(request, 2000);
    return () => {
      clearInterval(timer);
      channel.close();
    };
  });
</script>

<main>
  {#if frame?.board}<Scoreboard board={frame.board} large />
  {:else}<LabelValue size="headline">
      {frame ? 'Waiting for a match' : 'Waiting for the operator'}
    </LabelValue>{/if}
</main>
