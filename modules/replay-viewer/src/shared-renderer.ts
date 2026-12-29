import { catchObjects, caught } from './catch.ts';
import { maniaScroll } from './mania-layout.ts';
import { taikoMultiplier } from './tracks.ts';
import { constantVelocity } from './drum.ts';
import { chart as chartData, playfield, clamp } from './playfield.ts';
import { analysisFor } from './review.ts';
import type { PaintView, Skin, Replay, Beatmap } from './model.ts';
import { graphicsGeneration, sharedPreference, sharedStatus, automaticRenderer } from './gpu.ts';

type Engine = {
  viewer_standard(radius: number, preempt: number, colors: Uint32Array): void;
  viewer_style(frames: number, flat: boolean, rotate: boolean): boolean;
  has_combo_font(): boolean;
  viewer_scroll(units: number, constant: boolean): void;
  viewer_catch(data: Float64Array, radius: number, preempt: number, edge: number): void;
  viewer_timings(data: Float64Array): void;
  connect(canvas: OffscreenCanvas, gl: boolean): Promise<void>;
  options(
    cursor: number,
    trails: boolean,
    speed: number,
    drumPulse: boolean,
    hidden: boolean,
    flyingNotes: boolean,
  ): void;
  draw(time: number): void;
  free(): void;
};
interface Bindings {
  default(): Promise<unknown>;
  Beam: new (
    a: Engine,
    b: Engine,
    c: Engine,
    d: Engine,
  ) => {
    connect(canvas: OffscreenCanvas): Promise<void>;
    viewer_style(index: number, frames: number, flat: boolean, rotate: boolean): number;
    draw(times: Float64Array, cursor: number, trails: boolean, hidden: number): void;
  };
  Player: {
    from_view(
      chart: Uint8Array,
      frames: Float64Array,
      skin: Uint8Array,
      mode: number,
      auto: boolean,
      stable: boolean,
      w: number,
      h: number,
      projection: Float64Array,
    ): Engine;
  };
}
type Backend = 'webgpu' | 'webgl2';
type Slot = {
  map: Beatmap;
  replay: Replay;
  skin: Skin;
  generation: number;
  width: number;
  height: number;
  backend: Backend;
  engine?: Engine;
  standard?: { balls: boolean; digits: boolean };
  canvas?: OffscreenCanvas;
  building?: Promise<void>;
  resizing: boolean;
  failed?: boolean;
  redraw?: () => void;
};
let moduleReady: Promise<Bindings> | undefined;
export function bindings() {
  if (!moduleReady) {
    const url = new URL('/replay-wgpu/web_grid_probe.js', globalThis.location.origin);
    moduleReady = import(/* @vite-ignore */ url.href).then(async (api: Bindings) => {
      await api.default();
      return api;
    });
  }
  return moduleReady;
}
const slots = new WeakMap<object, Slot>();
const utf8 = new TextEncoder();

export function standardStyle(skin: Skin) {
  const { images, animations, legacy, flat } = skin;
  // Special blend layers and animated follow rings use the original sprites.
  const overlay =
    images['sliderb-spec'] ||
    images['sliderb-nd'] ||
    animations?.sliderfollowcircle?.length ||
    !(images.sliderb || images.sliderb0);
  return [
    overlay ? -1 : (animations?.sliderb?.length ?? 0),
    flat,
    legacy?.cursorRotate !== false && legacy?.cursorTrailRotate !== false,
  ] as const;
}

