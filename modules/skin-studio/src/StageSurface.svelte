<script lang="ts">
  import { observeSurface } from '@osu-toolbox/module-replay-viewer/studio';
  import { untrack } from 'svelte';
  import {
    Button,
    Layout,
    Note,
    PreviewFrame,
    Select,
    startDraw,
    finishDraw,
  } from '@osu-toolbox/ui';
  import type { Beatmap, Replay, Skin } from '@osu-toolbox/module-replay-viewer/desktop';
  import { SongScene } from './song';
  import { drawResults, grades, type Grade } from './results';
  import { scenePlacements, drawSceneLayers } from './layout-geometry';
  import { layers } from './layout';
  let {
    skin,
    map,
    replay,
    scene,
    ratio,
    quality,
    grade,
    mods: syncedMods,
    setMods,
    setGrade,
    sample,
    choose,
  }: {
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
    choose: (value: string) => void;
  } = $props();
  const song = new SongScene();
  const mode = $derived(replay.mode);
  const stable = $derived(skin.client === 'stable');
  const results = $derived(scene === 'results');
  let canvas = $state<HTMLCanvasElement>();
  let size = $state(0);
  let title = $state(song.sampleTitle);
  let chosenGrade = $state<Grade>();
  const rank = $derived(
    (setGrade ? undefined : chosenGrade) ?? grades.find((g) => g.value === grade)?.value ?? 'A',
  );
  let mods = $state(false);
  let options = $state.raw<{ label: string; value: string }[]>([]);
  let selectedMod = $state('hidden');
  let selected = $state('');
  function refresh() {
    title = song.sampleTitle;
    mods = stable && song.phase(performance.now()) === 'mods';
    if (!mods) return;
    options = song
      .availableMods()
      .filter((m) => !m.previewOnly)
      .map((m) => ({ value: m.key, label: m.title }));
    if (!options.some((m) => m.value === selectedMod)) selectedMod = options[0]?.value ?? '';
    selected = options
      .filter((m) => song.selectedMods.has(m.value))
      .map((m) => m.label)
      .join(' · ');
  }
  $effect(() => {
    if (scene === 'mods' && stable) song.showMods(mode);
    else song.close();
    // Updates to the skin itself leave the open menu and the user's choices intact.
    untrack(refresh);
  });
  $effect(() => {
    if (scene !== 'mods' || syncedMods === undefined || !stable) return;
    song.replaceMods(syncedMods);
    untrack(refresh);
  });
  function publishMods() {
    setMods?.([...song.selectedMods].join(','));
  }
  function click(x: number, y: number) {
    update(song.click(x, y, performance.now(), !stable));
  }
  function update(key?: string) {
    if (key) sample(key);
    const isOpen = song.phase(performance.now()) === 'mods';
    if (stable && isOpen && mods) publishMods();
    if (stable && isOpen !== mods) choose(isOpen ? 'mods' : 'song-select');
    refresh();
  }
  $effect(() => {
    if (!canvas) return;
    const el = canvas;
    return observeSurface([el], quality, () => size++);
  });
  let positions = $derived(
    !stable && !results
      ? scenePlacements(
          layers(skin.sceneFiles ?? {}, mode, 'song-select'),
          ratio,
          'song-select',
          mode,
          skin,
          canvas?.getContext('2d') ?? undefined,
          title,
          rank,
        )
      : [],
  );
  $effect(() => {
    const ctx = canvas?.getContext('2d');
    if (!ctx || !size) return;
    if (results) {
      const start = startDraw(ctx.canvas, skin);
      drawResults(ctx, skin, map, replay, rank, true);
      finishDraw(start);
      return;
    }
    const look = skin,
      editorLayers = positions,
      currentMode = mode,
      isLazer = !stable;
    let raf = 0;
    function draw(now: number) {
      if (!ctx) return;
      const start = startDraw(ctx.canvas, look);
      song.draw(ctx, look, currentMode, now, isLazer);
      if (isLazer && song.phase(now, true) !== 'loading')
        drawSceneLayers(ctx, editorLayers, replay);
      finishDraw(start);
      raf = requestAnimationFrame(draw);
    }
    draw(performance.now());
    return () => cancelAnimationFrame(raf);
  });
</script>

<svelte:window
  onkeydown={(e) => {
    if (stable && !results) update(song.shortcut(e));
  }}
/>
<PreviewFrame
  hover={(point) => (song.hover = point)}
  detached
  label={results ? 'Linked score results' : 'Linked song select'}
  {ratio}
  bind:canvas
  hit={results ? undefined : click}
/>
<Layout kind="row">
  {#if results}
    <Select
      label="Result grade"
      options={grades}
      bind:value={
        () => rank,
        (v) => {
          chosenGrade = v as Grade;
          setGrade?.(v);
        }
      }
    />
  {:else if mods}
    <Select compact label="Modifier" {options} bind:value={selectedMod} />
    <Button
      size="sm"
      variant="outline"
      onclick={() => {
        const key = song.toggleMod(selectedMod);
        if (key) sample(key);
        publishMods();
        refresh();
      }}
    >
      Toggle mod
    </Button>
    <Button
      size="sm"
      variant="outline"
      onclick={() => {
        song.resetMods();
        publishMods();
        refresh();
      }}
    >
      Reset mods
    </Button>
    <Button size="sm" variant="outline" onclick={() => choose('song-select')}>Done</Button>
    <Note live>{selected || 'No mods'}</Note>
  {:else}
    <Button
      size="sm"
      variant="outline"
      onclick={() => {
        song.open(performance.now());
        sample('select-expand');
      }}
    >
      Open song
    </Button>
    {#if stable}<Button size="sm" variant="outline" onclick={() => choose('mods')}>
        Mods
      </Button>{/if}
    <Button
      size="sm"
      variant="ghost"
      onclick={() => {
        song.close();
        refresh();
      }}
    >
      Close menu
    </Button>
    <Note>{title}</Note>
  {/if}
</Layout>
