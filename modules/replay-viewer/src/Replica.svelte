<script lang="ts">
  import { observeSurface } from './render-size';
  import { applyReplicaFlag } from './flags';
  import { onMount, type Snippet } from 'svelte';
  import {
    Layout,
    Button,
    MediaControl,
    PreviewFrame,
    Note,
    Select,
    Checkbox,
  } from '@osu-toolbox/ui';
  import { paint } from './paint';
  import { channelName, type Payload } from './linked.svelte';
  import type { Skin, Beatmap, Replay } from './model';
  import { adjacentIssue, nearby, stamp } from './review';
  let {
    stage,
  }: {
    stage?: Snippet<
      [
        {
          skin: Skin;
          map: Beatmap;
          replay: Replay;
          scene: string;
          ratio: number;
          quality: number;
          grade?: string;
          mods?: string;
          setMods?: (value: string) => void;
          setGrade?: (value: string) => void;
          sample: (key: string) => void;
          choose: (next: string) => void;
        },
      ]
    >;
  } = $props();
  let selected = $state('hud');
  let together = $state(true);
  let choices = $state.raw<Extract<Payload, { type: 'choices' }>['choices']>([]);
  let roster = $state.raw<Extract<Payload, { type: 'roster' }>>();
  let selection = $state.raw<Extract<Payload, { type: 'selection' }>>();
  function send(type: string, text: string) {
    channel.postMessage({ session, type, text });
  }
  function choose(value: string) {
    selected = value;
    if (together) send('stage', value);
  }
  const session = crypto.randomUUID();
  const id = location.hash.slice('#preview-'.length);
  let canvas = $state<HTMLCanvasElement>();
  let tick = $state.raw<Extract<Payload, { type: 'tick' }>>();
  let map = $state.raw<Extract<Payload, { type: 'map' }>>();
  let skin = $state.raw<Skin>();
  let stable = $derived(skin?.client === 'stable');
  let stageOptions = $derived([
    { label: 'Beatmap', value: 'hud' },
    { label: 'Song select', value: 'song-select' },
    ...(stable
      ? [
          { label: 'Mods menu', value: 'mods' },
          { label: 'Score results', value: 'results' },
        ]
      : []),
  ]);
  const requested = $derived(together ? tick?.scene : selected);
  const scene = $derived(
    stageOptions.some((o) => o.value === requested)
      ? requested!
      : requested === 'mods'
        ? 'song-select'
        : 'hud',
  );
  let fixed = $derived(
    stage &&
      tick?.scene &&
      skin &&
      (scene === 'song-select' || (stable && (scene === 'mods' || scene === 'results'))),
  );
  // Unchanged image entries reuse the previous decode, including in-flight work.
  let decoded = new Map<string, Promise<HTMLImageElement | undefined>>();
  let problem = $state('');
  let channel: BroadcastChannel;
  let version = 0;
  const quality = $derived(tick?.quality ?? 1);
  const issues = $derived(map?.issues ?? []);
  const firstIssue = $derived(
    Math.max(0, Math.min(issues.length - 6, nearby(issues, tick?.time ?? 0) - 2)),
  );
  function seekTo(time: number) {
    channel.postMessage({ session, type: 'seek', value: time });
  }
  function seekEvent(direction: number) {
    const event = adjacentIssue(issues, tick?.time ?? 0, direction);
    if (event) seekTo(event.time);
  }
  const skinTitle = $derived(
    selection && !['main', 'reference'].includes(selection.source)
      ? choices.find((item) => item.value === selection?.source)?.label
      : undefined,
  );
  let resize = $state(0);
  onMount(() => {
    channel = new BroadcastChannel(channelName(id));
    channel.onmessage = async ({ data }: MessageEvent<Payload>) => {
      if (data.type === 'stop') {
        tick = undefined;
        skin = undefined;
        map = undefined;
        version++;
        problem = 'Preview disconnected.';
        window.close();
        return;
      }
      if (data.type === 'choices') choices = data.choices;
      if (data.type === 'selection') selection = data;
      if (data.type === 'roster') roster = data;
      if (data.type === 'tick') {
        if (map) {
          applyReplicaFlag(map.replay, data.flag);
          applyReplicaFlag(map.second, data.secondFlag);
        }
        tick = data;
      }
      if (data.type === 'map') map = data;
      if (data.type === 'skin') {
        const generation = ++version;
        const images: Skin['images'] = {};
        const { images: src, animations, ...rest } = data.skin;
        const prior = decoded;
        decoded = new Map();
        for (const [name, url] of Object.entries(src)) {
          if (!url) {
            const cached = prior.get(name);
            if (cached) decoded.set(name, cached);
            continue;
          }
          if (!url.startsWith('data:image/')) continue;
          const img = new Image();
          img.src = url;
          decoded.set(
            name,
            img.decode().then(
              () => img,
              () => undefined,
            ),
          );
        }
        await Promise.all(
          Array.from(decoded, async ([name, work]) => {
            const image = await work;
            if (image) images[name] = image;
          }),
        );
        if (generation === version)
          skin = {
            ...rest,
            images,
            sounds: {},
            animations: Object.fromEntries(
              Object.entries(animations).map(([k, frames]) => [
                k,
                frames.flatMap((f) => (images[f] ? [images[f]!] : [])),
              ]),
            ),
          };
      }
    };
    channel.postMessage({ session, type: 'hello' });
    const alive = setInterval(() => channel.postMessage({ session, type: 'alive' }), 2000);
    const visibility = () => {
      channel.postMessage({ session, type: document.hidden ? 'hidden' : 'resume' });
    };
    document.addEventListener('visibilitychange', visibility);
    const bye = () => channel.postMessage({ session, type: 'bye' });
    window.addEventListener('pagehide', bye);
    return () => {
      document.removeEventListener('visibilitychange', visibility);
      window.removeEventListener('pagehide', bye);
      clearInterval(alive);
      bye();
      channel.close();
    };
  });
  $effect(() => {
    if (!canvas) return;
    const el = canvas;
    return observeSurface([el], quality, () => resize++);
  });
  $effect(() => {
    const ctx = canvas?.getContext('2d'),
      state = tick,
      selection = map,
      look = skin;
    if (!ctx || !state || !selection || !look || !resize) return;
    let raf = 0;
    const render = () => {
      const time = Math.min(
        state.end,
        state.time +
          state.rate * Math.max(0, performance.timeOrigin + performance.now() - state.at),
      );
      paint(ctx, { ...selection, ...state, skin: look, time, previewHud: !!state.scene });
      if (state.rate && time < state.end) raf = requestAnimationFrame(render);
    };
    // Clock corrections replace the pending frame rather than painting a second one.
    if (state.rate) raf = requestAnimationFrame(render);
    else render();
    return () => cancelAnimationFrame(raf);
  });