export function material(
  s: Pick<Slot, 'map' | 'skin' | 'replay' | 'width' | 'height'>,
  api: Bindings,
) {
  const { map, replay, skin, width, height } = s;
  if (replay.frames.length > 500000 || map.objects.length > 100000) throw Error('Viewer budget');
  const field = playfield(map, replay);
  // Project into the adapter's private decoded chart once, without duplicating paths in JS.
  let projection = new Float64Array(0);
  if (replay.mode === 0) {
    projection = new Float64Array(map.objects.length + 2);
    projection[0] = Number(field.flipX);
    projection[1] = Number(field.flipY);
    const origin = field.x(0);
    for (let i = 0; i < map.objects.length; i++) projection[i + 2] = field.x(0, i) - origin;
  } else if (replay.mode === 1) {
    projection = new Float64Array([
      taikoMultiplier(map, field, replay, clamp(width / height, 1.25, 16 / 9)),
      field.constantDrums ? constantVelocity(map) : 0,
    ]);
  } else if (replay.mode === 3) {
    projection = new Float64Array([field.columns, Number(field.flipX)]);
  }
  const chart = JSON.stringify(map);
  const assets = skin.rendererFiles ? JSON.stringify(skin.rendererFiles) : '';
  if (chart.length > 32 * 1024 * 1024 || assets.length > 72 * 1024 * 1024)
    throw Error('Asset budget');
  // Preserve Auto's projected cursor and exact mania jack/release masks.
  const synthesize = !!replay.auto && (replay.mode === 1 || replay.mode === 2);
  const frames = new Float64Array(synthesize ? 0 : 4 * replay.frames.length);
  if (!synthesize) {
    for (let i = 0; i < replay.frames.length; i++) frames.set(replay.frames[i]!, 4 * i);
  }
  const stable = replay.auto ? skin.client === 'stable' : replay.version < 30_000_000;
  const engine = api.Player.from_view(
    utf8.encode(chart),
    frames,
    utf8.encode(assets),
    replay.mode,
    synthesize,
    stable,
    width,
    height,
    projection,
  );
  try {
    const rgb = (color: string) => parseInt(color.slice(1, 7), 16);
    if (replay.mode === 0)
      engine.viewer_standard(field.radius, field.preempt, Uint32Array.from(skin.colors, rgb));
    if (replay.mode === 2) {
      const fruit = catchObjects(map, replay);
      if (!fruit) throw Error('Catch budget');
      const { combo } = chartData(map);
      const colors = skin.colors.map(rgb);
      // Fixed stride, bounded by catchObjects. No per-drop JS arrays or JSON copies.
      const kinds = { fruit: 0, droplet: 1, tiny: 2, banana: 3 };
      const drops = new Float64Array(fruit.length * 8);
      for (let i = 0; i < fruit.length; i++) {
        const o = fruit[i]!;
        const k = i * 8;
        drops[k] = o.time;
        drops[k + 1] = o.x;
        drops[k + 2] = o.index;
        drops[k + 3] = kinds[o.kind];
        drops[k + 4] = o.angle;
        drops[k + 5] = Number(caught(o, replay, field));
        drops[k + 6] = Number(o.hyperDash);
        drops[k + 7] =
          o.kind === 'banana' ? 0xffda68 : (colors[combo[o.index]! % colors.length] ?? 0x71d8ec);
      }
      engine.viewer_catch(
        drops,
        field.radius,
        field.preempt,
        parseInt((skin.legacy?.hyperDashFruit ?? '#fc5f78').slice(1).padEnd(8, 'f'), 16),
      );
    } else {
      const { heads, tails } = analysisFor(map, replay);
      // Sparse object-indexed outcomes. Zero means unknown, -1 miss, +1 hit.
      const timings = new Float64Array(map.objects.length * 4);
      for (let i = 0; i < map.objects.length; i++) {
        const head = heads[i],
          tail = tails[i];
        if (head) {
          timings[i * 4] = head.time;
          timings[i * 4 + 1] = head.result ? 1 : -1;
        }
        if (tail) {
          timings[i * 4 + 2] = tail.time;
          timings[i * 4 + 3] = tail.result ? 1 : -1;
        }
      }
      engine.viewer_timings(timings);
    }
    return engine;
  } catch (error) {
    engine.free();
    throw error;
  }
}

function retire(slot: Slot) {
  slot.engine?.free();
  slot.engine = undefined;
  slot.canvas = undefined;
}
async function build(owner: object, s: Slot) {
  try {
    // Collapse a burst of resize events before copying the chart and skin again.
    if (s.resizing) await new Promise((resolve) => setTimeout(resolve, 100));
    const api = await bindings();
    while (slots.get(owner) === s) {
      let engine: Engine | undefined;
      try {
        const canvas = new OffscreenCanvas(s.width, s.height);
        if (s.backend === 'webgl2') {
          if (
            !canvas.getContext('webgl2', {
              antialias: false,
              alpha: true,
              premultipliedAlpha: true,
            })
          )
            throw Error('No WebGL2');
          canvas.addEventListener('webglcontextlost', () => {
            if (s.canvas === canvas) {
              retire(s);
              s.failed = true;
            }
          });
        }
        engine = material(s, api);
        await engine.connect(canvas, s.backend === 'webgl2');
        if (slots.get(owner) !== s || s.generation !== graphicsGeneration()) {
          engine.free();
          return;
        }
        if (s.replay.mode === 0) {
          const balls = engine.viewer_style(...standardStyle(s.skin));
          s.standard = { balls, digits: engine.has_combo_font() };
        }
        s.engine = engine;
        s.canvas = canvas;
        if (s.redraw) queueMicrotask(s.redraw);
        s.redraw = undefined;
        return;
      } catch {
        engine?.free();
        if (s.backend === 'webgl2' || !automaticRenderer()) break;
        s.backend = 'webgl2';
      }
    }
  } catch {
    /* Missing bindings or WebAssembly blocked by the host. */
  }
  s.failed = true;
  s.redraw = undefined;
}

// Only admit changes represented in the viewer geometry, inputs or map clock.
// Random and assisted patterns still need their dedicated Canvas handling.
const sharedMods = new Set([
  'NF',
  'EZ',
  'HD',
  'HR',
  'SD',
  'DT',
  'HT',
  'NC',
  'FL',
  'SO',
  'PF',
  'V2',
  'MR',
  'DA',
  'DC',
  'CL',
  'WU',
  'WD',
  'NM',
]);
const sharedBits =
  1 | 2 | 8 | 16 | 32 | 64 | 256 | 512 | 1024 | 4096 | 16384 | (1 << 29) | (1 << 30);
