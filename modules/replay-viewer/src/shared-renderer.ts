import type { PaintView, Skin, Replay, Beatmap } from './model.ts';
import { graphicsGeneration, sharedPreference, sharedStatus, automaticRenderer } from './gpu.ts';

type Engine = {
  connect(canvas: OffscreenCanvas, gl: boolean): Promise<void>;
  options(cursor: number, trails: boolean, speed: number): void;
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
    draw(times: Float64Array, cursor: number, trails: boolean): void;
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

export function material(
  s: Pick<Slot, 'map' | 'skin' | 'replay' | 'width' | 'height'>,
  api: Bindings,
) {
  const { map, replay, skin, width, height } = s;
  if (replay.frames.length > 500000 || map.objects.length > 100000) throw Error('Viewer budget');
  const chart = JSON.stringify(map);
  const assets = skin.rendererFiles ? JSON.stringify(skin.rendererFiles) : '';
  if (chart.length > 32 * 1024 * 1024 || assets.length > 72 * 1024 * 1024)
    throw Error('Asset budget');
  const frames = new Float64Array(replay.auto ? 0 : 4 * replay.frames.length);
  if (!replay.auto) {
    for (let i = 0; i < replay.frames.length; i++) frames.set(replay.frames[i]!, 4 * i);
  }
  const stable = replay.auto ? skin.client === 'stable' : !replay.lazer;
  return api.Player.from_view(
    utf8.encode(chart),
    frames,
    utf8.encode(assets),
    replay.mode,
    !!replay.auto,
    stable,
    width,
    height,
  );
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

function slotFor(owner: object, v: PaintView, w: number, h: number) {
  const old = slots.get(owner);
  const mode = sharedPreference();
  if (
    !mode ||
    v.second ||
    (v.stack?.length ?? 0) > 1 ||
    v.replay.live ||
    v.replay.mods !== (v.replay.auto ? 2048 : 0) ||
    v.replay.lazer?.mods?.some((m) => !v.replay.auto || m.acronym !== 'AT') ||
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
) {
  const slot = slotFor(ctx.canvas, v, w, h);
  if (!slot) return false;
  if (!slot.failed && ctx.canvas.isConnected) slot.redraw = redraw;
  if (!slot.engine || !slot.canvas) {
    sharedStatus(slot.failed ? 'fallback' : 'loading');
    return false;
  }
  try {
    slot.engine.options(v.cursorSize, v.trails, v.maniaSpeed ?? 0);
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
    retire(slot);
    if (slot.backend === 'webgpu' && automaticRenderer()) {
      slot.backend = 'webgl2';
      slot.building = build(ctx.canvas, slot);
    } else slot.failed = true;
    sharedStatus('fallback');
    return false;
  }
}
