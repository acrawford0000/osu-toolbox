import { supportedReplay } from './shared-renderer';
import type { FieldStyle } from './paint';
import type { Field, Clock } from './unlimited';
import type { BeamRequest } from './beam.worker';
import { artwork, type TileMessage } from './tile-renderer';
import { flagImage, flagCode } from './flags';
import { sharedAvailable, type ReplayAcceleration } from './gpu';

type Reply = (bitmap?: ImageBitmap, styles?: FieldStyle[], sampled?: number) => void;

// Shipping builds always use the batched worker for compatible playfields.
// Trace tools can vary queue depth without changing a user's preferences.
declare global {
  interface Window {
    __replayTraceOptions?: { depth?: number; layers?: boolean };
  }
}
export function beamDepth() {
  const n = window.__replayTraceOptions?.depth;
  return n === 1 || n === 3 ? n : 2;
}

export function compatibleSet(fields: Field[], acceleration: ReplayAcceleration) {
  if (
    !sharedAvailable ||
    (fields.length !== 4 && fields.length !== 1) ||
    (acceleration !== 'auto' && acceleration !== 'webgpu')
  )
    return false;
  const first = fields[0]!;
  const { width, height } = first.ctx.canvas;
  if (
    width > 4096 ||
    height > 4096 ||
    (fields.length === 1
      ? width * height > 8388608
      : (width + Math.ceil(width / 32) * 32) * (height + Math.ceil(height / 32) * 32) > 16777216)
  )
    return false;
  return fields.every(({ ctx, view }) => {
    const replay = view.replay;
    return (
      ctx.canvas.width === width &&
      ctx.canvas.height === height &&
      view.cursorSize === first.view.cursorSize &&
      view.trails === first.view.trails &&
      view.showHidden === first.view.showHidden &&
      view.showFlashlight === first.view.showFlashlight &&
      replay.mode === 0 &&
      supportedReplay(replay) &&
      (replay.auto || replay.frames.length > 0)
    );
  });
}

export class BeamClient {
  private worker: Worker;
  private readonly layers: boolean;
  private pending: Reply[] = [];
  private timer?: ReturnType<typeof setTimeout>;
  private load: Promise<void>;
  private stopped = false;
  private flags;
  readonly width;
  readonly height;

  constructor(fields: Field[]) {
    const { width, height } = fields[0]!.ctx.canvas;
    const single = fields.length === 1;
    this.layers = window.__replayTraceOptions?.layers === true;
    this.width = width;
    this.height = height;
    this.flags = fields.map(({ view }) => {
      const code = flagCode(view.replay);
      return { code, image: flagImage(code) };
    });
    const worker = (this.worker = new Worker(new URL('./beam.worker.ts', import.meta.url), {
      type: 'module',
      name: single ? 'Beam single WebGPU' : 'Beam four-view WebGPU',
    }));
    worker.onerror = (e) => {
      e.preventDefault();
      this.stop();
    };
    worker.onmessageerror = () => this.stop();
    worker.onmessage = ({
      data,
    }: MessageEvent<{ bitmap?: ImageBitmap; styles?: FieldStyle[]; sampled?: number }>) => {
      const { bitmap, styles } = data;
      if (
        !bitmap ||
        !Number.isFinite(data.sampled) ||
        !!styles !== this.layers ||
        (styles && styles.length !== fields.length) ||
        bitmap.width !== width + (single ? 0 : Math.ceil(width / 32) * 32) ||
        bitmap.height !== height + (single ? 0 : Math.ceil(height / 32) * 32)
      ) {
        bitmap?.close();
        this.stop();
        return;
      }
      const reply = this.pending.shift();
      if (!reply) {
        bitmap.close();
        return;
      }
      clearTimeout(this.timer);
      if (this.pending.length) this.watch();
      reply(bitmap, styles, data.sampled);
    };
    this.load = this.upload(fields);
  }

  matches(fields: Field[]) {
    if (fields.length !== this.flags.length) return false;
    return fields.every(({ view, ctx }, i) => {
      const code = flagCode(view.replay);
      return (
        ctx.canvas.width === this.width &&
        ctx.canvas.height === this.height &&
        code === this.flags[i]!.code &&
        flagImage(code) === this.flags[i]!.image
      );
    });
  }

  private async upload(fields: Field[]) {
    const copies: ImageBitmap[] = [];
    const tiles: Extract<TileMessage, { type: 'load' }>[] = [];
    try {
      for (const [i, { view }] of fields.entries()) {
        const flag = this.flags[i]!.code;
        const item = await artwork(view.skin, flag, () => this.stopped);
        copies.push(...item.copies);
        if (this.stopped) return;
        tiles.push({
          type: 'load',
          map: view.map,
          replay: view.replay,
          skin: item.art,
          flag,
          badge: item.badge,
        });
      }
      this.worker.postMessage(
        {
          type: 'load',
          layers: this.layers,
          tiles,
          width: this.width,
          height: this.height,
        } satisfies BeamRequest,
        copies,
      );
      copies.length = 0;
    } finally {
      for (const image of copies) image.close();
    }
  }

  private watch() {
    this.timer = setTimeout(() => this.stop(), 15000);
  }

  draw(fields: Field[], clock: Clock, continuous: boolean, done: Reply) {
    if (this.stopped) return done();
    if (!this.pending.length) this.watch();
    this.pending.push(done);
    const { cursorSize, trails, analysisCursor, showHidden, showFlashlight } = fields[0]!.view;
    void this.load
      .then(() => {
        if (!this.stopped)
          this.worker.postMessage({
            type: 'frame',
            continuous,
            analysisCursor,
            clock,
            offsets: fields.map(({ view }) => view.time - clock.time),
            colors: fields.map(({ view }) => view.colors),
            cursorSize,
            trails,
            showHidden,
            showFlashlight,
          } satisfies BeamRequest);
      })
      .catch(() => this.stop());
  }

  stop() {
    if (this.stopped) return;
    this.stopped = true;
    clearTimeout(this.timer);
    this.worker.terminate();
    for (const reply of this.pending.splice(0)) reply();
  }
}