export function supportedReplay(replay: Replay) {
  if (replay.mode === 2) return true;
  if ((replay.mods & ~sharedBits) !== (replay.auto ? 2048 : 0)) return false;
  return !replay.lazer?.mods?.some(
    ({ acronym }) =>
      !sharedMods.has(acronym) &&
      !(replay.auto && acronym === 'AT') &&
      !((replay.mode === 1 || replay.mode === 3) && acronym === 'CS'),
  );
}

function slotFor(owner: object, v: PaintView, w: number, h: number) {
  const old = slots.get(owner);
  const mode = sharedPreference();
  if (
    !mode ||
    v.second ||
    (v.stack?.length ?? 0) > 1 ||
    v.replay.live ||
    !supportedReplay(v.replay) ||
    v.patternColor ||
    v.previewHud ||
    typeof OffscreenCanvas === 'undefined' ||
    w > 4096 ||
    h > 4096 ||
    w * h > 8388608 ||
    (!v.replay.auto && !v.replay.frames.length)
  ) {
    if (old) {
      slots.delete(owner);
      retire(old);
    }
    if (mode) sharedStatus('fallback');
    return;
  }
  const generation = graphicsGeneration();
  if (
    old &&
    old.generation === generation &&
    old.map === v.map &&
    old.replay === v.replay &&
    old.skin === v.skin &&
    old.width === w &&
    old.height === h
  )
    return old;
  if (old) retire(old);
  const slot: Slot = {
    generation,
    resizing: !!old && (old.width !== w || old.height !== h),
    map: v.map,
    replay: v.replay,
    skin: v.skin,
    width: w,
    height: h,
    backend: mode,
  };
  slots.set(owner, slot);
  slot.building = build(owner, slot);
  return slot;
}

export function sharedStandard(owner: object) {
  return slots.get(owner)?.standard;
}

export function prepareShared(owner: object, v: PaintView, w: number, h: number) {
  return slotFor(owner, v, w, h)?.building;
}

// The WASM adapter configures this exact surface. Wait on its actual queue,
// never a separately requested device. Canvas2D composition follows the field.
const lost = new WeakSet<GPUDevice>();
const observed = new WeakSet<GPUDevice>();
export function submittedField(owner: object) {
  const slot = slots.get(owner);
  if (slot?.backend !== 'webgpu' || !slot.canvas) return;
  const context = slot.canvas.getContext('webgpu') as GPUCanvasContext | null;
  const device = context?.getConfiguration?.()?.device;
  if (!device) return;
  if (!observed.has(device)) {
    observed.add(device);
    void device.lost.then(() => lost.add(device));
  }
  return device.queue.onSubmittedWorkDone().then(() => {
    if (lost.has(device)) throw Error('Replay GPU lost');
  });
}

// Keep the existing visible canvas and HUD, including captureStream and input routing.
export function sharedField(
  ctx: CanvasRenderingContext2D,
  v: PaintView,
  w: number,
  h: number,
  redraw: () => void,
  hidden: boolean,
  drumBackdrop?: () => number,
) {
  const slot = slotFor(ctx.canvas, v, w, h);
  if (!slot) return false;
  if (!slot.failed && ctx.canvas.isConnected) slot.redraw = redraw;
  if (!slot.engine || !slot.canvas) {
    sharedStatus(slot.failed ? 'fallback' : 'loading');
    return false;
  }
  try {
    if (v.replay.mode === 3) {
      const { units, constant } = maniaScroll(v);
      slot.engine.viewer_scroll(units, !!constant);
    }
    slot.engine.options(
      v.cursorSize,
      v.trails,
      v.maniaSpeed ?? 0,
      drumBackdrop?.() === 1,
      hidden,
      v.flyingNotes !== false,
    );
    slot.engine.draw(v.time);
    // Each successful draw presents a fresh surface. Transfer that image
    // once, before drawing the HUD, to avoid Chromium's canvas-source copy.
    if (slot.backend === 'webgpu' && ctx.canvas instanceof OffscreenCanvas) {
      const field = slot.canvas.transferToImageBitmap();
      try {
        ctx.drawImage(field, 0, 0);
      } finally {
        field.close();
      }
    } else ctx.drawImage(slot.canvas, 0, 0);
    slot.redraw = undefined;
    sharedStatus(slot.backend);
    return true;
  } catch {
    if (drumBackdrop) ctx.clearRect(0, 0, w, h);
    retire(slot);
    if (slot.backend === 'webgpu' && automaticRenderer()) {
      slot.backend = 'webgl2';
      slot.building = build(ctx.canvas, slot);
    } else slot.failed = true;
    sharedStatus('fallback');
    return false;
  }
}
