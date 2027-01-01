<script lang="ts">
  import {
    observeSurface,
    DisplayOptions,
    PlaybackLevels,
    setReplayAcceleration,
    ManiaSpeed,
    PlayerFlag,
  } from '@osu-toolbox/module-replay-viewer/studio';
  import { onMount, tick, untrack } from 'svelte';
  import { SvelteMap } from 'svelte/reactivity';
  import {
    PreviewFrame,
    startDraw,
    finishDraw,
    Modal,
    Layout,
    Button,
    Icon,
    Note,
    Select,
    MediaControl,
    Checkbox,
    RangeField,
    Field,
  } from '@osu-toolbox/ui';
  import { paint, stamp, modes, type Skin } from '@osu-toolbox/module-replay-viewer/studio';
  import {
    attributeLabels,
    nativeTypefaces,
    nativeWeights,
  } from '@osu-toolbox/module-replay-viewer/skin-layout';
  import { addGroup, hudGroups, anchors, layers, type LayoutScene, type Layer } from './layout';
  import { readText, setText, patchIni, layerKey, matches } from './draft';

  import type { Studio } from './studio.svelte';

  import { skinPath } from './layout-text';
  import { SongScene } from './song';
  import { grades, drawResults, type Grade } from './results';
  import {
    previewBounds,
    scenePlacements,
    drawSceneLayers,
    logicalHeight,
    movePatch,
    resizePatch,
    snapOffset,
    type Snap,
  } from './layout-geometry';
  import { hudBoundsReader } from './hud-bounds';
  import SkinControls from './SkinControls.svelte';
  import LayoutPresets from './LayoutPresets.svelte';
  import PreviewAudio from './PreviewAudio.svelte';
  let { s }: { s: Studio } = $props();
  const p = untrack(() => s.p);
  const song = new SongScene();
  if (untrack(() => s.modsOpen && s.scene === 'song-select' && s.draft?.client === 'stable'))
    song.showMods(untrack(() => s.mode));
  $effect(() => {
    if (s.scene === 'song-select' && stable && s.modsOpen) {
      song.showMods(s.mode);
      song.replaceMods(s.links.mods);
    } else if (song.phase(performance.now()) === 'mods') song.close();
  });
  function updateMenu() {
    s.modsOpen = stable && song.phase(performance.now()) === 'mods';
    if (s.modsOpen) s.links.mods = [...song.selectedMods].join(',');
  }
  let canvas = $state<HTMLCanvasElement>();
  let other = $state<HTMLCanvasElement>();
  let donorSkin = $derived(p.reference);
  let problem = $derived(s.previewError);
  let ratio = $derived(Number(s.ratio.split(':')[0]) / Number(s.ratio.split(':')[1]));
  let songSelect = $derived(s.scene === 'song-select');
  let results = $derived(s.scene === 'results');
  let editor = $derived(s.view === 'edit' && !s.layoutReview);
  let comparison = $derived(s.view === 'compare' || s.view === 'wipe');
  let stable = $derived(s.draft!.client === 'stable');
  let flagOpen = $state(false);
  let options = $state(false);
  let properties = $state(true);
  let snap = $state<Snap>('off');
  let grade = $derived(s.grade);
  let previewLabel = $derived(
    songSelect ? 'Song select preview' : results ? 'Results preview' : 'Gameplay preview',
  );
  let modeMark = $derived(s.bookmarks[s.mode]);
  let size = $state(0);
  let busy = $derived(s.preparing);
  let layer = $derived(s.layer);
  const opts = (values: string[]) => values.map((value) => ({ label: value, value }));
  function label(name: string) {
    return name.replace(/^(Default|Legacy|Argon)/, '').replace(/([a-z])([A-Z])/g, '$1 $2');
  }
  const rows = new SvelteMap<string, HTMLElement>();
  async function insertGroup(title: (typeof hudGroups)[number]) {
    if (stable || s.layoutReview || s.scene !== 'hud' || !s.draft) return;
    const next = addGroup(s.draft.files, title);
    s.edit(next.files);
    inspectLayer(next.id);
    s.notice = 'Added ' + title + ' to the global HUD. Move the group or edit its nested layers.';
    await tick();
    rows.get(next.id)?.focus();
  }
  let sampleTitle = $state(song.sampleTitle);
  const title = $derived(songSelect ? sampleTitle : (p.map?.title ?? ''));
  const renderRatio = $derived.by(() => {
    // The backing store rounds each dimension independently at fractional DPI.
    if (size && canvas?.height) return canvas.width / canvas.height;
    return ratio;
  });
  const readBounds = hudBoundsReader();
  // Bound readback during playback. A paused frame always measures at its exact time.
  const sampleTime = $derived(p.playing ? Math.floor(p.time / 100) : p.time);
  function measurement() {
    if (!editor || stable || songSelect || results || !p.map || !p.replay) return;
    void sampleTime;
    void p.hudRevision;
    return readBounds(
      p.skin,
      p.map,
      p.replay,
      untrack(() => p.time),
    );
  }
  const placements = $derived(
    stable
      ? []
      : scenePlacements(
          s.stack,
          renderRatio,
          s.scene,
          s.mode,
          p.skin,
          canvas?.getContext('2d') ?? undefined,
          title,
          grade,
          measurement(),
          p.replay && !p.replay.auto && p.replay.version < 30_000_000 ? 8 : 0,
          p.replay,
        ),
  );
  const otherPlacements = $derived(
    s.donor?.client === 'lazer' && donorSkin
      ? scenePlacements(
          layers(s.donor.files, s.mode, s.scene),
          ratio,
          s.scene,
          s.mode,
          donorSkin,
          other?.getContext('2d') ?? undefined,
          title,
          grade,
          undefined,
          0,
          p.replay,
        )
      : [],
  );
  // Drag the whole group unless a nested field is selected in Layers.
  const groupIds = $derived(new Set(s.stack.filter((item) => item.group).map((item) => item.id)));
  function layerName(item: Layer) {
    if (item.parentId && groupIds.has(item.parentId) && item.attribute !== undefined)
      return item.attribute === 2
        ? 'Overall difficulty'
        : (attributeLabels[item.attribute] ?? label(item.name));
    return label(item.name);
  }
  let points = $derived(
    editor
      ? placements
          .filter(
            ({ layer: item }) =>
              !item.parentId || item.id === layer?.id || !groupIds.has(item.parentId),
          )
          .map((item) => {
            return {
              id: item.layer.id,
              name: layerName(item.layer),
              selected: item.layer.id === layer?.id,
              movable: item.layer.movable && s.canChange(item.layer.id),
              ...previewBounds(item, renderRatio, ratio),
            };
          })
      : [],
  );
  function inspectLayer(id: string) {
    s.layerId = id;
    properties = true;
  }
  function adjust(id: string, x: number, y: number): [number, number] {
    const item = placements.find((p) => p.layer.id === id);
    if (!item) return [x, y];
    const [dx, dy] = snapOffset(
      item,
      placements,
      (x * logicalHeight * renderRatio) / ratio,
      y * logicalHeight,
      renderRatio,
      snap,
    );
    return [((dx / logicalHeight) * ratio) / renderRatio, dy / logicalHeight];
  }
  function move(id: string, x: number, y: number, keyboard = false) {
    const target = placements.find((p) => p.layer.id === id);
    if (!target?.layer.movable) return;
    s.update(
      movePatch(
        target,
        x * logicalHeight * (keyboard ? 1 : renderRatio / ratio),
        y * logicalHeight,
      ),
      id,
    );
  }
  function resize(id: string, x: number, y: number, keyboard = false) {
    const target = placements.find((p) => p.layer.id === id);
    if (!target?.layer.movable) return;
    s.update(
      resizePatch(
        target,
        x * logicalHeight * (keyboard ? 1 : renderRatio / ratio),
        y * logicalHeight,
      ),
      id,
    );
  }
  $effect(() => {
    const elements = [canvas, other].filter((el): el is HTMLCanvasElement => !!el);
    return observeSurface(elements, p.quality, () => size++);
  });
  function draw(el: HTMLCanvasElement, skin: Skin) {
    const ctx = el.getContext('2d');
    if (!ctx) return;
    const started = startDraw(el, skin);
    try {
      const isStable = el === canvas ? stable : s.donor?.client === 'stable';
      const overlay = el === canvas ? placements : otherPlacements;
      if (songSelect) {
        song.draw(ctx, skin, s.mode, performance.now(), !isStable);
        if (!isStable && song.phase(performance.now(), true) !== 'loading')
          drawSceneLayers(ctx, overlay, p.replay);
        return;
      }
      if (!p.map || !p.replay) return;
      if (results) {
        const files = el === canvas ? (s.layoutReview?.files ?? s.draft?.files) : s.donor?.files;
        drawResults(
          ctx,
          skin,
          p.map,
          p.replay,
          grade,
          isStable || !!(skin.lazer && ['classic', 'retro'].includes(skin.lazer.base)),
          !isStable && !!files && !!skinPath(files, 'Results.json'),
        );
        if (!isStable)
          drawSceneLayers(ctx, overlay, p.replay, { skin, map: p.map, replay: p.replay, grade });
        return;
      }
      paint(ctx, {
        previewHud: true,
        maniaSpeed: p.maniaSpeed,
        map: p.map,
        replay: p.replay,
        time: p.time,
        skin,
        second: null,
        colors: [p.colors[0], p.colors[1]],
        cursorSize: p.cursorSize,
        trails: p.trails,
        showFlashlight: p.showFlashlight,
        showHidden: p.showHidden,
      });
    } finally {
      finishDraw(started);
    }
  }
  const leftVisible = $derived(s.view !== 'wipe' || s.split > 0);
  const rightVisible = $derived(s.view !== 'wipe' || s.split < 1);
  $effect(() => {
    if (!canvas || !size) return;
    void p.hudRevision;
    setReplayAcceleration(p.acceleration);
    if (songSelect) {
      let request = 0;
      function sync() {
        if (canvas && leftVisible) draw(canvas, p.skin);
        if (rightVisible && other && donorSkin) draw(other, donorSkin);
        request = requestAnimationFrame(sync);
      }
      request = requestAnimationFrame(sync);
      return () => cancelAnimationFrame(request);
    }
    if (leftVisible) draw(canvas, p.skin);
    if (rightVisible && other && donorSkin) draw(other, donorSkin);
  });
  function sample(key?: string) {
    updateMenu();
    if (key) p.audio.menu('main', p.skin.sounds[key]);
  }
  function hit(x: number, y: number) {
    sample(song.click(x, y, performance.now(), !stable));
    sampleTitle = song.sampleTitle;
  }
  function mania(key: string, value: number | null) {
    if (value === null) return;
    const files = s.draft!.files;
    s.edit(
      setText(
        files,
        'skin.ini',
        patchIni(readText(files), 'Mania', key, String(value), p.map?.cs ?? 4),
      ),
    );
  }
  let art = $derived(p.background || undefined);
  let selectedMod = $state('hidden');
  let modOptions = $derived.by(() => {
    if (s.mode >= 0)
      return song
        .availableMods()
        .filter((m) => !m.previewOnly)
        .map((item) => ({ value: item.key, label: item.title }));
    return [];
  });
  function menuKey(e: KeyboardEvent) {
    if (!songSelect || !stable || e.defaultPrevented) return;
    const key = song.shortcut(e);
    if (!e.defaultPrevented) return;
    sample(key);
    sampleTitle = song.sampleTitle;
  }
  let help = $state(false);
  let context = $state(false);
  let helpButton = $state<HTMLButtonElement | null>(null);
  let addButton = $state<HTMLButtonElement | null>(null);
  let inspector = $state<HTMLButtonElement | null>(null);
  let opener: HTMLElement;
  let destination: 'source' | 'properties' | 'row' = 'source';
  function openActions(id: string, trigger: HTMLElement) {
    if (!editor || stable || s.busy) return;
    s.layerId = id;
    opener = trigger;
    destination = 'source';
    context = true;
  }
  function restoreFocus() {
    if (destination === 'source' && opener?.isConnected) return opener;
    const target = destination === 'properties' ? inspector : (rows.get(s.layerId) ?? addButton);
    target?.scrollIntoView({ block: 'nearest' });
    return target ?? null;
  }
  const protectedSelection = $derived(layer && s.protectedLayer(layer.id));
  const positions = [
    ['Left', 'CentreLeft'],
    ['Center', 'Centre'],
    ['Right', 'CentreRight'],
    ['Top', 'TopCentre'],
    ['Bottom', 'BottomCentre'],
  ] as const;
  function command(action: 'up' | 'down' | 'duplicate' | 'delete') {
    s.update(action);
    destination = 'row';
    context = false;
  }
  const draftId = $derived(s.draft?.id);
  $effect(() => {
    void draftId;
    void s.scene;
    void s.mode;
    s.resetLocks();
  });
  let zoom = $state('1');
  let full = $state(false);
  let exitButton = $state<HTMLButtonElement | null>(null);
  let fullButton = $state<HTMLButtonElement | null>(null);
  let changing = false;
  let owned = false;
  let mounted = false;
  onMount(() => {
    mounted = true;
    if (s.focusAddedLayer) {
      s.focusAddedLayer = false;
      void tick().then(() => rows.get(s.layerId)?.focus());
    }
    const root = document.documentElement;
    const attribute = 'data-window-fullscreen';
    const sync = () => {
      full = root.hasAttribute(attribute) || document.fullscreenElement === root;
      if (!full) {
        owned = false;
        if (document.activeElement === exitButton) void tick().then(() => fullButton?.focus());
      }
    };
    const observer = new MutationObserver(sync);
    observer.observe(root, { attributeFilter: [attribute] });
    document.addEventListener('fullscreenchange', sync);
    sync();
    return () => {
      mounted = false;
      observer.disconnect();
      document.removeEventListener('fullscreenchange', sync);
      if (owned) void leaveFullscreen();
    };
  });
  async function leaveFullscreen() {
    try {
      if (document.fullscreenElement === document.documentElement) await document.exitFullscreen();
      else await s.bridge?.fullscreen?.('exit');
    } catch {
      if (mounted) s.problem = 'Unable to exit fullscreen. Try F11.';
    }
  }
  async function fullscreen() {
    if (changing) return;
    changing = true;
    try {
      if (full) {
        await leaveFullscreen();
        await tick();
        fullButton?.focus();
        fullButton?.scrollIntoView({ block: 'nearest' });
      } else {
        if (s.bridge?.fullscreen) owned = await s.bridge.fullscreen('toggle');
        else {
          await document.documentElement.requestFullscreen();
          owned = true;
        }
        if (!mounted && owned) await leaveFullscreen();
        await tick();
        exitButton?.focus({ preventScroll: true });
      }
    } catch {
      s.problem = 'Fullscreen is unavailable in this window.';
    } finally {
      changing = false;
    }
  }
