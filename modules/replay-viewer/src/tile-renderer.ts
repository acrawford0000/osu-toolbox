import type { PaintView, Skin } from './model';
import type { GridClock } from './grid-sync';
import { flagCode, flagImage } from './flags';
import type { ReplayAcceleration, replayAcceleration } from './gpu';
import { recordRenderer } from './gpu';
import { paint } from './paint';

type Art = Omit<Skin, 'images' | 'animations' | 'sounds'> & {
  images: Record<string, ImageBitmap>;
  animations: Record<string, string[]>;
};
export type TileMessage =
  | {
      type: 'load';
      map: PaintView['map'];
      replay: PaintView['replay'];
      skin: Art;
      flag: string;
      badge?: ImageBitmap;
    }
  | {
      type: 'draw';
      confirm?: boolean;
      width: number;
      height: number;
      acceleration: ReplayAcceleration;
      view: Pick<
        PaintView,
        | 'time'
        | 'colors'
        | 'trails'
        | 'analysisCursor'
        | 'flyingNotes'
        | 'cursorSize'
        | 'showHidden'
        | 'showFlashlight'
        | 'maniaSpeed'
      >;
    };
export type TileResult = { bitmap: ImageBitmap; stats: ReturnType<typeof replayAcceleration> };
type Frame = {
  view: PaintView;
  acceleration: ReplayAcceleration;
  done: () => void;
  collect?: (result?: TileResult) => void;
  clock: Pick<GridClock, 'at' | 'time' | 'rate'>;
  obsolete?: boolean;
};

export async function artwork(skin: Skin, flag: string, cancelled: () => boolean) {
  const { images, animations, sounds: _, ...rest } = skin;
  const names = new Map(Object.entries(images).map(([key, img]) => [img, key]));
  const art: Art = {
    ...rest,
    images: {},
    animations: Object.fromEntries(
      Object.entries(animations ?? {}).map(([key, frames]) => [
        key,
        frames.map((img) => names.get(img)!),
      ]),
    ),
  };
  const copies: ImageBitmap[] = [];
  try {
    for (const [key, img] of Object.entries(images)) {
      if (cancelled()) throw Error('Tile replaced');
      const bitmap = await createImageBitmap(img);
      copies.push(bitmap);
      art.images[key] = bitmap;
    }
    const source = flagImage(flag);
    const badge = source && (await createImageBitmap(source));
    if (badge) copies.push(badge);
    return { art, copies, badge };
  } catch (e) {
    for (const image of copies) image.close();
    throw e;
  }
}

// Synchronous tiles share a cache. Keep all their tracks hot for the next
// grid update, even when the first and last tiles use different artwork.
let batch: object | undefined;
function paintFallback(ctx: CanvasRenderingContext2D, view: PaintView) {
  if (!batch) {
    batch = {};
    queueMicrotask(() => (batch = undefined));
  }
  paint(ctx, view, batch);
}

