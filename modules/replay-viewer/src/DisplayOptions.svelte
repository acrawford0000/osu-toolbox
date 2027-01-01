<script lang="ts">
  import { onMount } from 'svelte';
  import {
    Checkbox,
    Layout,
    Icon,
    MediaControl,
    LabelValue as Text,
    Select,
    Note,
  } from '@osu-toolbox/ui';
  import type { Player } from './player.svelte';
  import { replayAcceleration, sharedAvailable, accelerationChoice } from './gpu';
  import RenderQuality from './RenderQuality.svelte';
  let {
    p,
    workerStatus,
    children,
  }: {
    children?: import('svelte').Snippet;
    workerStatus?: () => string;
    p: Pick<
      Player,
      'quality' | 'dim' | 'acceleration' | 'cursorSize' | 'trails' | 'flyingNotes' | 'background'
    > & {
      hasTaiko?: boolean;
      supportsUnlimited?: boolean;
      unlimited?: boolean;
      replay?: { mode: number } | null;
    };
  } = $props();
  let stats = $state.raw(replayAcceleration());
  let workers = $state('');
  onMount(() => {
    const refresh = () => {
      stats = replayAcceleration();
      workers = workerStatus?.() ?? '';
    };
    refresh();
    const id = setInterval(refresh, 1000);
    return () => clearInterval(id);
  });
</script>

<Layout kind="compact">
  <Layout kind="line"><Icon name="Eye" /><Text>Display</Text></Layout>
  <RenderQuality {p} />
  <Select
    label="Renderer"
    options={[
      { label: 'Automatic · Recommended', value: 'auto' },
      ...(sharedAvailable
        ? [
            { label: 'WebGPU · Modern GPUs', value: 'webgpu' },
            { label: 'WebGL 2 · Wider support', value: 'shared-gl' },
            { label: 'Canvas + effects · Classic', value: 'legacy' },
          ]
        : []),
      { label: 'Canvas 2D · Most compatible', value: 'canvas' },
    ]}
    bind:value={() => p.acceleration, (v) => (p.acceleration = accelerationChoice(v))}
  />
  <Note>
    {#if p.acceleration === 'auto'}
      {sharedAvailable
        ? 'Tries WebGPU → WebGL 2 → Canvas 2D, in that order.'
        : 'Uses Canvas 2D with WebGL 2 effects when available.'}
    {:else if p.acceleration === 'webgpu'}
      Tries WebGPU for demanding replays. Skips WebGL 2 if it fails.
    {:else if p.acceleration === 'shared-gl'}
      Skips WebGPU. Try this if playback flickers or stalls.
    {:else if p.acceleration === 'legacy'}
      Uses the classic Canvas playfield with WebGL 2 effects when available.
    {:else}
      Skips GPU effects. Try this if graphics are missing.
    {/if}
    {#if workers}
      {workers}
    {:else if stats.shared === 'loading'}
      Preparing renderer…
    {:else if stats.shared === 'fallback'}
      Using Canvas 2D for this play.
    {:else if stats.shared}
      Active · {stats.renderer}
    {:else if stats.status === 'webgl2'}
      Active · Canvas 2D with WebGL 2 effects
    {/if}
  </Note>
  {#if p.supportsUnlimited}
    <Checkbox
      label="Unlimited FPS"
      description="Renders independent playfields between display refreshes. Uses more GPU power. Combined views and unsupported workers stay refresh synced."
      bind:checked={() => !!p.unlimited, (value) => (p.unlimited = value)}
    />
  {/if}
  <MediaControl label="Background dim" editable bind:value={p.dim} />
  {#if !p.background}<Note>No background image available for this map.</Note>{/if}
  {#if p.replay?.mode === 1 || p.hasTaiko}
    <Checkbox
      label="Flying notes"
      description="Send taiko notes upwards after a successful hit."
      bind:checked={p.flyingNotes}
    />
  {/if}
  {#if p.replay?.mode === 0 || p.replay?.mode === 2}
    <MediaControl label="Cursor size" editable min={0.4} max={2} bind:value={p.cursorSize} />
    <Checkbox label="Cursor trails" bind:checked={p.trails} />
    {@render children?.()}
  {/if}
</Layout>
