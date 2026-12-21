<script lang="ts">
  import {
    PreviewGrid,
    Layout,
    Button,
    Icon,
    Checkbox,
    Select,
    SearchPicker,
    ReplayTransport,
    InputTimeline,
    InputLights,
    LabelValue,
    Note,
    startDraw,
    finishDraw,
  } from '@osu-toolbox/ui';
  import { onMount, untrack } from 'svelte';
  import { paint } from './paint';
  import { observeSurface } from './render-size';
  import { lanes, lights } from './input-display';
  import { modes, stamp } from './review';
  import type { GridReceiver } from './grid-receiver.svelte';
  import { layoutOptions } from './grid.svelte';
  import { replayAcceleration } from './gpu';

  let {
    grid,
    choices,
    send,
  }: {
    grid: GridReceiver;
    choices: { label: string; value: string; detail?: string }[];
    send: (type: string, value?: number, text?: string) => void;
  } = $props();
  let options = $state(false);
  let graphics = $state(replayAcceleration().status);
  $effect(() => {
    if (!options) return;
    graphics = replayAcceleration().status;
    const id = setInterval(() => (graphics = replayAcceleration().status), 1000);
    return () => clearInterval(id);
  });
  let dock = $state('bottom');
  let keys = $state(true);
  let timeline = $state(false);
  let color = $state('player');
  let hidden = $state<string[]>([]);
  const setup = $derived(grid.setup!);
  const clock = $derived(grid.clock!);
  const quality = $derived(clock.quality);
  const selections = $derived([{ value: '', label: 'Empty tile' }, ...setup.options]);
  let inactive = $state(false);
  let position = $state(0);
  let surfaces = $state.raw<(HTMLCanvasElement | undefined)[]>([]);
  let resize = $state(0);
  const tiles = $derived(
    grid.tiles.map((t) =>
      t
        ? {
            label: t.id + ' · ' + modes[t.replay.mode] + ' · ' + t.replay.player,
            background: t.background,
          }
        : null,
    ),
  );
  function attach(i: number, node: HTMLCanvasElement) {
    untrack(() => {
      const next = [...surfaces];
      next[i] = node;
      surfaces = next;
    });
    const off = observeSurface([node], quality, () => resize++);
    return () => {
      off();
      if (surfaces[i] === node) {
        const next = [...surfaces];
        next[i] = undefined;
        surfaces = next;
      }
    };
  }
  onMount(() => {
    const onVisibility = () => {
      inactive = document.hidden;
    };
    onVisibility();
    document.addEventListener('visibilitychange', onVisibility);
    return () => document.removeEventListener('visibilitychange', onVisibility);
  });
  // One interpolation sample per frame across all four canvases, including
  // after seeks. Do not ask each WebView for new replay data every frame.
  $effect(() => {
    const c = clock,
      cells = grid.tiles,
      nodes = surfaces;
    if (inactive || !resize) return;
    const contexts = nodes.map((node) => node?.getContext('2d'));
    let raf = 0,
      previous = -1;
    function render() {
      const now = performance.timeOrigin + performance.now();
      const time = Math.min(c.end, c.time + (c.rate ? Math.max(0, now - c.at) * c.rate : 0));
      // Readouts and key lights share the same time, with less DOM churn.
      if (!c.rate || previous < 0 || now - previous >= 16 || time === c.end) {
        position = time;
        previous = now;
      }
      for (const [i, t] of cells.entries()) {
        const ctx = contexts[i];
        if (!ctx || !t) continue;
        if (!t.skin) {
          ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);
          continue;
        }
        const start = startDraw(ctx.canvas, t.skin);
        paint(ctx, {
          replay: t.replay,
          map: t.map,
          skin: t.skin,
          second: null,
          colors: [t.color, t.color],
          time: time + t.shift,
          trails: c.trails,
          showFlashlight: c.showFlashlight,
          showHidden: c.showHidden,
          cursorSize: c.cursorSize,
        });
        finishDraw(start);
      }
      if (c.rate && time < c.end) raf = requestAnimationFrame(render);
    }
    if (c.rate) raf = requestAnimationFrame(render);
    else render();
    return () => cancelAnimationFrame(raf);
  });
  const readouts = $derived.by(() => {
    if ((!keys && !timeline) || inactive) return [];
    return grid.tiles.flatMap((t) => {
      if (!t || !t.skin || hidden.includes(t.id)) return [];
      const time = position + t.shift;
      const opts = { ...setup.inputs, taiko: color === 'mode', mania: color === 'mode' };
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
  function keydown(e: KeyboardEvent) {
    if (
      e.defaultPrevented ||
      e.altKey ||
      e.ctrlKey ||
      e.metaKey ||
      document.querySelector('[role="dialog"]') ||
      (e.target as HTMLElement)?.closest?.('input,textarea,select,button,[contenteditable]')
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
{#snippet inputs()}
  {#each readouts as row (row.id)}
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
  {/each}
{/snippet}

<PreviewGrid
  {tiles}
  surface={attach}
  dim={clock.dim}
  side={dock}
  readout={readouts.length ? inputs : undefined}
>
  {#snippet toolbar()}
    <Layout kind="between">
      <Layout kind="line">
        <Icon name="Monitor" /><strong>Replay grid</strong><Note>Synced to main</Note>
      </Layout>
      <Layout kind="row">
        <Select
          compact
          label="Grid layout"
          options={layoutOptions}
          bind:value={() => String(tiles.length), (v) => send('gridSize', undefined, v)}
        />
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
              { label: 'Left', value: 'left' },
              { label: 'Right', value: 'right' },
            ]}
            bind:value={dock}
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
                <SearchPicker
                  compact
                  label={'Skin for ' + t.id}
                  searchLabel={'Search skins for ' + t.id}
                  placeholder="Skin, author or client…"
                  options={t.id === 'A' ? choices.filter((c) => c.value !== 'main') : choices}
                  bind:value={() => t.source, (v) => send('gridSkin', i, v)}
                />
              </Layout>
            {:else}<Button size="sm" variant="ghost" onclick={() => send('gridSearch', i)}>
                Search in main window
              </Button>{/if}
          </Layout>
        {/each}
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