// The surface remains owned by the window. A failed worker can be replaced by
// synchronous paint without replacing the canvas, its focus or resize observer.
export class TileRenderer {
  private worker?: Worker;
  private disabled = false;
  private pending?: Frame;
  private active?: Frame;
  // Confirmed WebGPU samples can overlap while the previous fence resolves.
  // The worker replies in submission order. Refresh mode keeps one active draw.
  private readonly submitted: Frame[] = [];
  private source?: PaintView;
  private flag = '';
  private badge?: ReturnType<typeof flagImage>;
  private timeout?: ReturnType<typeof setTimeout>;
  stats?: TileResult['stats'];
  constructor(private ctx: CanvasRenderingContext2D) {}
  draw(
    view: PaintView,
    acceleration: ReplayAcceleration,
    done: () => void,
    paused: boolean,
    clock: Frame['clock'],
    collect?: Frame['collect'],
  ) {
    if (
      this.disabled ||
      typeof Worker === 'undefined' ||
      typeof OffscreenCanvas === 'undefined' ||
      typeof createImageBitmap === 'undefined'
    ) {
      if (collect) return collect();
      paintFallback(this.ctx, view);
      done();
      return;
    }
    const flag = flagCode(view.replay);
    const badge = flagImage(flag);
    if (
      this.source?.map !== view.map ||
      this.source.replay !== view.replay ||
      this.source.skin !== view.skin ||
      this.flag !== flag ||
      this.badge !== badge
    ) {
      this.stop();
      if (!collect) this.ctx.clearRect(0, 0, this.ctx.canvas.width, this.ctx.canvas.height);
      this.source = view;
      this.flag = flag;
      this.badge = badge;
      this.pending = { view, acceleration, done, clock, collect };
      this.start(view, flag);
      return;
    }
    // At most one task is in flight. A slow tile skips to the latest clock sample.
    if (this.active && !collect) {
      // Compare successive host anchors, not the age of the worker result.
      // A busy tile can be several corrections behind without a seek.
      const prior = this.pending?.clock ?? this.active.clock;
      if (
        paused ||
        (prior !== clock &&
          Math.abs(clock.time - prior.time - (clock.at - prior.at) * prior.rate) > 100)
      )
        this.active.obsolete = true;
    }
    this.pending?.collect?.();
    this.pending = { view, acceleration, done, clock, collect };
    this.flush();
  }
  private loading = false;
  private async start(view: PaintView, flag: string) {
    this.loading = true;
    let w: Worker;
    try {
      w = new Worker(new URL('./tile.worker.ts', import.meta.url), {
        type: 'module',
        name: 'Replay tile',
      });
    } catch {
      this.fail();
      return;
    }
    this.worker = w;
    w.onerror = (e) => {
      e.preventDefault();
      if (this.worker === w) this.fail();
    };
    w.onmessageerror = () => {
      if (this.worker === w) this.fail();
    };
    w.onmessage = ({ data }: { data: TileResult }) => {
      const f = this.active;
      if (this.worker !== w || !f) {
        data?.bitmap?.close();
        return;
      }
      if (!data?.bitmap) {
        this.fail();
        return;
      }
      clearTimeout(this.timeout);
      if (f.collect) {
        this.active = this.submitted.shift();
        if (this.active) this.timeout = setTimeout(() => this.fail(), 10000);
        this.stats = data.stats;
        f.collect(data);
        this.flush();
        return;
      }
      const { canvas } = this.ctx;
      try {
        if (
          data.bitmap.width === canvas.width &&
          data.bitmap.height === canvas.height &&
          !f.obsolete
        ) {
          this.ctx.clearRect(0, 0, canvas.width, canvas.height);
          this.ctx.drawImage(data.bitmap, 0, 0);
          this.stats = data.stats;
          // Presentation must not depend on optional worker diagnostics.
          if (data.stats?.renderer) recordRenderer(canvas, data.stats.renderer);
          else delete canvas.dataset.renderer;
          f.done();
        }
      } catch {
        this.fail();
        return;
      } finally {
        data.bitmap.close();
      }
      this.active = undefined;
      this.flush();
    };
    this.timeout = setTimeout(() => this.fail(), 10000);
    try {
      const { art, copies, badge } = await artwork(view.skin, flag, () => this.worker !== w);
      if (w !== this.worker) {
        for (const img of copies) img.close();
        return;
      }
      try {
        w.postMessage(
          {
            type: 'load',
            map: view.map,
            replay: view.replay,
            skin: art,
            flag,
            badge,
          } satisfies TileMessage,
          copies,
        );
      } catch (e) {
        for (const img of copies) img.close();
        throw e;
      }
      this.loading = false;
      this.flush();
    } catch {
      if (w === this.worker) this.fail();
    }
  }
  private flush() {
    if (this.loading || !this.worker || !this.pending) return;
    const frame = this.pending;
    if (this.active) {
      if (!frame.collect || !this.active.collect) return;
      this.submitted.push(frame);
    } else this.active = frame;
    this.pending = undefined;
    const { view, acceleration } = frame;
    const {
      time,
      colors,
      analysisCursor,
      trails,
      flyingNotes,
      cursorSize,
      showHidden,
      showFlashlight,
      maniaSpeed,
    } = view;
    const { width, height } = this.ctx.canvas;
    clearTimeout(this.timeout);
    this.timeout = setTimeout(() => this.fail(), 10000);
    try {
      this.worker.postMessage({
        type: 'draw',
        confirm: !!frame.collect,
        width,
        height,
        acceleration,
        view: {
          time,
          colors,
          analysisCursor,
          trails,
          flyingNotes,
          cursorSize,
          showHidden,
          showFlashlight,
          maniaSpeed,
        },
      } satisfies TileMessage);
    } catch {
      this.fail();
    }
  }
  private fail() {
    const frame = this.pending ?? this.active;
    this.stop();
    this.disabled = true;
    if (frame && !frame.collect) {
      paintFallback(this.ctx, frame.view);
      frame.done();
    }
  }
  stop() {
    clearTimeout(this.timeout);
    this.worker?.terminate();
    this.worker = undefined;
    this.active?.collect?.();
    for (const frame of this.submitted) frame.collect?.();
    this.submitted.length = 0;
    this.pending?.collect?.();
    this.active = this.pending = undefined;
    this.source = undefined;
    this.stats = undefined;
    if (this.ctx.canvas.dataset) delete this.ctx.canvas.dataset.renderer;
    this.badge = undefined;
  }
}
