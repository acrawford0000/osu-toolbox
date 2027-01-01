<script lang="ts">
  import { difficultyRequest } from './performance';
  import { Unlimited } from './unlimited';
  import { observeSurface } from './render-size';
  import TaikoInputs from './TaikoInputs.svelte';
  import DisplayOptions from './DisplayOptions.svelte';
  import PlaybackLevels from './PlaybackLevels.svelte';
  import ManiaSpeed from './ManiaSpeed.svelte';
  import PlayerFlag from './PlayerFlag.svelte';
  import {
    Button,
    Icon,
    Layout,
    Modal,
    MediaControl,
    VolumeOverlay,
    Field,
    Checkbox,
    Select,
    Note,
    ReplayWorkspace,
    InputLights,
    InputTimeline,
    ReplayTransport,
    startDraw,
    finishDraw,
    LabelValue as Text,
  } from '@osu-toolbox/ui';
  import { onDestroy, onMount } from 'svelte';
  import { displayPacer, watchMonitor } from './window-pacing';
  import type { Player } from './player.svelte';
  import type { Viewer, PaintView } from './model';
  import Detach from './Detach.svelte';
  import { inputRows, speeds as rateOptions, type Panels } from './panels.svelte';
  import { lights } from './input-display';
  import { save } from './player.svelte';
  import { paint, hasPlaybackHud } from './paint';
  import { setReplayAcceleration } from './gpu';
  import ReplayMods from './ReplayMods.svelte';
  import { stamp, modText } from './review';
  import Inspector from './Inspector.svelte';
  let {
    p,
    viewer,
    options = $bindable(false),
    compareLink,
    panels,
  }: {
    panels: Panels;
    p: Player;
    viewer: Viewer;
    options?: boolean;
    compareLink: () => void;
  } = $props();
  let canvas = $state<HTMLCanvasElement>();

  let bookmark = $state('');
  let target = $state('');
  let replay = $derived(p.replay!);
  const canAnalyze = $derived(replay.mode === 0 && !replay.auto && !p.visibleSecond);
  const analysisCursor = $derived(canAnalyze && p.analysisCursor);
  let map = $derived(p.map!);
  const session = $derived(panels.links.session);
  let difficulty = $state.raw<number[]>();
  let pendingChart = Promise.resolve();
  $effect(() => {
    difficulty = undefined;
    const read = viewer.difficulty;
    if (!read || p.layout === 'compare' || !map || !replay) return;
    const request = difficultyRequest(map, replay, p.end);
    if (!request) return;
    // The native worker admits one graph at a time. Skip superseded charts
    // in the queue and discard late responses without blocking playback.
    let stale = false;
    pendingChart = pendingChart.then(async () => {
      if (stale) return;
      try {
        const bins = await read(request);
        if (!stale && bins?.length === 600 && bins.every((n) => n >= 0 && n <= 1))
          difficulty = bins;
      } catch {
        // Missing revisions and unsupported charts keep the density rail.
      }
    });
    return () => {
      stale = true;
    };
  });

  const comparingWindows = $derived(p.layout === 'compare' && session.rooms.length > 0);
  const lanes = $derived(
    (p.floatingInputs && p.layout !== 'compare') ||
      panels.open.includes('timeline') ||
      (p.layout === 'study' && !panels.open.includes('inspector')) ||
      (comparingWindows && !p.showLanes)
      ? []
      : inputRows(p),
  );
  $effect(() => {
    if (p.searchB || p.waves || p.proposal) panels.dock('inspector');
  });
  $effect(() => {
    save('taikoOrder', p.inputs.order);
    save('taikoLayout', p.inputs.layout);
    save('taikoColors', p.inputs.taiko);
    save('maniaColors', p.inputs.mania);
  });
  function draw(el: HTMLCanvasElement, v: PaintView) {
    const ctx = el.getContext('2d');
    if (ctx) {
      const start = startDraw(el, v.skin);
      paint(ctx, v);
      finishDraw(start);
    }
  }
  let size = $state(0);
  let retry = $state(0);
  onMount(watchMonitor);
  const due = displayPacer();
  const unlimited = new Unlimited(() => retry++);
  onDestroy(() => unlimited.stop());

  $effect(() => {
    const el = canvas;
    if (!el) return;
    return observeSurface([el], p.quality, () => size++);
  });
  $effect(() => {
    void retry;
    if (!canvas || !size || !replay || !map) return unlimited.stop();
    setReplayAcceleration(p.acceleration);
    void p.hudRevision;
    const view: PaintView = {
      map,
      replay,
      second: p.visibleSecond,
      secondSkin: p.secondSkin,
      distinctCursors: p.distinctCursors,
      genericCatchers: p.genericCatchers,
      tintMisses: session.tintMisses,
      tintPatterns: p.tintPatterns,
      stack: session.taikoStack,
      labels: ['A', p.secondId],
      secondMap: p.secondMap,
      secondOffset: p.secondOffset,
      maniaSpeed: p.maniaSpeed,
      secondManiaSpeed: replay.mode === 3 ? p.secondSpeed : p.maniaSpeed,
      comparisonView: p.comparisonView,
      division: p.division,
      time: p.time,
      colors: [p.colors[0], p.colors[1]],
      skin: p.skin,
      analysisCursor,
      trails: p.trails && !analysisCursor,
      flyingNotes: p.flyingNotes,
      showHidden: p.showHidden,
      showFlashlight: p.showFlashlight,
      cursorSize: p.cursorSize,
    };
    const ctx = canvas.getContext('2d');
    if (!ctx) return unlimited.stop();
    if (!due(p.frameAnchor, p.playing && !p.unlimited, p.frameEpoch)) return;
    if (
      !unlimited.update(
        p.unlimited,
        [{ ctx, view }],
        {
          time: p.time,
          at: performance.timeOrigin + p.frameAnchor,
          rate: p.playing ? p.speed : 0,
          end: p.loop && p.b !== undefined ? p.b : p.end,
          frameEpoch: p.frameEpoch,
        },
        p.acceleration,
        p.hudRevision,
      )
    )
      draw(canvas, view);
  });
  const audioMuted = $derived(
    !p.volume
      ? 'Master volume is muted'
      : !p.effects
        ? 'Hitsounds are muted'
        : p.mix?.find((v) => v.bus === 'main')?.gain === 0
          ? 'Main window hitsounds are muted'
          : '',
  );
  const sampleSource = $derived(p.audio.previewSample(p.skin, replay.mode, map));
  let audioProblem = $state('');
  async function audition() {
    audioProblem = '';
    try {
      p.audio.volumes(p.volume, p.music);
      await p.audio.previewHit(sampleSource);
    } catch {
      audioProblem = 'Could not play the test hit. Check your audio output.';
    }
  }
  let recording = $state(false);
  let recorder = $state.raw<MediaRecorder>();
  let clipUrl = $state('');
  function stop() {
    if (recorder?.state === 'recording') recorder.stop();
    recording = false;
  }
  function clip() {
    if (!canvas || p.a === undefined || p.b === undefined || p.a >= p.b) return;
    if (typeof MediaRecorder === 'undefined' || !canvas.captureStream) {
      p.problem = 'Video recording is unavailable in this WebView.';
      return;
    }
    try {
      if (clipUrl) {
        URL.revokeObjectURL(clipUrl);
        clipUrl = '';
      }
      p.pause();
      p.loop = false;
      p.seek(p.a);
      options = false;
      const stream = canvas.captureStream(60);
      const sound = p.audio.record();
      if (sound) stream.addTrack(sound);
      const rec = new MediaRecorder(stream);
      const chunks: Blob[] = [];
      rec.ondataavailable = (e) => {
        if (e.data.size) chunks.push(e.data);
      };
      rec.onstop = () => {
        stream.getTracks().forEach((t) => t.stop());
        p.audio.stopRecording();
        if (chunks.length && recorder === rec)
          clipUrl = URL.createObjectURL(new Blob(chunks, { type: rec.mimeType }));
      };
      recorder = rec;
      rec.start();
      recording = true;
      p.play();
    } catch {
      p.problem = 'This device could not record video.';
      p.audio.stopRecording();
    }
  }
  $effect(() => {
    if (recording && (!p.playing || p.time >= (p.b ?? p.end))) {
      stop();
      p.pause();
    }
  });
  onDestroy(() => {
    stop();
    recorder = undefined;
    if (clipUrl) URL.revokeObjectURL(clipUrl);
  });
  function go() {
    const parts = target.trim().split(':').map(Number);
    const t = parts.length === 2 ? parts[0]! * 60 + parts[1]! : parts[0]!;
    if (target && parts.length <= 2 && Number.isFinite(t)) {
      p.seek(t * 1000);
      options = false;
    }
  }
  function key(e: KeyboardEvent) {
    if (
      options ||
      e.altKey ||
      e.ctrlKey ||
      e.metaKey ||
      e.defaultPrevented ||
      document.querySelector(
        '[role="dialog"][data-state="open"],[role="alertdialog"][data-state="open"],dialog[open]',
      ) ||
      (e.target as HTMLElement)?.closest('input,select,textarea,[contenteditable]')
    )
      return;
    if ((e.target as HTMLElement)?.closest('button,a') && e.code === 'Space') return;
    switch (e.code) {
      case 'Space':
        p.toggle();
        break;
      case 'ArrowLeft':
        p.seek(p.time - (e.shiftKey ? 5000 : 1000));
        break;
      case 'ArrowRight':
        p.seek(p.time + (e.shiftKey ? 5000 : 1000));
        break;
      case 'Comma':
        p.step(-1);
        break;
      case 'Period':
        p.step(1);
        break;
      case 'Home':
        p.seek(0);
        break;
      case 'End':
        p.seek(p.end);
        break;
      case 'KeyV':
        if (!e.repeat) p.toggleAuto();
        break;
      case 'KeyM':
        session.moveTimeline(e.shiftKey ? -1 : 1, true);
        break;
      case 'KeyE':
        session.moveTimeline(e.shiftKey ? -1 : 1);
        break;
      case 'KeyB':
        p.bookmark('');
        break;
      case 'BracketLeft':
        p.a = p.time;
        p.loop = false;
        break;
      case 'BracketRight':
        p.b = p.time;
        p.loop = false;
        break;
      case 'KeyL':
        p.toggleLoop();
        break;
      default:
        return;
    }
    e.preventDefault();
  }
