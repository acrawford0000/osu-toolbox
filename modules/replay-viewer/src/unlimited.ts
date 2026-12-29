import { finishDraw, startDraw, finishSample } from '@osu-toolbox/ui';
import type { PaintView } from './model';
import { TileRenderer, type TileResult } from './tile-renderer';
import { recordRenderer, type ReplayAcceleration } from './gpu';

export type Field = { ctx: CanvasRenderingContext2D; view: PaintView };
type Clock = { at: number; time: number; rate: number; end: number; frameEpoch?: number };
type Job = { fields: Field[]; clock: Clock; acceleration: ReplayAcceleration; revision: number };
type Output = { ctx: CanvasRenderingContext2D; result: TileResult };
type Metrics = {
  completed: number;
  tiles: number;
  displayed: number;
  dropped: number;
  oncomplete?: (now: number, time: number, count: number) => void;
};
declare global {
  interface Window {
    __replayFrames?: Metrics;
  }
}
function close(frames: Output[]) {
  for (const { result } of frames) result.bitmap.close();
}
function fits({ ctx, result }: Output) {
  return (
    result.bitmap.width === ctx.canvas.width &&
    result.bitmap.height === ctx.canvas.height &&
    ctx.canvas.isConnected
  );
}

// Transport stays on the host clock. Worker replies drive sampling, and rAF
// consumes just the newest complete set. No polling or per-tile catch-up.
export class Unlimited {
  private job?: Job;
  private workers: TileRenderer[] = [];
  private ready: Output[] = [];
  private pending = 0;
  private raf?: number;
  private generation = 0;
  private failed = false;

  constructor(private fallback: () => void) {}
  status() {
    if (this.failed) return 'Refresh synced · worker unavailable';
    if (!this.job) return '';
    const active = new Set(
      this.job.fields.map(({ ctx }) => ctx.canvas.dataset.renderer).filter(Boolean),
    );
    return active.size ? 'Unlimited · ' + [...active].join(' + ') : 'Preparing workers…';
  }
  update(
    enabled: boolean,
    fields: Field[],
    clock: Clock,
    acceleration: ReplayAcceleration,
    revision = 0,
  ) {
    if (!enabled) this.failed = false;
    if (
      !enabled ||
      this.failed ||
      !clock.rate ||
      document.hidden ||
      !fields.length ||
      fields.some(
        ({ ctx, view }) =>
          !ctx.canvas.width ||
          !ctx.canvas.height ||
          !ctx.canvas.isConnected ||
          view.second ||
          view.stack?.length ||
          view.previewHud ||
          view.replay.live ||
          view.patternColor,
      )
    ) {
      this.stop();
      return false;
    }
    const old = this.job;
    if (
      old &&
      (old.revision !== revision ||
        old.fields.length !== fields.length ||
        fields.some(({ ctx, view }, i) => {
          const prior = old.fields[i]!;
          return (
            prior.ctx !== ctx ||
            prior.view.skin !== view.skin ||
            prior.view.map !== view.map ||
            prior.view.replay !== view.replay
          );
        }))
    )
      this.stop();
    else if (
      old &&
      (old.clock.frameEpoch !== clock.frameEpoch ||
        old.acceleration !== acceleration ||
        old.clock.rate !== clock.rate ||
        fields.some(({ view }, i) => {
          const previous = old.fields[i]!.view;
          return (
            previous.maniaSpeed !== view.maniaSpeed ||
            previous.trails !== view.trails ||
            previous.cursorSize !== view.cursorSize ||
            previous.showHidden !== view.showHidden ||
            previous.showFlashlight !== view.showFlashlight
          );
        }) ||
        Math.abs(clock.time - old.clock.time - (clock.at - old.clock.at) * old.clock.rate) > 20 ||
        fields.some(
          ({ view }, i) =>
            Math.abs(view.time - clock.time - (old.fields[i]!.view.time - old.clock.time)) > 0.01,
        ))
    ) {
      this.discard();
    }
    this.job = { fields, clock, acceleration, revision };
    window.__replayFrames ??= { completed: 0, tiles: 0, displayed: 0, dropped: 0 };
    if (!this.workers.length) this.workers = fields.map(({ ctx }) => new TileRenderer(ctx));
    if (!this.pending) this.sample();
    return true;
  }
  private discard() {
    this.generation++;
    if (this.raf !== undefined) cancelAnimationFrame(this.raf);
    this.raf = undefined;
    close(this.ready);
    this.ready = [];
  }
  stop() {
    if (!this.job) return;
    this.discard();
    this.job = undefined;
    for (const worker of this.workers) worker.stop();
    this.workers = [];
  }
  private fail() {
    this.failed = true;
    this.stop();
    this.fallback();
  }
  private present = () => {
    this.raf = undefined;
    const frames = this.ready;
    this.ready = [];
    try {
      if (document.hidden || !frames.every(fits)) return;
      for (const { ctx, result } of frames) {
        ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);
        ctx.drawImage(result.bitmap, 0, 0);
        recordRenderer(ctx.canvas, result.stats.renderer);
      }
      window.__replayFrames!.displayed++;
    } catch {
      this.fail();
    } finally {
      close(frames);
    }
  };
  private sample() {
    const job = this.job;
    if (
      !job ||
      document.hidden ||
      job.fields.some(
        ({ ctx }) => !ctx.canvas.isConnected || !ctx.canvas.width || !ctx.canvas.height,
      )
    )
      return;
    const { clock, fields, acceleration } = job;
    const time =
      clock.time + Math.max(0, performance.timeOrigin + performance.now() - clock.at) * clock.rate;
    if (time >= clock.end) return;
    this.pending++;
    const generation = this.generation;
    const frames: Output[] = [];
    let remaining = fields.length;
    fields.forEach(({ ctx, view }, i) => {
      const start = startDraw(ctx.canvas, view.skin);
      this.workers[i]!.draw(
        { ...view, time: time + (view.time - clock.time) },
        acceleration,
        () => {},
        false,
        clock,
        (result) => {
          if (result) {
            frames.push({ ctx, result });
            finishDraw(start);
          }
          if (--remaining) return;
          // A failed startup can complete synchronously inside update().
          queueMicrotask(() => {
            this.pending--;
            const metrics = window.__replayFrames!;
            if (generation !== this.generation || document.hidden || !frames.every(fits)) {
              close(frames);
              metrics.dropped++;
            } else if (frames.length !== fields.length) {
              close(frames);
              metrics.dropped++;
              this.fail();
              return;
            } else {
              close(this.ready);
              this.ready = frames;
              this.raf ??= requestAnimationFrame(this.present);
              metrics.completed++;
              metrics.tiles += frames.length;
              finishSample(frames.length);
              try {
                metrics.oncomplete?.(performance.now(), time, frames.length);
              } catch {
                /* optional benchmark */
              }
            }
            // Prime only after a complete WebGPU set. Hide queue notification
            // latency with bounded work, never a timer or speculative chart time.
            // Grid workers already run in parallel. Enqueuing a second set
            // behind the slowest tile roughly doubled sample age on Mayday.
            const pipeline =
              fields.length === 1 &&
              generation === this.generation &&
              frames[0]?.result.stats.renderer === 'WebGPU';
            const depth = pipeline ? 3 : 1;
            for (let i = this.pending; i < depth; i++) this.sample();
          });
        },
      );
    });
  }
}