</script>

<Modal
  title="Workspace help"
  description="Edit the current working copy."
  bind:open={help}
  returnFocus={() => helpButton}
>
  <Layout kind="inset">
    <strong>Fullscreen</strong>
    <Note>
      Press F11 or Alt+Enter to toggle fullscreen. Use Exit fullscreen or Escape to return. Ctrl+Z
      undoes an edit and Ctrl+Y redoes it.
    </Note>
    <strong>Layers</strong>
    <Note>
      In Edit, right-click a lazer layer or its preview outline. With either focused, press
      Shift+F10 or the Menu key. Tab to a command and press Enter. Escape closes the dialog. Stable
      uses fixed positions.
    </Note>
    <strong>Position and order</strong>
    <Note>
      Drag an outline or focus it and use the arrow keys. Hold Shift for steps of ten. Double-click
      or press Shift+Enter on an outline for properties. Alignment snaps to the chosen edge midpoint
      or center of the parent. Move up or down changes sibling order.
    </Note>
    <strong>Groups and locks</strong>
    <Note>
      Add Player Info or Current Map Info to the lazer gameplay HUD. Select a nested field to edit
      it separately. Duplicating or removing a group includes its children. A lock protects a layer
      and its group from changes. Locks clear when you leave the workspace or change skin, scene or
      mode.
    </Note>
    <strong>Working copy</strong>
    <Note>
      Ctrl+S opens save review. Ctrl+Z undoes an edit. Ctrl+Y or Ctrl+Shift+Z redoes it. Use Command
      on macOS.
    </Note>
    <Button onclick={() => (help = false)}>Close help</Button>
  </Layout>
