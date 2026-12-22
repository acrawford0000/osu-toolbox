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
  import { replayAcceleration } from './gpu';
  import RenderQuality from './RenderQuality.svelte';
  let {
    p,
  }: {
    p: Pick<Player, 'quality' | 'dim' | 'acceleration' | 'cursorSize' | 'trails' | 'background'> & {
      replay?: { mode: number } | null;
    };
  } = $props();
  let stats = $state.raw(replayAcceleration());
  onMount(() => {
    const id = setInterval(() => (stats = replayAcceleration()), 1000);
    return () => clearInterval(id);
  });
</script>

<Layout kind="compact">
  <Layout kind="line"><Icon name="Eye" /><Text>Display</Text></Layout>
  <RenderQuality {p} />
  <Select
    label="Graphics acceleration"
    options={[
      { label: 'Automatic · WebGL 2 when available', value: 'auto' },
      { label: 'Canvas only', value: 'canvas' },
    ]}
    bind:value={() => p.acceleration, (v) => (p.acceleration = v === 'canvas' ? 'canvas' : 'auto')}
  />
  <Note>
    {stats.status === 'webgl2'
      ? 'WebGL 2 · ' +
        (stats.tints + stats.lights + stats.tracks) +
        ' layers prepared in this window'
      : stats.status === 'idle'
        ? 'Ready for skin effects and slider tracks'
        : stats.status === 'canvas'
          ? 'Canvas only'
          : 'Canvas fallback · ' + stats.status}
  </Note>
  <MediaControl label="Background dim" editable bind:value={p.dim} />
  {#if !p.background}<Note>No background image available for this map.</Note>{/if}
  {#if p.replay?.mode === 0 || p.replay?.mode === 2}
    <MediaControl label="Cursor size" editable min={0.4} max={2} bind:value={p.cursorSize} />
    <Checkbox label="Cursor trails" bind:checked={p.trails} />
  {/if}
</Layout>
