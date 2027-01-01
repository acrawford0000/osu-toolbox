<script lang="ts">
  import SkinPicker from './SkinPicker.svelte';
  import {
    PreviewGrid,
    Modal,
    Layout,
    Button,
    Icon,
    Checkbox,
    Select,
    ReplayTransport,
    InputTimeline,
    InputLights,
    LabelValue,
    Note,
    startDraw,
    finishDraw,
  } from '@osu-toolbox/ui';
  import { onMount, untrack } from 'svelte';
  import type { PaintView } from './model';
  import { Unlimited, type Field } from './unlimited';
  import { displayPacer } from './window-pacing';
  import { TileRenderer } from './tile-renderer';
  import { paint } from './paint';
  import { observeSurface } from './render-size';
  import { lanes, lights } from './input-display';
  import { modes, stamp } from './review';
  import type { GridReceiver } from './grid-receiver.svelte';
  import { gridInputs, gridInputWriter } from './grid-inputs';
  import { layoutOptions } from './grid.svelte';
  import { replayAcceleration, setReplayAcceleration } from './gpu';
  import DisplayOptions from './DisplayOptions.svelte';
  import TaikoInputs from './TaikoInputs.svelte';
  import ManiaSpeed, { maniaShortcut } from './ManiaSpeed.svelte';
  import { recordedScroll, defaultManiaSpeed } from './mania-layout';

  let {
    grid,
    choices,
    skinSearch,
    send,
  }: {
    grid: GridReceiver;
    choices: import('./linked.svelte').SkinChoice[];
    skinSearch: { query: string; source: string };
    send: (type: string, value?: number, text?: string) => void;
  } = $props();
  const setup = $derived(grid.setup!);
  let viewerOptions = $state(false);
  // Overrides belong to physical tiles, including hidden tiles in a two-game layout.
  let speeds = $state<(number | undefined)[]>([]);
  const order = $derived(grid.overrides.order ?? setup.inputs.order);
  const layout = $derived(grid.overrides.layout ?? setup.inputs.layout);
  const mania = $derived(grid.tiles.some((t) => t?.replay.mode === 3));
  const taiko = $derived(grid.tiles.some((t) => t?.replay.mode === 1));
  let options = $state(false);
  const renderers = new Map<HTMLCanvasElement, TileRenderer>();
  function accelerationStatus() {
    const states = Array.from(renderers.values(), (r) => r.stats?.shared ?? r.stats?.status);
    const active = new Set(states.filter((s) => s && s !== 'idle'));
    return unlimited.status() || [...active].join(' + ') || replayAcceleration().status;
  }
  let graphics = $state<string>(replayAcceleration().status);
  $effect(() => {
    if (!options) return;
    graphics = accelerationStatus();
    const id = setInterval(() => (graphics = accelerationStatus()), 1000);
    return () => clearInterval(id);
  });
  const saved = gridInputs();
  const persist = gridInputWriter();
  let dock = $state(saved.dock);
  let positions = $state(saved.positions);
  const side = $derived(dock ?? (setup.compare ? 'edges' : 'bottom'));

  const comparison = $derived.by(() => {
    const [a, b] = grid.tiles;
    if (!setup.compare || !a || !b) return;
    if (a.replay.mode === 1 && b.replay.mode === 1) return 'split';
    if (
      a.replay.mode === 0 &&
      b.replay.mode === 0 &&
      a.replay.hash &&
      a.replay.hash.toLowerCase() === b.replay.hash.toLowerCase()
    )
      return 'overlay';
  });
  let byPlayer = $state(saved.byPlayer);
  let keys = $state(saved.keys);
  let timeline = $state(saved.timeline);
  let color = $state(saved.color);
  let hidden = $state(saved.hidden);
  onMount(() => {
    Object.assign(grid.overrides, saved.defaults);
  });
  $effect(() => {
    const { order, layout } = grid.overrides;
    persist({
      dock,
      positions,
      byPlayer,
      keys,
      timeline,
      color,
      hidden,
      defaults: { order, layout },
    });
  });
  const clock = $derived(grid.clock!);
  const quality = $derived(grid.quality);
  const selections = $derived([{ value: '', label: 'Empty tile' }, ...setup.options]);
  let inactive = $state(false);
  let position = $state(0);
  let surfaces = $state.raw<(HTMLCanvasElement | undefined)[]>([]);
  let resize = $state(0);
  const tiles = $derived(
    grid.tiles.map((t, i) =>
      t
        ? {
            label: t.id + ' · ' + modes[t.replay.mode] + ' · ' + t.replay.player,
            background: t.background,
            speed:
              t.replay.mode === 3
                ? (speeds[i] ??
                  recordedScroll(t.replay, t.map, position + t.shift) ??
                  defaultManiaSpeed)
                : undefined,
          }
        : null,
    ),
  );
  function speedKey(i: number, e: KeyboardEvent) {
    const speed = tiles[i]?.speed;
    if (speed === undefined) return;
    const next = maniaShortcut(e, speed);
    if (next !== undefined) speeds[i] = next;
    else keydown(e, true);
  }
  function attach(i: number, node: HTMLCanvasElement) {
    untrack(() => {
      const next = [...surfaces];
      next[i] = node;
      surfaces = next;
    });
    const off = observeSurface([node], quality, () => resize++);
    return () => {
      off();
      renderers.get(node)?.stop();
      renderers.delete(node);
      if (surfaces[i] === node) {
        const next = [...surfaces];
        next[i] = undefined;
        surfaces = next;
      }
    };
  }
  // A host clock correction can arrive while a frame is already queued.
  // Keep that callback and let it consume the most recent view and clock.
  let retry = $state(0);
  const unlimited = new Unlimited(() => retry++);
  const due = displayPacer();
  let queued: number | undefined;
  let nextFrame: ((at: number) => void) | undefined;
  function schedule(draw: (at: number) => void) {
    nextFrame = draw;
    queued ??= requestAnimationFrame((at) => {
      queued = undefined;
      const next = nextFrame;
      nextFrame = undefined;
      next?.(at);
    });
  }
  function cancelFrame() {
    if (queued !== undefined) cancelAnimationFrame(queued);
    queued = nextFrame = undefined;
  }
  onMount(() => {
    const onVisibility = () => {
      inactive = document.hidden;
    };
    onVisibility();
    document.addEventListener('visibilitychange', onVisibility);
    return () => {
      unlimited.stop();
      cancelFrame();
      document.removeEventListener('visibilitychange', onVisibility);
    };
  });
  // One interpolation sample per frame across all four canvases, including
  // after seeks. Do not ask each WebView for new replay data every frame.
  $effect(() => {
    const c = clock,
      cells = grid.tiles,
      nodes = surfaces;
    void retry;
    if (inactive || !resize) {
      unlimited.stop();
      return cancelFrame();
    }
    const uncapped = grid.unlimited;
    const acceleration = grid.acceleration;
    if (!c.rate) unlimited.stop();
    setReplayAcceleration(acceleration);
    const combined = comparison;
    const analysisPlayers = combined === 'overlay' ? grid.cursors : undefined;
    const overrides = [...speeds];
    const cursorSize = grid.cursorSize,
      flyingNotes = grid.flyingNotes,
      trails = grid.trails;
    const contexts = nodes.map((node) => node?.getContext('2d'));
    for (const [i, ctx] of contexts.entries()) {
      if (!ctx) continue;
      const canvas = ctx.canvas;
      if (combined || !cells[i]?.skin) {
        renderers.get(canvas)?.stop();
        renderers.delete(canvas);
        if (!cells[i]?.skin) ctx.clearRect(0, 0, canvas.width, canvas.height);
      }
    }
    let previous = -1;
    function render(at = performance.now()) {
      if (!due(at, !!c.rate && !uncapped, c.frameEpoch)) return schedule(render);
      const now = performance.timeOrigin + performance.now();
      const time = Math.min(c.end, c.time + (c.rate ? Math.max(0, now - c.at) * c.rate : 0));
      // Readouts and key lights share the same time, with less DOM churn.
      if (!c.rate || previous < 0 || now - previous >= 16 || time === c.end) {
        position = time;
        previous = now;
      }
      const fields: Field[] = [];
      for (const [i, t] of cells.entries()) {
        if (combined && i > 0) break;
        const other = combined ? cells[1] : null;
        const ctx = contexts[i];
        if (!ctx || !t) continue;
        if (!t.skin || (other && !other.skin)) {
          ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);
          continue;
        }

        const view: PaintView = {
          replay: t.replay,
          map: t.map,
          skin: t.skin,
          second: other?.replay ?? null,
          secondMap: combined === 'overlay' ? null : other?.map,
          secondSkin: other?.skin,
          secondOffset: other ? other.shift - t.shift : 0,
          comparisonView: combined,
          analysisPlayers,
          labels: other ? [t.id, other.id] : undefined,
          colors: [t.color, other?.color ?? t.color],
          time: time + t.shift,
          trails,
          flyingNotes,
          maniaSpeed: overrides[i],
          showFlashlight: c.showFlashlight,
          showHidden: c.showHidden,
          cursorSize,
        };
        fields.push({ ctx, view });
      }
      const independent =
        !combined && time < c.end && fields.length === cells.filter(Boolean).length;
      const active = unlimited.update(
        uncapped,
        !independent
          ? []
          : fields.map(({ ctx, view }) => ({
              ctx,
              view: { ...view, time: view.time - time + c.time },
            })),
        c,
        acceleration,
      );
      if (active) {
        for (const renderer of renderers.values()) renderer.stop();
        renderers.clear();
      } else
        for (const { ctx, view } of fields) {
          const start = startDraw(ctx.canvas, view.skin);
          if (!combined && !renderers.has(ctx.canvas))
            renderers.set(ctx.canvas, new TileRenderer(ctx));
          const renderer = renderers.get(ctx.canvas);
          if (renderer)
            renderer.draw(
              view,
              acceleration,
              () => finishDraw(start),
              !c.rate || time === c.end,
              c,
            );
          else {
            paint(ctx, view);
            finishDraw(start);
          }
        }
      if (c.rate && time < c.end) schedule(render);
    }
    if (c.rate && !uncapped) schedule(render);
    else {
      cancelFrame();
      untrack(render);
    }
  });
  const readouts = $derived.by(() => {
    if ((!keys && !timeline) || inactive) return [];
    return grid.tiles.flatMap((t, index) => {
      if (!t || !t.skin || hidden.includes(t.id)) return [];
      const time = position + t.shift;
      const custom = byPlayer[t.id];
      const opts = {
        order: custom?.order ?? order,
        layout: custom?.layout ?? layout,
        taiko: color === 'mode',
        mania: color === 'mode',
      };
      const items = lights(t.replay, t.map, time, t.skin, opts).map((x) => ({
        ...x,
        color: color === 'player' ? t.color : x.color,
      }));
      const bars = timeline
        ? lanes(t.replay, t.map, time, opts.order, t.id, t.color, false).map((l) => ({
            ...l,
            color:
              color === 'theme'
                ? 'var(--primary)'
                : (items.find((k) => k.label === l.label)?.color ?? t.color),
          }))
        : [];
      return [
        {
          index,
          id: t.id,
          name: t.replay.player,
          mode: modes[t.replay.mode],
          time,
          items,
          bars,
          paired: t.replay.mode === 1 && opts.layout === 'drums',
        },
      ];
    });
  });
  const floating = $derived(
    side === 'float'
      ? readouts.map(({ index, id }) => ({
          index,
          label: id + ' inputs',
          ...positions[index]!,
          move: (x: number, y: number) => {
            positions[index] = { x, y };
          },
        }))
      : undefined,
  );
  function keydown(e: KeyboardEvent, tile = false) {
    if (
      e.defaultPrevented ||
      e.altKey ||
      e.ctrlKey ||
      e.metaKey ||
      document.querySelector('[role="dialog"]') ||
      (!tile &&
        (e.target as HTMLElement)?.closest?.(
          'input,textarea,select,button:not([data-grid-move]),[contenteditable]',
        ))
    )
      return;
    if (e.code === 'Space' && !e.repeat) send('toggle');
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowRight')
      send(
        'seek',
        Math.max(
          0,
          Math.min(
            clock.end,
            position + (e.key === 'ArrowLeft' ? -1 : 1) * (e.shiftKey ? 5000 : 1000),
          ),
        ),
      );
    else if (e.key === 'Escape' && options) options = false;
    else return;
    e.preventDefault();
  }