</script>

<Layout kind="inset">
  {#if map && tick}
    <Layout kind="between">
      <strong>{map.map.title} · {skinTitle ?? skin?.name ?? 'Loading skin…'}</strong>
      <Layout kind="row">
        {#if roster?.attempts.length}
          <Select
            label="Window replay"
            compact
            options={roster.attempts}
            bind:value={() => roster!.attempt, (v) => send('attempt', v)}
          />
        {/if}
        {#if selection && choices.length}
          <Select
            label="Window skin"
            compact
            options={choices}
            disabled={selection.busy}
            bind:value={() => selection!.source, (value) => send('choose', value)}
          />
        {/if}
        {#if stage && tick.scene}
          <Select
            label="Preview stage"
            compact
            options={stageOptions}
            bind:value={() => scene, choose}
          />
          <Checkbox
            label="Sync stage"
            bind:checked={
              () => together,
              (value) => {
                selected = scene;
                together = value;
              }
            }
          />
        {/if}
      </Layout>
      <Button onclick={() => channel.postMessage({ session, type: 'toggle' })}>
        {tick.rate ? 'Pause' : 'Play'}
      </Button>
    </Layout>
    {#if !tick.scene && !map.second}
      <Note>
        {map.replay.player} · {tick.time > map.replay.frames.at(-1)![0]
          ? 'Replay ended'
          : map.replay.auto
            ? 'Generated inputs'
            : map.replay.lifeGraph?.length
              ? 'Recorded inputs'
              : 'Recorded inputs · HP unavailable'}
      </Note>
    {/if}
    {#if selection?.problem}<Note live>{selection.problem}</Note>{/if}
    {#if tick.scene}<Note live>
        {skin?.proposed
          ? 'Preview only · ' + skin.proposed
          : 'Working preview · ' + (stable ? 'osu!stable' : 'osu!lazer')}
      </Note>{/if}
    {#if stage && fixed && skin}
      {@render stage({
        skin,
        map: map.map,
        replay: map.replay,
        scene: scene!,
        ratio: tick.ratio,
        quality,
        grade: tick.grade,
        sample: (key) => channel.postMessage({ session, type: 'sample', sample: key }),
        mods: together ? tick.mods : undefined,
        setMods: together ? (value) => send('mods', value) : undefined,
        setGrade: together ? (value) => send('grade', value) : undefined,
        choose,
      })}
    {:else}<PreviewFrame
        detached
        label="Linked replay"
        ratio={tick.ratio}
        dim={tick.dim}
        background={map.background}
        bind:canvas
      />{/if}
    <Layout kind="duo">
      <MediaControl
        label={'Seek · ' + stamp(tick.time)}
        bind:value={() => tick!.time / tick!.end, (v) => seekTo(Number(v) * tick!.end)}
        step={0.0001}
      />
      <MediaControl
        label="Window hitsounds"
        bind:value={
          () => tick!.gain,
          (v) => channel.postMessage({ session, type: 'volume', value: Number(v) })
        }
      />
    </Layout>
    {#if !tick.scene && issues.length}
      <section aria-label="Replay events">
        <Layout kind="tight">
          <Layout kind="between">
            <strong>Replay events</strong>
            <Layout kind="row">
              <Button size="sm" variant="ghost" onclick={() => seekEvent(-1)}>Prev event</Button>
              <Button size="sm" variant="ghost" onclick={() => seekEvent(1)}>Next event</Button>
            </Layout>
          </Layout>
          <Layout kind="row">
            {#each issues.slice(firstIssue, firstIssue + 6) as event, i (firstIssue + i)}
              <Button
                size="sm"
                variant="outline"
                aria-pressed={Math.abs(event.time - tick.time) < 0.001}
                onclick={() => seekTo(event.time)}
              >
                {event.name} · {stamp(event.time)}
              </Button>
            {/each}
          </Layout>
        </Layout>
      </section>
    {/if}
  {:else}<Note live>{problem || 'Linking to replay…'}</Note>{/if}
</Layout>
