<script lang="ts">
  import { onDestroy } from 'svelte';
  import { Button, LabelValue, Layout, Note } from '@osu-toolbox/ui';
  import { invoke, isTauri } from '@tauri-apps/api/core';

  let { enabled = $bindable(false) }: { enabled?: boolean } = $props();
  const desktop = isTauri();
  let url = $state('');
  let busy = $state(false);
  let reveal = $state(false);
  let status = $state('');
  let session = '';
  let sequence = 0;
  let lastSent = 0;
  let encoding = false;
  let heartbeat: number | undefined;

  async function start() {
    if (busy || session) return;
    busy = true;
    status = '';
    const id = crypto.randomUUID();
    session = id;
    try {
      const address = await invoke<string>('obs_start', { session: id });
      if (id !== session) {
        await invoke('obs_stop', { session: id });
        return;
      }
      url = address;
      enabled = true;
      heartbeat = window.setInterval(() => {
        if (performance.now() - lastSent > 3000) clear();
      }, 4000);
    } catch {
      if (session === id) {
        session = '';
        status = 'Could not start the local browser source. Try again.';
      }
    } finally {
      busy = false;
    }
  }

  async function stop() {
    const id = session;
    if (!id) return;
    session = '';
    sequence++;
    lastSent = 0;
    window.clearInterval(heartbeat);
    enabled = false;
    url = '';
    reveal = false;
    status = '';
    try {
      await invoke('obs_stop', { session: id });
    } catch {
      if (!session) status = 'The local source lost its connection and will expire automatically.';
    }
  }

  function failed(id: string) {
    if (session !== id) return;
    void stop();
    status = 'The browser source stopped. Start again and replace its URL in OBS.';
  }

  export function clear() {
    if (!session || !url) return;
    const id = session;
    const frame = ++sequence;
    void invoke('obs_clear', { session: id, sequence: frame }).catch(() => failed(id));
  }

  // Take only the post-mask public canvas. Drop frames under backpressure and
  // invalidate pending JPEG work immediately on a new take or privacy change.
  export async function picture(canvas: HTMLCanvasElement) {
    if (!session || !url || encoding) return;
    const id = session;
    const frame = ++sequence;
    encoding = true;
    try {
      const image = await new Promise<Blob | null>((resolve) =>
        canvas.toBlob(resolve, 'image/jpeg', 0.84),
      );
      if (!image) throw new Error('Image unavailable');
      const bytes = await image.arrayBuffer();
      if (session !== id || sequence !== frame) return;
      await invoke('obs_frame', bytes, {
        headers: { 'x-obs-session': id, 'x-obs-frame': String(frame) },
      });
      if (session === id && sequence === frame) lastSent = performance.now();
    } catch {
      if (sequence === frame) failed(id);
    } finally {
      encoding = false;
    }
  }

  async function copy() {
    const address = url;
    try {
      await navigator.clipboard.writeText(address);
      if (address === url) status = 'Browser source URL copied.';
    } catch {
      if (address === url) {
        reveal = true;
        status = 'Select and copy the URL below.';
      }
    }
  }

  onDestroy(() => void stop());
</script>

{#if desktop}
  <Layout kind="row">
    {#if url}
      <LabelValue tone="positive">OBS browser source on</LabelValue>
      <Button variant="outline" size="sm" onclick={copy}>Copy URL</Button>
      <Button variant="ghost" size="sm" aria-expanded={reveal} onclick={() => (reveal = !reveal)}>
        {reveal ? 'Hide URL' : 'Show URL'}
      </Button>
      <Button variant="secondary" size="sm" onclick={stop}>Stop browser source</Button>
      <Note>Local video only · 1920 × 1080 · Keep this session URL private.</Note>
    {:else}
      <Button variant="outline" size="sm" onclick={start} disabled={busy}>
        {busy ? 'Starting…' : 'Start OBS browser source'}
      </Button>
      <Note>Local video only. The source stays transparent until you show a scene.</Note>
    {/if}
    {#if status}<Note live>{status}</Note>{/if}
  </Layout>
  {#if reveal && url}
    <LabelValue size="small">{url}</LabelValue>
  {/if}
{/if}