</script>

<svelte:window onkeydown={key} />
{#if clipUrl}<Button
    href={clipUrl}
    download={recorder?.mimeType.includes('mp4') ? 'Replay.mp4' : 'Replay.webm'}
  >
    Save recorded clip
  </Button>{/if}
{#if replay.mode === 3 || p.visibleSecond?.mode === 3}
  {@const useB = replay.mode !== 3}
  <ManiaSpeed
    replay={useB ? p.visibleSecond! : replay}
    map={useB ? (p.secondMap ?? map) : map}
    time={useB ? p.secondTime : p.time}
    bind:value={p.maniaSpeed}
  />
{/if}
{#if replay.mode === 3 && p.visibleSecond?.mode === 3}
  <ManiaSpeed
    label="Second mania scroll speed"
    grid
    replay={p.visibleSecond}
    map={p.secondMap ?? map}
    time={p.secondTime}
    bind:value={p.secondSpeed}
  />
{/if}
<VolumeOverlay
  bind:music={p.music}
  bind:effects={p.effects}
  active={!!canvas?.getClientRects().length}
/>
<ReplayWorkspace
  floating={p.floatingInputs
    ? {
        label: 'recorded inputs',
        x: p.inputX,
        y: p.inputY,
        move: (x, y) => {
          p.inputX = x;
          p.inputY = y;
        },
      }
    : undefined}
  hideTimeline={panels.open.includes('timeline')}
  hideSide={panels.open.includes('inspector')}
  bind:canvas
  skinHud={hasPlaybackHud(p.skin, replay.mode) ||
    (!!p.visibleSecond && p.comparisonView === 'split')}
  background={p.background}
  dim={p.dim}
  mode={p.layout}
  fullscreenTimeline={p.layout === 'compare' ? undefined : p.fullscreenTimeline}
  enterFullscreen={p.layout === 'compare' ? undefined : viewer.enterFullscreen}
  fullscreenError={(message) => (p.problem = message)}
  playing={p.playing}
  position={p.time}
  duration={p.end}
  markers={session.timeline}
  selected={session.timelineIndex}
  {difficulty}
  density={p.showWave && p.waveform ? p.waveform : p.density}
  waveform={p.showWave}
  bind:compact={p.compactTimeline}
  format={stamp}
  seek={(t) => p.seek(t)}
  scrub={(v) => p.scrub(v)}
  jump={(i) => session.jumpTimeline(i)}
  bind:volume={p.volume}
  loopStart={p.a}
  loopEnd={p.b}
  looping={p.loop}
  {lanes}
  summary={session.timeline === p.markers
    ? p.summary
    : session.timeline.filter((m) => m.kind === 'miss').length + ' visible estimated misses'}
>
  {#snippet readout()}
    <Layout kind="tight">
      {#each [session.primary, p.visibleSecond ? session.secondary : undefined] as t, i (i)}
        {#if t}
          {@const line = session.input(t)}
          <Text size="small" truncate>
            {t.id} · {t.replay.player} · {stamp(Math.max(0, p.time + t.shift))}
          </Text>
          <InputLights items={line.items} paired={line.paired} compact />
        {/if}
      {/each}
      {#if p.layout !== 'compare' && p.showInputHistory}
        <InputTimeline lanes={inputRows(p)} position={p.time} format={stamp} />
      {/if}
    </Layout>
  {/snippet}
  {#snippet timelineAction()}<Detach {panels} name="timeline" />{/snippet}
  {#snippet inputStrip()}
    {#if comparingWindows && session.selected}
      <Layout kind="review">
        <strong>Selected inputs</strong>
        {#each session.slotsFor(session.selected.id) as t (t.id)}
          {@const line = session.input(t)}
          <Layout kind="line">
            <Text size="small" truncate>{t.id} · {t.replay.player}</Text>
            <InputLights items={line.items} paired={line.paired} compact />
          </Layout>
        {/each}
        {#if !panels.open.includes('timeline')}
          <Button
            size="sm"
            variant="ghost"
            aria-pressed={p.showLanes}
            onclick={() => (p.showLanes = !p.showLanes)}
          >
            {p.showLanes ? 'Hide input lanes' : 'Show input lanes'}
          </Button>
        {/if}
        <Button size="sm" variant="outline" onclick={() => (p.page = 'inputs')}>
          <Icon name="Layers" />All inputs
        </Button>
      </Layout>
    {/if}
  {/snippet}
  {#snippet fullActions()}
    <ReplayMods {p} />
    {#if recording && p.layout !== 'compare' && !p.fullscreenTimeline}
      <Button variant="destructive" onclick={stop}>Stop recording</Button>
    {/if}
  {/snippet}
  {#snippet overlay()}
    <Layout kind="row">
      {#if p.layout !== 'study' && !p.floatingInputs}
        <InputLights items={lights(replay, map, p.time, p.skin, p.inputs)} />
      {/if}
      <Text tone="accent" size="large">
        {replay.accuracy == null ? '' : replay.accuracy.toFixed(2) + '% final'}
      </Text>
    </Layout>
  {/snippet}
  {#snippet side()}
    <Inspector
      {p}
      {viewer}
      links={panels.links}
      {compareLink}
      openSecond={() => p.load(() => viewer.open(), true)}
    >
      {#snippet actions()}<Detach {panels} name="inspector" />{/snippet}
    </Inspector>
  {/snippet}
  {#snippet controls(minimal: boolean)}
    <ReplayTransport
      {minimal}
      playing={p.playing}
      auto={p.replay?.auto}
      position={p.time}
      duration={p.end}
      format={stamp}
      markers={session.timeline}
      seek={(n) => p.seek(n)}
      toggle={() => p.toggle()}
      step={(dir) => p.step(dir)}
      move={(dir) => session.moveTimeline(dir)}
    />
    <Layout kind="row">
      {#if !minimal}
        {#if p.layout === 'theater'}<Button
            variant="secondary"
            size="sm"
            onclick={() => (p.layout = 'study')}
          >
            <Icon name="PanelRightOpen" />Inspector
          </Button>{/if}
        <Button
          variant="ghost"
          size="sm"
          onclick={() => {
            p.a = p.time;
            p.loop = false;
            if (p.b !== undefined && p.b <= p.a) p.b = undefined;
          }}
        >
          {p.a === undefined ? 'Set A' : 'A ' + stamp(p.a)}
        </Button>
        <Button
          variant="ghost"
          size="sm"
          disabled={p.time <= (p.a ?? 0)}
          onclick={() => {
            p.a ??= 0;
            p.b = p.time;
            p.loop = false;
          }}
        >
          {p.b === undefined ? 'Set B' : 'B ' + stamp(p.b)}
        </Button>
        <Button
          variant={p.loop ? 'default' : 'secondary'}
          size="sm"
          aria-pressed={p.loop}
          disabled={p.b === undefined}
          onclick={() => p.toggleLoop()}
        >
          <Icon name="Repeat2" />Loop {p.loop ? 'on' : 'off'}
        </Button>
        {#if p.a !== undefined}<Button
            variant="ghost"
            size="icon-sm"
            aria-label="Clear loop"
            onclick={() => p.clearLoop()}
          >
            <Icon name="X" />
          </Button>{/if}
      {/if}
      <Select compact label="Playback speed" options={rateOptions} bind:value={p.rate} />
      {#if recording}<Button variant="destructive" onclick={stop}>Stop recording</Button>{/if}
    </Layout>
  {/snippet}
</ReplayWorkspace>
<Modal
  bind:open={options}
  title="Viewer options"
  description={'Active mods · ' + modText(replay) + ' · Map rate ' + p.mapRate + '×'}
>
  <Layout kind="inset">
    <Layout kind="duo">
      <Layout kind="compact">
        <Layout kind="between">
          <Layout kind="line"><Icon name="Headphones" /><Text>Audio</Text></Layout>
          <Button size="sm" variant="outline" disabled={!!audioMuted} onclick={audition}>
            <Icon name="Volume2" />Test hit
          </Button>
        </Layout>
        <PlaybackLevels {p} />
        <Note live>
          {audioMuted ||
            audioProblem ||
            (sampleSource.clip
              ? 'Skin sample · ' + sampleSource.name
              : 'Built-in hitsound · no matching skin sample')}
        </Note>
      </Layout>
      <DisplayOptions {p} workerStatus={() => unlimited.status()}>
        {#if canAnalyze}
          <Checkbox
            label="Analysis cursor"
            description="Show the recorded path, frame dots and clicks instead of the skin cursor. A cross marks the left action and a plus marks the right."
            bind:checked={p.analysisCursor}
          />
        {/if}
      </DisplayOptions>
    </Layout>
    {#if p.layout !== 'compare'}
      <Checkbox label="Show timeline in fullscreen" bind:checked={p.fullscreenTimeline} />
    {/if}
    <Checkbox
      label="Show input hold history in the main viewer"
      bind:checked={p.showInputHistory}
    />
    {#if replay.mode === 1 || p.secondary?.mode === 1}
      <Layout kind="compact">
        <TaikoInputs bind:order={p.inputs.order} bind:layout={p.inputs.layout} />
        <Checkbox
          label="Flash blue rims and orange dons instead of theme colors"
          bind:checked={p.inputs.taiko}
        />
      </Layout>
    {/if}
    {#if replay.mode === 3 || p.secondary?.mode === 3}
      <Checkbox label="Use mania skin colors for pressed keys" bind:checked={p.inputs.mania} />
    {/if}
    <PlayerFlag {viewer} {replay} second={p.visibleSecond} secondId={p.secondId} />
    {#if replay.mode === 0 || replay.mode === 2 || p.layout === 'compare'}
      <Layout kind="compact">
        <Layout kind="between">
          <Layout kind="line">
            <Icon name="Palette" /><Text>
              {replay.mode === 0 ? 'Cursor colors' : 'Player colors'}
            </Text>
          </Layout>
          <Button size="sm" variant="ghost" onclick={() => p.resetColors()}>
            <Icon name="RotateCcw" />Reset colors
          </Button>
        </Layout>
        <Layout kind="duo">
          <MediaControl
            compactColor
            label={replay.mode === 0 ? 'Cursor A' : 'Player A'}
            bind:value={p.colors[0]}
          />
          <MediaControl
            compactColor
            label={(replay.mode === 0 ? 'Cursor ' : 'Player ') + p.secondId}
            bind:value={p.colors[1]}
          />
        </Layout>
      </Layout>
    {/if}
    <Layout kind="compact">
      <Layout kind="line"><Icon name="Clapperboard" /><Text>Playback</Text></Layout>
      <Layout kind="row">
        <Button
          size="sm"
          variant="secondary"
          onclick={() => {
            p.seek(0);
            options = false;
          }}
        >
          Restart
        </Button>
        <Button
          size="sm"
          variant="secondary"
          onclick={() => {
            p.seek((map.objects[0]?.time ?? 0) - 1500);
            options = false;
          }}
        >
          Skip intro
        </Button>
        <Button
          size="sm"
          variant="secondary"
          onclick={() => {
            p.layout = 'theater';
            options = false;
          }}
        >
          Theater
        </Button>
        <Button
          size="sm"
          variant="secondary"
          disabled={p.a === undefined ||
            p.b === undefined ||
            p.b <= p.a ||
            p.b - p.a > 120000 ||
            recording}
          onclick={clip}
        >
          Record A–B clip
        </Button>
      </Layout>
      <Note>Set A and B up to two minutes apart to record a clip with audio.</Note>
      <Layout kind="between">
        <Note>
          Timeline · {p.showWave ? 'Audio waveform' : difficulty ? 'Difficulty' : 'Object density'}
        </Note>
        <Button
          size="sm"
          variant="outline"
          disabled={p.readingWave || p.silent}
          onclick={() => {
            options = false;
            p.compactTimeline = false;
            void p.toggleWave();
          }}
        >
          {p.readingWave
            ? 'Reading audio…'
            : p.showWave
              ? difficulty
                ? 'Show difficulty'
                : 'Show object density'
              : 'Show audio waveform'}
        </Button>
      </Layout>

      <Layout kind="duo">
        <Layout kind="field-action">
          <Field label="Jump to time" placeholder="1:24.375" bind:value={target} /><Button
            onclick={go}
          >
            Go
          </Button>
        </Layout>
        <Layout kind="field-action">
          <Field label="Bookmark note" placeholder="Tricky section" bind:value={bookmark} /><Button
            onclick={() => {
              p.bookmark(bookmark);
              bookmark = '';
              options = false;
            }}
          >
            Bookmark
          </Button>
        </Layout>
      </Layout>
    </Layout>
    <Note>
      Space to play or pause · ← / → to seek · Shift to seek five seconds · V for Auto · M for next
      miss · E for next miss or break (Shift to go back) · B to bookmark · [ and ] to set a loop · L
      to toggle it
    </Note>
  </Layout>
</Modal>