</script>

<svelte:window onkeydown={keydown} />
{#snippet inputs(index?: number)}
  {#each readouts as row (row.id)}
    {#if index === undefined || row.index === index}
      <Layout kind="tight">
        <Layout kind="between">
          <LabelValue size="small" truncate>
            <strong>{row.id} · {row.name}</strong> · {row.mode}
          </LabelValue>
          <LabelValue size="tiny" tone="muted">{stamp(Math.max(0, row.time))}</LabelValue>
        </Layout>
        {#if keys}<InputLights compact items={row.items} paired={row.paired} />{/if}
        {#if timeline && row.bars.length}
          <InputTimeline dense lanes={row.bars} position={row.time} format={stamp} />
        {/if}
      </Layout>
    {/if}
  {/each}
{/snippet}

<PreviewGrid
  tiles={comparison ? tiles.slice(0, 1) : tiles}
  surface={attach}
  {speedKey}
  dim={grid.dim}
  {side}
  rows={tiles.length === 4 ? 2 : 1}
  {floating}
  adjacent={(side === 'edges' || floating) && readouts.length ? inputs : undefined}
  readout={!floating && side !== 'edges' && readouts.length ? inputs : undefined}
>
  {#snippet toolbar()}
    <Layout kind="between">
      <Layout kind="line">
        <Icon name="Monitor" /><strong>Replay grid</strong><Note>
          {comparison === 'overlay'
            ? grid.cursors
              ? 'Analysis · ' + grid.cursors.map((t) => t.id).join(' + ')
              : 'Two cursors'
            : comparison === 'split'
              ? 'Stacked lanes'
              : setup.compare
                ? 'Separate playfields'
                : 'Synced to main'}
        </Note>
      </Layout>
      <Layout kind="row">
        <Select
          compact
          label="Grid layout"
          options={layoutOptions}
          bind:value={
            () => (setup.compare ? 'compare' : String(tiles.length)),
            (v) => send('gridSize', undefined, v)
          }
        />
        <Button size="sm" variant="outline" onclick={() => (viewerOptions = true)}>
          <Icon name="Eye" />Viewer options
        </Button>
        <Button
          variant="outline"
          size="sm"
          aria-expanded={options}
          onclick={() => (options = !options)}
        >
          <Icon name="SlidersHorizontal" />Grid options
        </Button>
      </Layout>
    </Layout>
    {#if options}
      <Layout kind="tight">
        <Layout kind="row">
          <Checkbox label="Show inputs" bind:checked={keys} />
          <Checkbox label="Input timeline" bind:checked={timeline} />
          <Select
            compact
            label="Input position"
            options={[
              { label: 'Below', value: 'bottom' },
              { label: 'Beside each game', value: 'edges' },
              { label: 'Left', value: 'left' },
              { label: 'Right', value: 'right' },
              { label: 'Float', value: 'float' },
            ]}
            bind:value={() => side, (v) => (dock = v)}
          />
          <Select
            compact
            label="Input colors"
            options={[
              { label: 'Player colors', value: 'player' },
              { label: 'Theme', value: 'theme' },
              { label: 'Taiko and mania skin', value: 'mode' },
            ]}
            bind:value={color}
          />
        </Layout>
        {#each grid.tiles as t, i (i)}
          <Layout kind="duo">
            <Select
              compact
              label={'Tile ' + (i + 1)}
              options={selections}
              bind:value={() => t?.id ?? '', (v) => send('gridTile', i, v)}
            />
            {#if t}
              <Layout kind="line">
                <Checkbox
                  label={t.id + ' inputs'}
                  bind:checked={
                    () => !hidden.includes(t.id),
                    (v) => (hidden = v ? hidden.filter((id) => id !== t.id) : [...hidden, t.id])
                  }
                />
                <SkinPicker
                  search={skinSearch}
                  compact
                  label={'Skin for ' + t.id}
                  searchLabel={'Search skins for ' + t.id}
                  options={t.id === 'A' ? choices.filter((c) => c.value !== 'main') : choices}
                  bind:value={() => t.source, (v) => send('gridSkin', i, v)}
                />
              </Layout>
            {:else}<Button size="sm" variant="ghost" onclick={() => send('gridSearch', i)}>
                Search in main window
              </Button>{/if}
          </Layout>
          {#if t?.replay.mode === 3}
            <ManiaSpeed
              grid
              label={t.id + ' · Mania scroll speed'}
              replay={t.replay}
              map={t.map}
              time={position + t.shift}
              bind:value={speeds[i]}
            />
          {/if}
        {/each}
        {#if mania}<Note>
            Click a mania tile, then use F3 / F4 or Ctrl − / + to adjust its speed.
          </Note>{/if}
        <Note>
          F11 or Alt+Enter for fullscreen · Space to play or pause · Graphics {graphics}
        </Note>
      </Layout>
    {/if}
  {/snippet}
  {#snippet empty(i)}
    <Button
      variant="secondary"
      size="sm"
      title="Choose a replay or Auto in the main window"
      onclick={() => send('gridSearch', i)}
    >
      <Icon name="Plus" />Tile {i + 1}
    </Button>
  {/snippet}
  {#snippet controls()}
    <ReplayTransport
      playing={!!clock.rate}
      {position}
      duration={clock.end}
      format={stamp}
      markers={[]}
      seekBar
      seek={(n) => send('seek', n)}
      toggle={() => send('toggle')}
      step={(n) => send('step', n)}
      move={(n) => send('event', n)}
    />
  {/snippet}
</PreviewGrid>

<Modal
  bind:open={viewerOptions}
  title="Viewer options"
  description="Display and input preferences for this grid window."
>
  <Layout kind="inset">
    <DisplayOptions p={grid} workerStatus={() => unlimited.status()}>
      {#if comparison === 'overlay' && setup.analysisChoices}
        <Checkbox
          label="Analysis cursor"
          description={'Show paths, frame dots and clicks for all recordings on this difficulty (' +
            setup.analysisChoices.join(', ') +
            '). A cross marks the left action and a plus marks the right.'}
          bind:checked={() => !!grid.cursors, (active) => send('gridAnalysis', active ? 1 : 0)}
        />
      {/if}
    </DisplayOptions>
    {#if taiko}
      <Layout kind="compact">
        <TaikoInputs
          bind:order={() => order, (v) => (grid.overrides.order = v)}
          bind:layout={() => layout, (v) => (grid.overrides.layout = v)}
        />
        {#each grid.tiles.filter((t) => t?.replay.mode === 1) as t (t!.id)}
          {#if t?.replay.mode === 1}
            <Layout kind="item">
              <TaikoInputs
                player={t.id + ' · ' + t.replay.player}
                bind:order={
                  () => byPlayer[t.id]?.order ?? order,
                  (v) => (byPlayer[t.id] = { ...byPlayer[t.id], order: v })
                }
                bind:layout={
                  () => byPlayer[t.id]?.layout ?? layout,
                  (v) => (byPlayer[t.id] = { ...byPlayer[t.id], layout: v })
                }
              />
              {#if byPlayer[t.id]}<Button
                  variant="ghost"
                  size="sm"
                  onclick={() => delete byPlayer[t.id]}
                >
                  Use grid defaults for {t.id}
                </Button>{/if}
            </Layout>
          {/if}
        {/each}
      </Layout>
    {/if}
    <Layout kind="between">
      <Button
        variant="outline"
        disabled={!grid.cursors &&
          !Object.keys(grid.overrides).length &&
          !Object.keys(byPlayer).length}
        onclick={() => {
          if (grid.cursors) send('gridAnalysis', 0);
          grid.overrides = {};
          byPlayer = {};
        }}
      >
        Follow main viewer
      </Button>
      <Button onclick={() => (viewerOptions = false)}>Done</Button>
    </Layout>
  </Layout>
</Modal>
