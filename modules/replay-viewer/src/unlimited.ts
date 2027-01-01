import { paintGridHud, type FieldStyle } from './paint';
import { BeamClient, beamDepth, compatibleSet } from './beam';
import { finishDraw, startDraw, finishSample } from '@osu-toolbox/ui';
import type { PaintView } from './model';
import { TileRenderer, type TileResult } from './tile-renderer';
import { recordRenderer, type ReplayAcceleration } from './gpu';

export type Field = { ctx: CanvasRenderingContext2D; view: PaintView };
export type Clock = { at: number; time: number; rate: number; end: number; frameEpoch?: number };
type Job = {
  continuous: boolean;
  fields: Field[];
  clock: Clock;
  acceleration: ReplayAcceleration;
  revision: number;
};
type Output = { ctx: CanvasRenderingContext2D; result: TileResult };
type Atlas = {
  bitmap: ImageBitmap;
  styles?: FieldStyle[];
  origin: number;
  fields: Field[];
  width: number;
  height: number;
};
type Ready = { time: number; frames: Output[]; atlas?: Atlas };
type Metrics = {
  onpresent?: (now: number, time: number, beam: boolean, deferred: boolean, depth: number) => void;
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
  private ready?: Ready;
  private beam?: BeamClient;
  private readonly depth = beamDepth();
  private continuous = false;
  private beamFailed = false;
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
    return active.size
      ? (this.job.continuous ? 'Unlimited · ' : '') + [...active].join(' + ')
      : 'Preparing workers…';
  }
  update(
    continuous: boolean,
    fields: Field[],
    clock: Clock,
    acceleration: ReplayAcceleration,
    revision = 0,
  ) {
    if (!clock.rate || this.continuous !== continuous) {
      this.failed = this.beamFailed = false;
      this.continuous = continuous;
    }
    if (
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
    const useBeam = !this.beamFailed && compatibleSet(fields, acceleration);
    if (!continuous && !useBeam) {
      this.stop();
      return false;
    }
    const old = this.job;
    if (
      old &&
      (old.continuous !== continuous ||
        !!this.beam !== !!useBeam ||
        (this.beam && !this.beam.matches(fields)) ||
        old.revision !== revision ||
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
            previous.analysisCursor !== view.analysisCursor ||
            previous.flyingNotes !== view.flyingNotes ||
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
    this.job = { continuous, fields, clock, acceleration, revision };
    window.__replayFrames ??= { completed: 0, tiles: 0, displayed: 0, dropped: 0 };
    if (useBeam && !this.beam) {
      try {
        this.beam = new BeamClient(fields);
      } catch {
        this.beamFailed = true;
      }
    }
    if (!continuous && !this.beam) {
      this.stop();
      return false;
    }
    if (!this.beam && !this.workers.length)
      this.workers = fields.map(({ ctx }) => new TileRenderer(ctx));
    if (!this.pending) this.sample();
    return true;
  }
  private discard() {
    this.generation++;
    if (this.raf !== undefined) cancelAnimationFrame(this.raf);
    this.raf = undefined;
    this.release();
  }
  private release() {
    if (!this.ready) return;
    this.ready.atlas?.bitmap.close();
    close(this.ready.frames);
    this.ready = undefined;
  }
  stop() {
    if (!this.job) return;
    this.discard();
    this.job = undefined;
    this.beam?.stop();
    this.beam = undefined;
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
    if (!this.ready) return;
    const { time, frames, atlas } = this.ready;
    try {
      if (document.hidden || !frames.every(fits)) return;
      if (atlas) {
        const { bitmap, width, height, fields } = atlas;
        if (
          fields.some(
            ({ ctx }) =>
              !ctx.canvas.isConnected || ctx.canvas.width !== width || ctx.canvas.height !== height,
          )
        )
          return;
        for (const [i, { ctx, view }] of fields.entries()) {
          ctx.clearRect(0, 0, width, height);
          const blit = (source: ImageBitmap) =>
            ctx.drawImage(
              source,
              (i % 2) * (bitmap.width - width),
              (i >> 1) * (bitmap.height - height),
              width,
              height,
              0,
              0,
              width,
              height,
            );
          blit(bitmap);
          if (atlas.styles)
            paintGridHud(
              ctx,
              { ...view, time: time + (view.time - atlas.origin) },
              0,
              0,
              width,
              height,
              atlas.styles[i]!,
            );
          recordRenderer(ctx.canvas, 'WebGPU');
        }
      }
      for (const { ctx, result } of frames) {
        ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);
        ctx.drawImage(result.bitmap, 0, 0);
        recordRenderer(ctx.canvas, result.stats.renderer);
      }
      const metrics = window.__replayFrames!;
      metrics.displayed++;
      if (this.continuous && atlas?.styles) finishSample(atlas.fields.length);
      try {
        metrics.onpresent?.(
          performance.now(),
          time,
          !!atlas,
          !!atlas?.styles,
          atlas && this.continuous ? (atlas.fields.length === 1 ? 2 : this.depth) : 1,
        );
      } catch {
        /* optional benchmark */
      }
    } catch {
      if (atlas) {
        this.beamFailed = true;
        this.stop();
        this.fallback();
      } else this.fail();
    } finally {
      this.release();
    }
  };
  private publish(ready: Ready, count: number) {
    this.release();
    this.ready = ready;
    this.raf ??= requestAnimationFrame(this.present);
    const metrics = window.__replayFrames!;
    metrics.completed++;
    metrics.tiles += count;
    if (this.continuous && !ready.atlas?.styles) finishSample(count);
    try {
      metrics.oncomplete?.(performance.now(), ready.time, count);
    } catch {
      /* optional benchmark */
    }
  }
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
    const beam = this.beam;
    if (beam) {
      const starts = fields.map(({ ctx, view }) => startDraw(ctx.canvas, view.skin));
      beam.draw(fields, clock, job.continuous, (bitmap, styles, sampled) =>
        queueMicrotask(() => {
          this.pending--;
          if (generation !== this.generation || document.hidden) {
            bitmap?.close();
            window.__replayFrames!.dropped++;
          } else if (!bitmap || sampled === undefined || !beam.matches(fields)) {
            // A flag or backing size can change before Svelte processes the update.
            // Rebind on fresh fields rather than polling a retired worker.
            bitmap?.close();
            window.__replayFrames!.dropped++;
            this.beamFailed = !bitmap;
            this.stop();
            this.fallback();
            return;
          } else {
            for (const start of starts) finishDraw(start);
            this.publish(
              {
                time: sampled,
                frames: [],
                atlas: {
                  bitmap,
                  styles,
                  origin: clock.time,
                  fields,
                  width: beam.width,
                  height: beam.height,
                },
              },
              fields.length,
            );
          }
          // The paced host supplies one sample per display tick. Only an
          // unlimited job replenishes credits from GPU completions.
          if (!this.job?.continuous) return;
          const depth =
            beam === this.beam && generation === this.generation
              ? fields.length === 1
                ? 2
                : this.depth
              : 1;
          for (let i = this.pending; i < depth; i++) this.sample();
        }),
      );
      return;
    }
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
              this.publish({ time, frames }, frames.length);
            }
            // Prime only after a complete WebGPU set. Hide queue notification
            // latency with bounded work, never a timer or speculative chart time.
            // Grid workers already run in parallel. Enqueuing a second set
            // behind the slowest tile roughly doubled sample age on Mayday.
            if (!this.job?.continuous) return;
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