</Modal>
<Modal
  title="Layer actions"
  description={layer ? layerName(layer) : 'Select a layer'}
  returnFocus={restoreFocus}
  bind:open={context}
>
  {#if layer}<Layout kind="inset">
      <strong>{layerName(layer)} · {layer.parentId ? 'Nested' : layer.scope}</strong>
      {#if protectedSelection && !s.locked.has(layer.id)}
        <Note>Unlock the related layer in Layers to edit this group.</Note>
      {/if}
      <Layout kind="row">
        <Button
          disabled={!s.canChange(layer.id)}
          onclick={async () => {
            inspectLayer(layer!.id);
            await tick();
            destination = 'properties';
            context = false;
          }}
        >
          Edit properties
        </Button>
        <Button
          variant="outline"
          disabled={s.busy || (protectedSelection && !s.locked.has(layer.id))}
          onclick={() => {
            s.toggleLock(layer!.id);
            context = false;
          }}
        >
          {s.locked.has(layer.id) ? 'Unlock' : 'Lock'} layer
        </Button>
      </Layout>
      <strong>
        Align to {layer.parentId ? 'parent' : layer.scope === 'global' ? 'canvas' : 'frame'}
      </strong>
      <Layout kind="row">
        {#each positions as [title, anchor] (anchor)}
          <Button
            variant="outline"
            disabled={!layer.movable || !s.canChange(layer.id)}
            onclick={() => {
              s.update({ anchor, origin: anchor, x: 0, y: 0 });
              context = false;
            }}
          >
            {title}
          </Button>
        {/each}
      </Layout>
      <strong>Layer order</strong>
      <Layout kind="row">
        {#each ['up', 'down', 'duplicate', 'delete'] as const as action (action)}
          <Button
            variant={action === 'delete' ? 'destructive' : 'outline'}
            disabled={!s.canChange(layer.id, action)}
            onclick={() => command(action)}
          >
            {{ up: 'Move up', down: 'Move down', duplicate: 'Duplicate', delete: 'Remove' }[action]}
          </Button>
        {/each}
      </Layout>
      {#if layer.group}<Note>Duplicate and Remove include all nested layers.</Note>{/if}
    </Layout>{/if}
</Modal>

<svelte:window onkeydown={menuKey} />

{#if full}
  <Layout kind="sticky-actions">
    <Note>{s.ratio} · {editor ? 'Edit' : previewLabel}</Note>
    <Button
      size="sm"
      variant="outline"
      bind:ref={exitButton}
      onclick={fullscreen}
      aria-keyshortcuts="Escape F11 Alt+Enter"
    >
      Exit fullscreen
    </Button>
  </Layout>
{/if}

<Layout kind="strip">
  <Select
    compact
    label="Scene"
    options={[
      { label: 'Gameplay HUD', value: 'hud' },
      ...(!stable ? [{ label: 'Playfield', value: 'playfield' }] : []),
      { label: 'Song select', value: 'song-select' },
      ...(stable ? [{ label: 'Mods menu', value: 'mods' }] : []),
      { label: 'Results', value: 'results' },
    ]}
    bind:value={
      () => (stable && songSelect && s.modsOpen ? 'mods' : s.scene),
      (v) => {
        if (v === 'mods') {
          song.showMods(s.mode);
          v = 'song-select';
        } else song.close();
        updateMenu();
        s.scene = v as LayoutScene;
        s.layerId = '';
        if (!s.links.slots.length && (v === 'song-select' || v === 'results')) p.pause();
      }
    }
  />
  <Select
    compact
    label="Preview mode"
    bind:value={() => String(s.mode), (v) => s.run(() => s.switchMode(+v))}
    options={modes.map((label, i) => ({ label, value: String(i) }))}
  />
  <Select
    compact
    label="Aspect ratio"
    options={opts(['16:9', '16:10', '4:3', '21:9', '32:9', '5:4', '3:2', '1:1', '9:16'])}
    bind:value={s.ratio}
  />
  <Button size="sm" variant="outline" onclick={() => (options = true)}>
    <Icon name="SlidersHorizontal" />Viewer options
  </Button>
  <Modal
    bind:open={options}
    title="Viewer options"
    description="Skin Studio remembers these settings separately from Replay Viewer."
  >
    <Layout kind="inset">
      <Layout kind="duo">
        <Layout kind="compact">
          <Layout kind="line"><Icon name="Headphones" /><strong>Audio</strong></Layout>
          <MediaControl label="Master volume" bind:value={p.volume} />
          <PlaybackLevels {p} />
        </Layout>
        <Layout kind="compact">
          <DisplayOptions {p} />
          {#if p.replay?.mode === 0 || p.replay?.mode === 2}
            <MediaControl
              compactColor
              label="Preview cursor color"
              bind:value={() => p.colors[0], (color) => p.setCursorColor(String(color))}
            />
          {/if}
          <Checkbox label="Hidden visuals" bind:checked={p.showHidden} />
          <Checkbox label="Flashlight visuals" bind:checked={p.showFlashlight} />
        </Layout>
      </Layout>
      {#if p.replay?.mode === 3 && p.map}
        <ManiaSpeed replay={p.replay} map={p.map} time={p.time} bind:value={p.maniaSpeed} />
      {/if}
    </Layout>
  </Modal>
  <Checkbox label="Grid" bind:checked={s.grid} />
  {#if editor && !stable}
    <Select
      label="Snap"
      options={[
        { label: 'Off', value: 'off' },
        { label: 'Grid', value: 'grid' },
        { label: 'Align to layers and frame', value: 'align' },
      ]}
      bind:value={() => snap, (value) => (snap = value as Snap)}
    />
  {/if}
  {#if !stable}
    <Button size="sm" variant="outline" disabled={!p.replay} onclick={() => (flagOpen = true)}>
      Player flag
    </Button>
    {#if p.replay}
      <Modal
        title="Preview player"
        description="Choose the country flag for this preview."
        bind:open={flagOpen}
      >
        <Layout kind="inset"><PlayerFlag viewer={s.viewer} replay={p.replay} /></Layout>
      </Modal>
    {/if}
    {#key [s.scene, s.mode, s.draft!.id].join('/')}<LayoutPresets {s} />{/key}
  {/if}
  <Layout kind="actions">
    <Button variant="outline" size="sm" bind:ref={helpButton} onclick={() => (help = true)}>
      Help
    </Button>{#if !full}
      <Button
        size="sm"
        variant="outline"
        bind:ref={fullButton}
        onclick={fullscreen}
        aria-keyshortcuts="F11 Alt+Enter"
      >
        Fullscreen
      </Button>
    {/if}
    <Layout kind="group">
      {#each [['edit', 'Edit'], ['play', 'Preview'], ['compare', 'Compare'], ['wipe', 'Split wipe']] as option (option[0])}
        <Button
          size="sm"
          variant={s.view === option[0] ? 'secondary' : 'ghost'}
          aria-pressed={s.view === option[0]}
          onclick={() => {
            s.view = option[0]!;
          }}
        >
          {option[1]}
        </Button>
      {/each}
    </Layout>
    <Button
      size="sm"
      variant="outline"
      bind:ref={addButton}
      onclick={() => {
        s.page = 'elements';
        s.source = 'draft';
        s.showAllModes = false;
        s.query = '';
        s.selected = '';
      }}
    >
      <Icon name="Plus" />Add element
    </Button>
  </Layout>
</Layout>
{#if comparison && !s.donor}
  <Layout kind="strip">
    <Note>Choose another skin to preview both at the same playhead.</Note><Button
      onclick={() => {
        s.choosingComparison = true;
        s.page = 'library';
      }}
    >
      Choose Skin 2
    </Button>
  </Layout>
{:else}
  <Layout kind={editor ? (properties ? 'editor' : 'editor-wide') : 'stack'}>
    {#if editor}
      <Layout kind="compact">
        <Layout kind="row">
          <Icon name="Layers" /><strong>Layers</strong>
          {#if !stable}
            <Button
              size="sm"
              variant="outline"
              aria-haspopup="dialog"
              disabled={!layer || s.busy}
              onclick={(e) => openActions(layer!.id, e.currentTarget)}
            >
              Actions
            </Button>
          {/if}
        </Layout>
        {#if !stable && s.scene === 'hud'}
          {#each hudGroups as title (title)}
            <Button
              size="auto"
              variant="row"
              aria-label={'Add ' + title}
              disabled={s.busy}
              onclick={() => s.run(() => insertGroup(title))}
            >
              <Icon name="Plus" />{title}
            </Button>
          {/each}
        {/if}
        <Layout kind="scroll">
          {#if stable}
            {#each s.scene === 'song-select' ? [['Song banner', 'songselect-'], ['Mode graphics', 'mode-'], ['Mod buttons', 'selection-mod']] : s.scene === 'results' ? [['Result panels', 'ranking-'], ['Score digits', 'score-']] : [['Health bar', 'scorebar'], ['Score digits', 'score-'], ['Combo digits', 'combo-'], ['Cursor', 'cursor'], ['Hit objects', 'hitcircle'], ['Input overlay', 'inputoverlay']] as [name, query] (name)}
              <Button
                variant="row"
                size="auto"
                onclick={() => {
                  s.source = 'draft';
                  s.query = query!;
                  s.page = 'elements';
                }}
              >
                {name}
              </Button>
            {/each}
          {:else}
            {#each s.stack as item (item.id)}
              <Button
                variant="row"
                size="auto"
                {@attach (node: HTMLElement) => {
                  rows.set(item.id, node);
                  return () => {
                    rows.delete(item.id);
                  };
                }}
                aria-pressed={item.id === layer?.id}
                onclick={() => (s.layerId = item.id)}
                oncontextmenu={(e) => {
                  e.preventDefault();
                  openActions(item.id, e.currentTarget);
                }}
                aria-haspopup="dialog"
                onkeydown={(e) => {
                  if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) {
                    e.preventDefault();
                    openActions(item.id, e.currentTarget);
                  }
                }}
                ondblclick={() => inspectLayer(item.id)}
              >
                <Layout kind="tight">
                  {layerName(item)}{s.locked.has(item.id) ? ' · Locked' : ''}<Note>
                    {item.inherited ? 'Inherited' : item.scope}{item.parentId ? ' · Nested' : ''}
                  </Note>
                </Layout>
              </Button>
            {:else}<Note>
                No custom layers yet. Use Add element to place a supported drawable in this scene.
              </Note>{/each}
          {/if}
        </Layout>
      </Layout>
    {/if}
    <Layout kind="compact">
      <Layout kind="between">
        <Layout kind="row">
          <Icon name="Monitor" /><strong>
            {comparison
              ? s.draft!.name + ' / ' + s.donor!.name
              : songSelect
                ? 'Song select'
                : results
                  ? 'Results'
                  : 'Preview'}
          </strong>
        </Layout>
        <Layout kind="row">
          {#if editor}
            <Select
              compact
              label="Preview zoom"
              options={[
                { label: 'Fit', value: '1' },
                { label: '150%', value: '1.5' },
                { label: '200%', value: '2' },
              ]}
              bind:value={zoom}
            />
          {/if}
          <Note>{busy ? 'Preparing assets…' : s.ratio}</Note>
          {#if editor && !properties}<Button
              size="sm"
              variant="outline"
              onclick={() => (properties = true)}
            >
              <Icon name="PanelRightOpen" />Properties
            </Button>{/if}
        </Layout>
      </Layout>
      {#if comparison}
        <Layout kind="between">
          <Note>Left · Current skin · {s.draft!.name} · osu!{s.draft!.client}</Note><Note>
            Right · Skin 2 · {s.donor!.name} · osu!{s.donor!.client}
          </Note>
        </Layout>
        <Layout kind="row">
          <strong>Hitsounds from</strong>
          {#each [['current', 'Current skin'], ['comparison', 'Skin 2'], ['both', 'Both skins'], ['mute', 'Mute both']] as [source, label] (source)}
            <Button
              size="sm"
              variant={s.links.source === source ? 'default' : 'outline'}
              aria-pressed={s.links.source === source}
              disabled={!donorSkin}
              onclick={() => {
                s.links.windowsOnly = false;
                s.links.listenTo = source!;
              }}
            >
              {label}
            </Button>
          {/each}
        </Layout>
      {/if}
      <Layout kind={s.view === 'compare' ? 'duo' : 'tight'}>
        {#if s.view === 'wipe'}
          <PreviewFrame
            label={previewLabel}
            {ratio}
            bind:canvas
            bind:secondary={other}
            bind:split={s.split}
            grid={s.grid}
            background={art}
            dim={songSelect || results ? undefined : p.dim}
          />
        {:else}
          <PreviewFrame
            label={previewLabel}
            {ratio}
            bind:canvas
            {points}
            zoom={editor ? Number(zoom) : 1}
            select={(id) => {
              s.layerId = id;
              // Scroll only the layer list. On narrow screens it sits below the canvas.
              const row = rows.get(id);
              const list = row?.parentElement;
              if (row && list) {
                const bounds = row.getBoundingClientRect(),
                  viewport = list.getBoundingClientRect();
                if (bounds.top < viewport.top) list.scrollTop += bounds.top - viewport.top;
                else if (bounds.bottom > viewport.bottom)
                  list.scrollTop += bounds.bottom - viewport.bottom;
              }
            }}
            actions={editor && !stable ? openActions : undefined}
            inspect={inspectLayer}
            {move}
            {resize}
            adjust={snap !== 'off' ? adjust : undefined}
            hover={(point) => (song.hover = point)}
            hit={songSelect ? hit : undefined}
            grid={s.grid}
            background={art}
            dim={songSelect || results ? undefined : p.dim}
          />
          {#if s.view === 'compare'}<PreviewFrame
              label="Comparison preview"
              {ratio}
              bind:canvas={other}
              hit={songSelect ? hit : undefined}
              grid={s.grid}
              background={art}
              dim={songSelect || results ? undefined : p.dim}
            />{/if}
        {/if}
      </Layout>

      {#if problem}<Note live>{problem}</Note>{/if}
      {#if songSelect}
        <Layout kind="row">
          <Button
            onclick={() => {
              song.open(performance.now());
              sample('select-expand');
            }}
          >
            Open song
          </Button>
          {#if stable}<Button variant="outline" onclick={() => sample(song.mods())}>Mods</Button>
            <Select
              compact
              label="Preview modifier"
              options={modOptions}
              bind:value={selectedMod}
            />
            <Button variant="outline" onclick={() => sample(song.toggleMod(selectedMod))}>
              Toggle mod
            </Button>
            {#if s.modsOpen}<Button variant="ghost" onclick={() => sample(song.resetMods())}>
                Reset mods
              </Button>{/if}{/if}
          <Button
            variant="ghost"
            onclick={() => {
              song.close();
              updateMenu();
            }}
          >
            Close menu
          </Button>
        </Layout><Note>
          {stable
            ? 'F1 Mods · F2 Random · F3 Options. Click the logo or the selected difficulty to open.'
            : 'Illustrative lazer menu with the skin’s native Song Select layout.'}
          The loading preview returns after 2.5 seconds.
        </Note>
      {:else if results}
        <Layout kind="row">
          <Select
            label="Result grade"
            options={grades}
            bind:value={() => grade, (value) => (s.grade = value as Grade)}
          />
          <Button size="sm" variant="outline" onclick={() => s.changeReplay()}>
            Change map or replay
          </Button>
          {#if !stable}
            <Note>
              {layer?.name === 'ArgonResultsFooter'
                ? 'Lazer positions the footer at the bottom.'
                : 'Illustrative Results preview · One layout for all modes.'}
            </Note>
          {/if}
        </Layout>
      {:else}
        <MediaControl
          label={stamp(p.time) + ' / ' + stamp(p.end)}
          unit="time"
          max={p.end}
          step={1}
          bind:value={() => p.time, (v) => p.seek(Number(v))}
        />
        <Layout kind="between">
          <Layout kind="row">
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label="Previous frame"
              onclick={() => p.step(-1)}
            >
              <Icon name="StepBack" />
            </Button>
            <Button
              size="icon-sm"
              aria-label={p.playing ? 'Pause preview' : 'Play preview'}
              onclick={() => p.toggle()}
            >
              <Icon name={p.playing ? 'Pause' : 'Play'} />
            </Button>
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label="Next frame"
              onclick={() => p.step(1)}
            >
              <Icon name="StepForward" />
            </Button>
            <Select
              compact
              label="Playback speed"
              options={['0.25', '0.5', '0.75', '1', '1.25', '1.5', '2'].map((value) => ({
                value,
                label: value + '×',
              }))}
              bind:value={() => p.rate, (v) => s.setPlaybackRate(v)}
            />
          </Layout>
          <Button size="sm" variant="outline" onclick={() => s.changeReplay()}>
            Change map or replay
          </Button>
        </Layout>
        <Note>
          {p.map?.artist} – {p.map?.title} [{p.map?.version}] · {p.replay?.auto
            ? 'Auto · Illustrative HUD'
            : p.replay?.player}
        </Note>
      {/if}
      <PreviewAudio {s} />
      <SkinControls {s} />
      {#if !editor}
        <Layout kind="between">
          <Layout kind="row">
            <Button size="sm" variant="outline" onclick={() => (s.view = 'edit')}>
              <Icon name="Layers" />Layers
            </Button>
            {#if layer && !stable}<Select
                compact
                label="Active layer"
                options={s.stack.map((l) => ({ value: l.id, label: label(l.name) }))}
                bind:value={() => layer!.id, (id) => (s.layerId = id)}
              />
              <Button
                size="sm"
                variant="ghost"
                onclick={() => {
                  s.view = 'edit';
                  properties = true;
                }}
              >
                Properties · {Math.round(layer.x)}, {Math.round(layer.y)}
              </Button>{/if}
          </Layout>
          <Layout kind="row">
            <Button
              size="sm"
              variant="outline"
              onclick={() => {
                s.source = 'draft';
                s.query = '';
                s.page = 'elements';
              }}
            >
              Current skin assets
            </Button>
            {#if comparison}
              <Button
                size="sm"
                variant="secondary"
                onclick={() => {
                  s.source = 'donor';
                  s.query = '';
                  s.page = 'elements';
                }}
              >
                Comparison assets
              </Button>
              <Button
                size="sm"
                variant="ghost"
                onclick={() => {
                  s.choosingComparison = true;
                  s.page = 'library';
                }}
              >
                Change Skin 2
              </Button>
            {/if}
          </Layout>
        </Layout>
      {/if}
    </Layout>
    {#if editor && properties}
      <Layout kind="compact">
        <Layout kind="between">
          <Layout kind="row"><Icon name="SlidersHorizontal" /><strong>Properties</strong></Layout>
          <Button
            size="sm"
            variant="ghost"
            bind:ref={inspector}
            aria-label="Collapse properties"
            aria-expanded={properties}
            onclick={() => (properties = false)}
          >
            <Icon name="PanelRightClose" />
          </Button>
        </Layout>
        {#if stable}
          <Note>
            Stable fixes most HUD positions, including the health bar. Replace artwork in the
            library or adjust its transparent padding in an image editor.
          </Note>
          {#if s.mode === 3}
            {@const columns = p.map?.cs ?? 4}
            <strong>Mania · {columns}K</strong>
            {#each ['ColumnStart', 'HitPosition'] as key (key)}
              <RangeField
                label={key}
                max={key === 'ColumnStart' ? 640 : 480}
                value={p.skin.legacy?.mania.get(columns)?.has(key.toLowerCase())
                  ? Number(p.skin.legacy.mania.get(columns)?.get(key.toLowerCase()))
                  : null}
                change={(v) => mania(key, v)}
              />
            {/each}{/if}
          <Button variant="outline" onclick={() => (s.page = 'ini')}>Edit skin.ini</Button>
        {:else if layer}
          {@const key = layerKey(layer, s.mode, s.draft!)}
          {@const starred = s.favorites.some((f) => f.asset === key && matches(f, s.draft!))}
          <Layout kind="between">
            <strong>{label(layer.name)}</strong>
            {#if s.scene === 'hud'}<Button
                variant={starred ? 'secondary' : 'ghost'}
                size="icon-sm"
                aria-label={starred ? 'Unfavorite HUD layer' : 'Favorite HUD layer'}
                aria-pressed={starred}
                onclick={() => s.star(s.draft!, key)}
              >
                <Icon name="Star" />
              </Button>{/if}
          </Layout><Note>
            {layer.image || layer.scope} · {layer.inherited ? 'Inherited' : 'Custom layout'}
          </Note>
          {#if layer.name === 'PlayerInfo' || layer.name === 'PlayerTeamFlag'}
            <Note>Team flags appear in lazer when available. Studio has no team artwork.</Note>
          {/if}
          {#if protectedSelection}
            <Note>Unlock the marked layer in Layers to edit properties.</Note>
          {:else}
            {#if layer.movable}
              <Select
                label="Anchor"
                options={opts(anchors)}
                bind:value={() => layer!.anchor, (v) => s.update({ anchor: v })}
              />
              <Select
                label="Origin"
                options={opts(anchors)}
                bind:value={() => layer!.origin, (v) => s.update({ origin: v })}
              />
              <Checkbox
                label="Lock native anchor"
                bind:checked={() => layer!.fixed, (value) => s.update({ fixed: value })}
              />
              <Layout kind="small-grid">
                {#each ['x', 'y'] as axis (axis)}
                  <RangeField
                    label={axis.toUpperCase()}
                    min={-8192}
                    max={8192}
                    value={axis === 'x' ? layer.x : layer.y}
                    change={(v) => v !== null && s.update({ [axis]: v })}
                  />
                {/each}
                {#if layer.resizableWidth}<RangeField
                    label="Width"
                    max={8192}
                    value={layer.width ?? null}
                    change={(v) => v !== null && s.update({ width: v })}
                  />{/if}
                {#if layer.resizableHeight}<RangeField
                    label="Height"
                    max={8192}
                    value={layer.height ?? null}
                    change={(v) => v !== null && s.update({ height: v })}
                  />{/if}
                <RangeField
                  label="Scale"
                  min={0.01}
                  max={20}
                  value={layer.scale}
                  change={(v) => v !== null && s.update({ scale: v })}
                />
                <RangeField
                  label="Rotation"
                  min={-360}
                  max={360}
                  value={layer.rotation}
                  change={(v) => v !== null && s.update({ rotation: v })}
                />
              </Layout>
            {/if}
            {#if layer.canEditColor}<MediaControl
                label="Color"
                bind:value={() => layer!.color, (v) => s.update({ color: String(v) })}
              />{/if}
            {#if layer.canEditOpacity}<MediaControl
                label="Opacity"
                min={0.01}
                bind:value={() => layer!.opacity, (v) => s.update({ opacity: Number(v) })}
              />{/if}
            {#if layer.name === 'TextElement'}<Field
                label="Text"
                bind:value={() => layer!.text, (v) => s.update({ text: v })}
              />{/if}
            {#if layer.name === 'BeatmapAttributeText'}
              <Select
                label="Beatmap attribute"
                options={attributeLabels.map((label, i) => ({ label, value: String(i) }))}
                bind:value={
                  () => String(layer!.attribute ?? 4), (v) => s.update({ attribute: Number(v) })
                }
              />
              <Field
                label="Text template"
                bind:value={() => layer!.template ?? '', (v) => s.update({ template: v })}
              />
              <Note>{'Use {Label} and {Value}, or a field such as {BPM} or {StarRating}.'}</Note>
            {/if}
            {#if layer.typography}
              <Select
                label="Font"
                options={nativeTypefaces.map((label, index) => ({ label, value: String(index) }))}
                bind:value={
                  () => String(layer!.font),
                  (value) => s.update({ font: +value, textWeight: value === '0' ? 700 : 400 })
                }
              />
              <Select
                label="Font weight"
                options={Object.entries(nativeWeights)
                  .filter(([weight]) =>
                    (layer!.font === 0
                      ? ['300', '700', '900']
                      : ['300', '400', '600', '700']
                    ).includes(weight),
                  )
                  .map(([value, label]) => ({ label, value }))}
                bind:value={
                  () => String(layer!.textWeight), (value) => s.update({ textWeight: +value })
                }
              />
              <Note>
                Exports the native osu!lazer typeface. The preview uses a local fallback if needed.
              </Note>
            {/if}
          {/if}
          <Layout kind="row">
            {#each [['up', 'ArrowUp'], ['down', 'ArrowDown'], ['duplicate', 'Copy'], ['delete', 'Trash2']] as const as action (action[0])}
              <Button
                size="icon-sm"
                variant="outline"
                aria-label={action[0] + ' layer'}
                disabled={!s.canChange(layer.id, action[0])}
                onclick={() => s.update(action[0])}
              >
                <Icon name={action[1]} />
              </Button>
            {/each}
          </Layout>
          <Note>
            {layer.parentId ? 'Position is relative to the parent layer. ' : ''}
            Drag a layer to move it, or use arrow keys. Double-click for properties. Hold Shift for larger
            keyboard steps.
          </Note>
        {/if}
      </Layout>
    {/if}
  </Layout>
{/if}
{#if !songSelect}
  <Layout kind="strip">
    <Button
      variant="outline"
      size="sm"
      disabled={!p.map || s.busy}
      onclick={() => s.run(() => s.bookmark())}
    >
      Save checkpoint
    </Button>
    {#if modeMark}<Button
        variant="ghost"
        size="sm"
        disabled={s.busy}
        onclick={() => s.run(() => s.preview(modeMark!))}
      >
        Restore {modeMark.title} · {stamp(modeMark.time, false)}
      </Button>{/if}
    <Button
      variant="ghost"
      size="sm"
      disabled={!p.map || s.busy}
      onclick={() => s.run(() => s.bookmark(true))}
    >
      Set as default map
    </Button>
    {#if s.home}<Note>{modes[s.mode]} default · {s.home.title}</Note>
      <Button
        size="sm"
        variant="ghost"
        disabled={s.busy}
        onclick={() => s.run(() => s.switchMode(s.mode))}
      >
        Load default
      </Button>
    {/if}
    {#if s.bridge}<Button variant="ghost" size="sm" onclick={() => p.load(() => s.viewer.open())}>
        Open .osr
      </Button>{/if}
    {#if !p.map && p.replay}<Button onclick={() => p.locate()}>Locate beatmap</Button>{/if}
  </Layout>
{/if}
{#each p.skin.warnings ?? [] as warning (warning)}<Note>{warning}</Note>{/each}
