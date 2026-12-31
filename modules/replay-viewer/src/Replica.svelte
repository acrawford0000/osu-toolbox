<script lang="ts">
  import SkinPicker from './SkinPicker.svelte';
  import { stored, save } from './player.svelte';
  import { displayPacer, watchMonitor } from './window-pacing';
  import GridPreview from './GridPreview.svelte';
  import { GridReceiver } from './grid-receiver.svelte';
  import { decodeVisual, type Batch } from './preview-skin';
  import { setReplayAcceleration } from './gpu';
  const grid = new GridReceiver();
  import Detached from './Detached.svelte';
  import type { PanelMessage } from './panels.svelte';
  let panel = $state.raw<PanelMessage>();
  let initial = $state.raw<PanelMessage>();
  import ManiaSpeed from './ManiaSpeed.svelte';
  let secondSpeed = $state<number>();
  let maniaSpeed = $state<number>();
  import { observeSurface } from './render-size';
  import { applyReplicaFlag } from './flags';
  import { Unlimited } from './unlimited';
  import { onDestroy, onMount, type Snippet } from 'svelte';
  import {
    PreviewWindow,
    startDraw,
    finishDraw,
    ReplayTransport,
    PreviewFrame,
    Note,
    Select,
    Checkbox,
    Badge,
    Button,
    Icon,
    InputLights,
    LabelValue,
    Layout,
    MediaControl,
  } from '@osu-toolbox/ui';
  import { paint } from './paint';
  import { channelName, type Payload } from './linked.svelte';
  import type { Skin, Beatmap, Replay } from './model';
  import { adjacentIssue, modes, modText, stamp } from './review';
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
  let skinSearch = $state({ query: '', source: '' });
  let choices = $state.raw<Extract<Payload, { type: 'choices' }>['choices']>([]);
  let roster = $state.raw<Extract<Payload, { type: 'roster' }>>();
  let selection = $state.raw<Extract<Payload, { type: 'selection' }>>();
  let tracks = $state.raw<Extract<Payload, { type: 'tracks' }>>();
  let inputs = $state.raw<Extract<Payload, { type: 'inputs' }>['rows']>([]);
  let showInputs = $state(false);
  const selectedInputs = $derived(
    tracks?.choices.filter((item) => item.selected).map((item) => item.id) ?? [],
  );
  const rows = $derived(inputs.filter((row) => selectedInputs.includes(row.id)));
  function send(type: string, text = '') {
    channel.postMessage({ session, type, text });
  }
  function gridAction(type: string, value?: number, text?: string) {
    channel.postMessage({ session, type, value, text });
  }
  function setInputs(ids: string[]) {
    if (!tracks) return;
    tracks = {
      ...tracks,
      choices: tracks.choices.map((item) => ({ ...item, selected: ids.includes(item.id) })),
    };
    send('inputs', ids.join(','));
  }
  function choose(value: string) {
    selected = value;
    if (together) send('stage', value);
  }
  const session = crypto.randomUUID();
  const id = location.hash.slice('#preview-'.length);
  let canvas = $state<HTMLCanvasElement>();
  let retry = $state(0);
  onMount(watchMonitor);
  const due = displayPacer();
  const unlimited = new Unlimited(() => retry++);
  onDestroy(() => unlimited.stop());
  let tick = $state.raw<Extract<Payload, { type: 'tick' }>>();
  let map = $state.raw<Extract<Payload, { type: 'map' }>>();
  let skin = $state.raw<Skin>();
  let secondSkin = $state.raw<Skin>();
  const split = $derived(!!map?.second && tick?.comparisonView === 'split');
  const labels = $derived<[string, string] | undefined>(
    tracks?.second ? [tracks.first, tracks.second] : undefined,
  );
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
  // Each lane receives deltas relative to its own last skin. Reuse in-flight
  // image decodes and discard superseded batches when a lane changes or closes.
  const decoded: [Batch?, Batch?] = [];
  async function loadSkin(data: Extract<Payload, { type: 'skin' }>) {
    const lane = data.second ? 1 : 0;
    const prior = decoded[lane];
    const batch: Batch = new Map();
    decoded[lane] = batch;
    const next = await decodeVisual(data.skin, batch, prior);
    if (decoded[lane] !== batch) return;
    if (lane) secondSkin = next;
    else skin = next;
  }
  let problem = $state('');
  let channel: BroadcastChannel;
  const quality = $derived(tick?.quality ?? 1);
  const chartShift = $derived(tick?.chartOffset ?? 0);
  let localMisses = $state(true);
  let partnerMisses = $state(false);
  let tint = $state(false);
  let timelineKey = $state('');
  function savedSpeed(key: string) {
    const speed = stored<number>(key, 0);
    return Number.isFinite(speed) && speed >= 1 && speed <= 40 ? speed : undefined;
  }
  function restoreTimeline(next: Extract<Payload, { type: 'tracks' }>) {
    const key = 'linked.' + next.first + '.' + (next.second ?? 'solo') + '.';
    if (key === timelineKey) return;
    timelineKey = key;
    localMisses = stored<boolean>(key + 'localMisses', true) !== false;
    partnerMisses = stored<boolean>(key + 'partnerMisses', false) === true;
    tint = stored<boolean>(key + 'tint', false) === true;
    maniaSpeed = savedSpeed(key + 'maniaSpeed');
    secondSpeed = savedSpeed(key + 'secondSpeed');
  }
  $effect(() => {
    if (!timelineKey) return;
    save(timelineKey + 'localMisses', localMisses);
    save(timelineKey + 'partnerMisses', partnerMisses);
    save(timelineKey + 'tint', tint);
    save(timelineKey + 'maniaSpeed', maniaSpeed ?? null);
    save(timelineKey + 'secondSpeed', secondSpeed ?? null);
  });
  const secondShift = $derived(tick?.secondOffset ?? 0);
  const firstColor = $derived(tick?.colors[0]);
  const secondColor = $derived(tick?.colors[1]);
  const issues = $derived.by(() => {
    const local = (map?.issues ?? [])
      .filter((m) => localMisses || m.kind === 'break')
      .map((m) => ({
        ...m,
        time: m.time - chartShift,
        color: tint && m.kind === 'miss' ? firstColor : undefined,
      }));
    const others = partnerMisses
      ? (map?.partnerIssues ?? []).map((m) => ({
          ...m,
          name: m.name + ' · ' + (tracks?.second ?? 'B'),
          time: m.time - secondShift,
          color: tint ? secondColor : undefined,
        }))
      : [];
    return [...local, ...others].filter((m) => m.time >= 0).sort((a, b) => a.time - b.time);
  });
  const lastFrame = $derived(
    Math.max(
      (map?.replay.frames.at(-1)?.[0] ?? 0) - (tick?.chartOffset ?? 0),
      (map?.second?.frames.at(-1)?.[0] ?? 0) - (tick?.secondOffset ?? 0),
    ),
  );
  function command(type: 'seek' | 'step' | 'event' | 'volume' | 'toggle', value?: number) {
    channel.postMessage({ session, type, value });
  }
  const skinTitle = $derived(
    selection && !['main', 'reference'].includes(selection.source)
      ? choices.find((item) => item.value === selection?.source)?.label
      : undefined,
  );
  let resize = $state(0);
  onMount(() => {
    channel = new BroadcastChannel(channelName(id));
    channel.onmessage = ({ data }: MessageEvent<Payload | PanelMessage>) => {
      if (data.type === 'panel') {
        if ('events' in data || 'rail' in data) initial = data;
        else panel = data;
        return;
      }
      if (data.type === 'stop') {
        tick = undefined;
        skin = undefined;
        secondSkin = undefined;
        decoded.length = 0;
        map = undefined;
        inputs = [];
        tracks = undefined;
        problem = 'Preview disconnected.';
        window.close();
        return;
      }
      if (data.type === 'grid') {
        grid.receive(data);
        return;
      }
      if (data.type === 'choices') choices = data.choices;
      if (data.type === 'tracks') {
        restoreTimeline(data);
        tracks = data;
      }
      if (data.type === 'inputs') inputs = data.rows;
      if (data.type === 'selection') selection = data;
      if (data.type === 'roster') roster = data;
      if (data.type === 'tick') {
        setReplayAcceleration(data.acceleration);
        if (map) {
          applyReplicaFlag(map.replay, data.flag);
          applyReplicaFlag(map.second, data.secondFlag);
        }
        tick = data;
      }
      if (data.type === 'map') {
        map = data;
        if (!data.second) {
          decoded[1] = undefined;
          secondSkin = undefined;
        }
      }
      if (data.type === 'skin') void loadSkin(data);
    };
    // BroadcastChannel has no retained messages. If a new window missed the
    // first exchange, request a full snapshot again on its existing heartbeat.
    const linked = () => !!(grid.clock || panel || (map && tick));
    channel.postMessage({ session, type: 'hello' });
    const alive = setInterval(() => {
      if (!problem) channel.postMessage({ session, type: linked() ? 'alive' : 'hello' });
    }, 2000);
    const visibility = () => {
      channel.postMessage({
        session,
        type: document.hidden ? 'hidden' : linked() ? 'resume' : 'hello',
      });
    };
    document.addEventListener('visibilitychange', visibility);
    const bye = () => channel.postMessage({ session, type: 'bye' });
    window.addEventListener('pagehide', bye);
    return () => {
      document.removeEventListener('visibilitychange', visibility);
      window.removeEventListener('pagehide', bye);
      clearInterval(alive);
      decoded.length = 0;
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
    const speedOverride = maniaSpeed;
    const otherSpeed = map?.replay.mode === 3 ? secondSpeed : maniaSpeed;
    const ctx = canvas?.getContext('2d'),
      state = tick,
      selection = map,
      look = skin,
      other = secondSkin,
      badges = labels;
    void retry;
    if (!ctx || !state || !selection || !look || !resize) return unlimited.stop();
    let raf = 0;
    const render = (at = performance.now()) => {
      if (!due(at, !!state.rate && !state.unlimited, state.frameEpoch)) {
        raf = requestAnimationFrame(render);
        return;
      }
      const time = Math.min(
        state.end,
        state.time +
          state.rate * Math.max(0, performance.timeOrigin + performance.now() - state.at),
      );
      const view = {
        ...selection,
        ...state,
        skin: look,
        secondSkin: other,
        labels: badges,
        time: time + state.chartOffset,
        secondOffset: state.secondOffset - state.chartOffset,
        maniaSpeed: speedOverride,
        secondManiaSpeed: otherSpeed,
        previewHud: !!state.scene,
      };
      const active = unlimited.update(
        !!state.unlimited,
        time >= state.end ? [] : [{ ctx, view: { ...view, time: state.time + state.chartOffset } }],
        state,
        state.acceleration,
      );
      if (!active) {
        const start = startDraw(ctx.canvas, look);
        paint(ctx, view);
        finishDraw(start);
      }
      if (state.rate && time < state.end) raf = requestAnimationFrame(render);
    };
    // Clock corrections replace the pending frame rather than painting a second one.
    if (!state.rate) unlimited.stop();
    if (state.rate && !state.unlimited) raf = requestAnimationFrame(render);
    else render();
    return () => cancelAnimationFrame(raf);
  });
</script>

{#snippet inputToggle()}
  <Button
    size="sm"
    variant={showInputs ? 'secondary' : 'outline'}
    aria-expanded={showInputs}
    onclick={() => (showInputs = !showInputs)}
  >
    <Icon name="Layers" />Inputs from ({selectedInputs.length})
    <Icon name={showInputs ? 'ChevronUp' : 'ChevronDown'} />
  </Button>
{/snippet}

{#snippet checklist()}
  {#if tracks}
    <Layout>
      <strong>Inputs in this window</strong>
      {#each tracks.choices as item (item.id)}
        <Checkbox
          label={item.label}
          bind:checked={
            () => item.selected,
            (checked) =>
              setInputs(
                tracks!.choices
                  .filter((c) => (c.id === item.id ? checked : c.selected))
                  .map((c) => c.id),
              )
          }
        />
      {/each}
      <Layout kind="row">
        <Button size="sm" variant="outline" onclick={() => setInputs(labels ?? [tracks!.first])}>
          This window only
        </Button>
        <Button
          size="sm"
          variant="ghost"
          onclick={() => setInputs(tracks!.choices.map((c) => c.id))}
        >
          All
        </Button>
        <Button size="sm" variant="ghost" onclick={() => setInputs([])}>None</Button>
      </Layout>
    </Layout>
  {/if}
{/snippet}

{#snippet lights()}
  {#each rows as row (row.id)}
    <section aria-label={row.label + ' inputs'}>
      <Layout kind="between">
        <LabelValue size="small" truncate title={row.label}>{row.label}</LabelValue>
        <InputLights items={row.items} paired={row.paired} compact />
        <LabelValue size="tiny" tone="muted">
          {row.auto ? 'Auto' : 'Recorded'} · {stamp(row.time)}
        </LabelValue>
      </Layout>
    </section>
  {/each}
{/snippet}

{#snippet attempt(id: string, replay: Replay)}
  <Layout kind="line">
    <LabelValue size="small" truncate title={replay.player}>
      <strong>{id} · {replay.player}</strong>
    </LabelValue>
    <Badge variant="secondary">{modText(replay)}</Badge>
    <Button
      variant="ghost"
      size="icon-sm"
      aria-label={'Replace replay ' + id}
      title={'Search for a replacement for ' + id + ' in the main viewer'}
      onclick={() => send('search', id)}
    >
      <Icon name="Search" />
    </Button>
  </Layout>
{/snippet}

{#snippet sessionTools()}
  {#if tracks && map}
    <Layout kind="between">
      <Layout kind="row">
        {@render attempt(tracks.first, map.replay)}
        {#if tracks.second && map.second}
          {@render attempt(tracks.second, map.second)}
        {/if}
      </Layout>
      <Layout kind="row">
        {#if tracks.second}
          <Button size="sm" variant="ghost" onclick={() => send('swap')}>Swap sides</Button>
          <Button size="sm" variant="outline" onclick={() => send('detach')}>
            <Icon name="ArrowUpRight" />Pop out {tracks.second}
          </Button>
        {:else}
          <Button
            size="sm"
            variant="outline"
            title="Choose a second play in the main viewer"
            onclick={() => send('split')}
          >
            <Icon name="Plus" />Split view
          </Button>
          {#if tracks.join}
            <Button size="sm" variant="outline" onclick={() => send('join')}>
              Join {tracks.join}
            </Button>
          {/if}
        {/if}
        {#each labels ?? [tracks.first] as id (id)}
          <Button
            size="sm"
            variant="outline"
            title="Align this play in the main viewer"
            onclick={() => send('align', id)}
          >
            <Icon name="ChartLine" />Align audio · {id}
          </Button>
        {/each}
        {@render inputToggle()}
      </Layout>
    </Layout>
  {/if}
{/snippet}

{#snippet skinPicker(label: string, source: string, secondary = false)}
  <SkinPicker
    search={skinSearch}
    {label}
    searchLabel="Search skins"
    compact
    options={choices}
    disabled={selection?.busy}
    bind:value={() => source, (value) => send(secondary ? 'chooseSecond' : 'choose', value)}
  />
{/snippet}

{#if panel}
  <Detached
    {initial}
    {panel}
    send={(command) => channel.postMessage({ session, type: 'control', command })}
  />
{:else if grid.clock && !problem}
  <GridPreview {skinSearch} {grid} {choices} send={gridAction} />
{:else if map && tick}
  <PreviewWindow
    title={tracks?.own
      ? [
          modes[map.replay.mode],
          labels?.join(' + ') ?? tracks.first,
          map.map.title,
          'Synced to main',
        ].join(' · ')
      : map.map.title + ' · ' + (skinTitle ?? skin?.name ?? 'Loading skin…')}
    toolbar={tracks?.own ? sessionTools : undefined}
    sidebar={tracks && showInputs ? checklist : undefined}
    readout={rows.length ? lights : undefined}
    status={selection?.problem ||
      (tick.scene
        ? skin?.proposed
          ? 'Preview only · ' + skin.proposed
          : 'Working preview · ' + (stable ? 'osu!stable' : 'osu!lazer')
        : undefined)}
    fixed={!!fixed}
  >
    {#snippet pickers()}
      {#if !tracks?.own && roster?.attempts.length}
        <Select
          label="Window replay"
          compact
          options={roster.attempts}
          bind:value={() => roster!.attempt, (v) => send('attempt', v)}
        />
      {/if}
      {#if selection && choices.length}
        {#if tracks?.own}
          <Layout kind="line">
            <strong>{tracks.first}</strong>
            {@render skinPicker('Skin for ' + tracks.first, selection.source)}
          </Layout>
        {:else}
          {@render skinPicker('Window skin', selection.source)}
        {/if}
        {#if split && tracks?.second && tracks.secondSource}
          <Layout kind="line">
            <strong>{tracks.own ? tracks.second : 'Main ' + tracks.second}</strong>
            {@render skinPicker(
              'Skin for ' + (tracks.own ? '' : 'main ') + tracks.second,
              tracks.secondSource,
              true,
            )}
          </Layout>
        {/if}
      {/if}
      {#if !tick?.scene && map?.partnerIssues}
        <Layout kind="row">
          <Checkbox label={(tracks?.first ?? 'A') + ' misses'} bind:checked={localMisses} />
          <Checkbox label={(tracks?.second ?? 'B') + ' misses'} bind:checked={partnerMisses} />
          <Checkbox label="Tint misses" bind:checked={tint} />
        </Layout>
      {/if}
      {#if tracks?.own && split}
        <Layout kind="line">
          <MediaControl
            label={map?.replay.mode === 1 || map?.second?.mode === 1
              ? 'Lane divider'
              : 'View divider'}
            min={0.3}
            max={0.7}
            bind:value={() => tick!.division, (value) => send('division', String(value))}
          />
          <Button size="sm" variant="ghost" onclick={() => send('division', '0.5')}>Center</Button>
        </Layout>
      {:else if tracks && !tracks.own}
        {@render inputToggle()}
      {/if}
      {#if stage && tick?.scene}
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
    {/snippet}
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
    {#snippet controls()}
      {#if !fixed && (map?.replay.mode === 3 || map?.second?.mode === 3) && tick}
        {@const useB = map.replay.mode !== 3 && !!map.second}
        <ManiaSpeed
          replay={useB ? map.second! : map.replay}
          map={useB ? (map.secondMap ?? map.map) : map.map}
          time={tick.time + (useB ? tick.secondOffset : tick.chartOffset)}
          bind:value={maniaSpeed}
        />
      {/if}
      {#if !fixed && map?.replay.mode === 3 && map.second?.mode === 3 && tick}
        <ManiaSpeed
          grid
          label="Second mania scroll speed"
          replay={map.second}
          map={map.secondMap ?? map.map}
          time={tick.time + tick.secondOffset}
          bind:value={secondSpeed}
        />
      {/if}
      <ReplayTransport
        playing={!!tick!.rate}
        auto={map!.replay.auto}
        position={tick!.time}
        duration={tick!.end}
        format={stamp}
        markers={issues}
        seek={(n) => command('seek', n)}
        volume={{ value: tick!.gain, set: (n) => command('volume', n) }}
        toggle={() => command('toggle')}
        step={(dir) => command('step', dir)}
        previous={tick!.time > 0}
        next={tick!.time < lastFrame}
        move={(dir) => {
          if (!map?.partnerIssues) return command('event', dir);
          const event = adjacentIssue(issues, tick!.time, dir);
          if (event) command('seek', event.time);
        }}
      />
    {/snippet}
  </PreviewWindow>
{:else}<Note live>{problem || 'Linking to replay…'}</Note>{/if}
