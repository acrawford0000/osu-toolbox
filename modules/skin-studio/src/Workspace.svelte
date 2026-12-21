<script lang="ts">
  import { untrack } from 'svelte';
  import {
    PreviewFrame,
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
  import {
    paint,
    stamp,
    modes,
    type Skin,
    parseSkin,
    message,
  } from '@osu-toolbox/module-replay-viewer/studio';
  import { anchors, anchorPoint, previewLayout, type LayoutScene } from './layout';
  import { readText, setText, patchIni, layerKey, matches } from './draft';

  import type { Studio } from './studio.svelte';
  import { defaultMark } from './preview';
  import { SongScene } from './song';
  let { s }: { s: Studio } = $props();
  const p = untrack(() => s.p);
  const song = new SongScene();
  let canvas = $state<HTMLCanvasElement>();
  let other = $state<HTMLCanvasElement>();
  let donorSkin = $state.raw<Skin>();

  let problem = $state('');
  let ratio = $derived(Number(s.ratio.split(':')[0]) / Number(s.ratio.split(':')[1]));
  let songSelect = $derived(s.scene === 'song-select');
  let editor = $derived(s.view === 'edit' && !songSelect);
  let comparison = $derived(s.view === 'compare' || s.view === 'wipe');
  let stable = $derived(s.draft!.client === 'stable');
  let modeMark = $derived(s.bookmarks[s.mode]);
  let size = $state(0);
  let busy = $state(false);
  let layer = $derived(s.layer);
  const opts = (values: string[]) => values.map((value) => ({ label: value, value }));
  function label(name: string) {
    return name.replace(/^(Default|Legacy|Argon)/, '').replace(/([a-z])([A-Z])/g, '$1 $2');
  }
  let points = $derived(
    editor && s.scene === 'hud'
      ? s.stack
          .filter((l) => !l.parentId)
          .map((l) => {
            const [ax, ay] = anchorPoint(l.anchor);
            return {
              id: l.id,
              name: label(l.name),
              selected: l.id === layer?.id,
              movable: l.movable,
              x: ax + l.x / (ratio * 768),
              y: ay + l.y / 768,
            };
          })
      : [],
  );
  function move(id: string, x: number, y: number) {
    const target = s.stack.find((l) => l.id === id);
    if (!target?.movable) return;
    s.update({ x: Math.round(target.x + x * 768), y: Math.round(target.y + y * 768) }, id);
  }
  $effect(() => {
    const files = s.draft!.files,
      mode = s.mode,
      lazer = !stable;
    let active = true;
    const timer = setTimeout(() => {
      busy = true;
      void (async () => {
        try {
          const projected = lazer ? previewLayout(files, mode) : files;
          const skin = await parseSkin(projected, p.audio.audio, s.previewCache);
          if (active) {
            p.skins = [skin];
            s.previewCache = { skin, files: projected };
            problem = '';
          }
        } catch (e) {
          if (active) problem = message(e);
        } finally {
          if (active) busy = false;
        }
      })();
    }, 65);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  });
  $effect(() => {
    const donor = s.donor;
    if (!donor || !comparison) return;
    let active = true;
    const files = donor.client === 'lazer' ? previewLayout(donor.files, s.mode) : donor.files;
    void parseSkin(files, p.audio.audio)
      .then((value) => {
        if (active) donorSkin = value;
      })
      .catch((e) => {
        if (active) s.problem = message(e);
      });
    return () => {
      active = false;
      donorSkin = undefined;
    };
  });
  $effect(() => {
    const elements = [canvas, other].filter((el): el is HTMLCanvasElement => !!el);
    const observer = new ResizeObserver(() => {
      for (const el of elements) {
        const scale = Math.min(2, devicePixelRatio);
        el.width = Math.max(1, Math.round(el.clientWidth * scale));
        el.height = Math.max(1, Math.round(el.clientHeight * scale));
      }
      size++;
    });
    for (const el of elements) observer.observe(el);
    return () => observer.disconnect();
  });
  function draw(el: HTMLCanvasElement, skin: Skin) {
    const ctx = el.getContext('2d');
    if (!ctx) return;
    if (songSelect) {
      song.draw(ctx, skin, s.mode, performance.now());
      return;
    }
    if (!p.map || !p.replay) return;
    paint(ctx, {
      previewHud: true,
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
  }
  $effect(() => {
    if (!canvas || !size) return;
    if (songSelect) {
      p.pause();
      let request = 0;
      function sync() {
        if (canvas) draw(canvas, p.skin);
        if (other && donorSkin) draw(other, donorSkin);
        request = requestAnimationFrame(sync);
      }
      request = requestAnimationFrame(sync);
      return () => cancelAnimationFrame(request);
    }
    draw(canvas, p.skin);
    if (other && donorSkin) draw(other, donorSkin);
  });
  function sample(key?: string) {
    const buffer = key ? p.skin.sounds[key] : undefined;
    if (!buffer) return;
    const ctx = p.audio.audio;
    void ctx.resume();
    const node = ctx.createBufferSource();
    node.buffer = buffer;
    node.connect(ctx.destination);
    node.start();
  }
  function hit(x: number, y: number) {
    sample(song.click(x, y, performance.now()));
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
      return song.availableMods().map((item) => ({ value: item.key, label: item.title }));
    return [];
  });
</script>

<Layout kind="strip">
  <Select
    compact
    label="Scene"
    options={[
      { label: 'Gameplay HUD', value: 'hud' },
      ...(stable
        ? [{ label: 'Song select', value: 'song-select' }]
        : [{ label: 'Playfield', value: 'playfield' }]),
    ]}
    bind:value={
      () => s.scene,
      (v) => {
        s.scene = v as LayoutScene;
        s.layerId = '';
      }
    }
  />
  <Select
    compact
    label="Preview mode"
    bind:value={
      () => String(s.mode),
      (v) => s.run(() => s.preview(s.bookmarks[+v] ?? { ...defaultMark(+v), ratio: s.ratio }))
    }
    options={modes.map((label, i) => ({ label, value: String(i) }))}
  />
  <Select
    compact
    label="Aspect ratio"
    options={opts(['16:9', '16:10', '4:3', '21:9', '5:4'])}
    bind:value={s.ratio}
  />
  <Checkbox label="Grid" bind:checked={s.grid} />
  <Layout kind="actions">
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
      Choose donor
    </Button>
  </Layout>
{:else}
  <Layout kind={editor ? 'editor' : 'stack'}>
    {#if editor}
      <Layout kind="compact">
        <Layout kind="row"><Icon name="Layers" /><strong>Layers</strong></Layout>
        <Layout kind="scroll">
          {#if stable}
            {#each ['Health bar', 'Score digits', 'Combo digits', 'Cursor', 'Hit objects', 'Input overlay'] as name, i (name)}
              <Button
                variant="row"
                size="auto"
                onclick={() => {
                  s.source = 'draft';
                  s.query = ['scorebar', 'score-', 'combo-', 'cursor', 'hitcircle', 'inputoverlay'][
                    i
                  ]!;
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
                aria-pressed={item.id === layer?.id}
                onclick={() => (s.layerId = item.id)}
              >
                <Layout kind="tight">
                  {label(item.name)}<Note>
                    {item.inherited ? 'Inherited' : item.scope}{item.parentId ? ' · Nested' : ''}
                  </Note>
                </Layout>
              </Button>
            {:else}<Note>
                No editable layers for this scene. Choose Gameplay HUD to add components.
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
                : 'Preview'}
          </strong>
        </Layout><Note>{busy ? 'Preparing assets…' : s.ratio + ' · Fit'}</Note>
      </Layout>
      {#if comparison}
        <Layout kind="between">
          <Note>Left · Draft · {s.draft!.name} · osu!{s.draft!.client}</Note><Note>
            Right · Donor · {s.donor!.name} · osu!{s.donor!.client}
          </Note>
        </Layout>{/if}
      <Layout kind={s.view === 'compare' ? 'duo' : 'tight'}>
        {#if s.view === 'wipe'}
          <PreviewFrame
            label="Gameplay preview"
            {ratio}
            bind:canvas
            bind:secondary={other}
            bind:split={s.split}
            grid={s.grid}
            background={art}
          />
        {:else}
          <PreviewFrame
            label="Gameplay preview"
            {ratio}
            bind:canvas
            {points}
            select={(id) => (s.layerId = id)}
            {move}
            hit={songSelect ? hit : undefined}
            grid={s.grid}
            background={art}
          />
          {#if s.view === 'compare'}<PreviewFrame
              label="Reference preview"
              {ratio}
              bind:canvas={other}
              hit={songSelect ? hit : undefined}
              grid={s.grid}
              background={art}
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
          <Button variant="outline" onclick={() => song.mods()}>Mods</Button>
          <Select compact label="Preview modifier" options={modOptions} bind:value={selectedMod} />
          <Button variant="outline" onclick={() => sample(song.toggleMod(selectedMod))}>
            Toggle mod
          </Button>
          <Button variant="ghost" onclick={() => song.close()}>Close menu</Button>
        </Layout><Note>
          Illustrative stable menu. Select a song to preview visual settings for 2.5 seconds.
        </Note>
      {:else}
        <MediaControl
          label={stamp(p.time) + ' / ' + stamp(p.end)}
          step={0.0001}
          bind:value={() => p.time / p.end, (v) => p.seek(Number(v) * p.end)}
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
              bind:value={p.rate}
            />
          </Layout>
          <Button
            size="sm"
            variant="outline"
            onclick={() => {
              p.pause();
              p.page = 'recent';
            }}
          >
            Change map or replay
          </Button>
        </Layout>
        <Note>
          {p.map?.artist} – {p.map?.title} [{p.map?.version}] · {p.replay?.auto
            ? 'Auto · Illustrative HUD'
            : p.replay?.player}
        </Note>
      {/if}
      {#if !editor && !songSelect}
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
              <Button size="sm" variant="ghost" onclick={() => (s.view = 'edit')}>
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
              Draft assets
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
                Donor assets
              </Button>
              <Button
                size="sm"
                variant="ghost"
                onclick={() => {
                  s.choosingComparison = true;
                  s.page = 'library';
                }}
              >
                Change donor
              </Button>
            {/if}
          </Layout>
        </Layout>
      {/if}
    </Layout>
    {#if editor}
      <Layout kind="compact">
        <Layout kind="row"><Icon name="SlidersHorizontal" /><strong>Properties</strong></Layout>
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
          {#if layer.movable}
            {#if !layer.fixed}<Select
                label="Anchor"
                options={opts(anchors)}
                bind:value={() => layer!.anchor, (v) => s.update({ anchor: v })}
              />{/if}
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
          <Layout kind="row">
            {#each [['up', 'ArrowUp'], ['down', 'ArrowDown'], ['duplicate', 'Copy'], ['delete', 'Trash2']] as const as action (action[0])}
              <Button
                size="icon-sm"
                variant="outline"
                aria-label={action[0] + ' layer'}
                onclick={() => s.update(action[0])}
              >
                <Icon name={action[1]} />
              </Button>
            {/each}
          </Layout>
          <Note>
            {layer.parentId
              ? 'Relative to the parent layer.'
              : s.scene === 'hud'
                ? 'Drag an anchor or use arrow keys. Hold Shift for larger steps.'
                : 'Edit this playfield layer using its local coordinates.'}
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
    {#if s.home}<Note>Default · {s.home.title}</Note>{/if}
    {#if s.bridge}<Button variant="ghost" size="sm" onclick={() => p.load(() => s.viewer.open())}>
        Open .osr
      </Button>{/if}
    {#if !p.map && p.replay}<Button onclick={() => p.locate()}>Locate beatmap</Button>{/if}
  </Layout>
{/if}
{#each p.skin.warnings ?? [] as warning (warning)}<Note>{warning}</Note>{/each}
