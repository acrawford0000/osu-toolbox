import type { Beatmap, Replay } from './model.ts';
import { analysisFor, type Outcome } from './review.ts';
import { catchObjects } from './catch.ts';
import { playedDifficulty } from '@osu-toolbox/score-queries';

type Kind =
  | 'note'
  | 'hold'
  | 'slider'
  | 'tick'
  | 'edge'
  | 'tail'
  | 'spin'
  | 'bonus'
  | 'droplet'
  | 'tiny'
  | 'banana'
  | 'swell';
export type HealthCurve = {
  initial: number;
  points: [time: number, hp: number, lossPerMs: number][];
};
export type HealthInput = {
  mode: number;
  legacy: boolean;
  hp: number;
  retries: number;
  start: number;
  end: number;
  breaks: [number, number][];
  chart: [number, number, Kind, number, number][];
  events: [number, Kind, number, number][];
};

// The calibration chart includes the whole map even when playback stops early.
// Keep attempts independent. No life samples or recorded result enter this request.
export function healthInput(map: Beatmap, r: Replay): HealthInput | undefined {
  if (r.auto || !map.objects.length) return;
  const a = analysisFor(map, r);
  if (!a.available || a.events.length > 250000) return;
  const classic = r.lazer?.mods?.find((m) => m.acronym === 'CL');
  const legacy =
    (r.version < 30000000 && !(r.mode === 3 && r.mods & (1 << 29))) ||
    (r.mode === 0 && !!classic && classic.settings?.classic_health !== false);
  const settings = r.lazer?.mods?.find((m) => m.acronym === 'EZ')?.settings;
  const attempts = settings?.retries;
  const retries =
    r.mode !== 1 && r.mods & 2
      ? typeof attempts === 'number' &&
        Number.isInteger(attempts) &&
        attempts >= 0 &&
        attempts <= 10
        ? attempts
        : 2
      : 0;
  const hp = playedDifficulty(map, r)?.hp ?? map.hp ?? 5;
  const chart: HealthInput['chart'] = [];
  const events: HealthInput['events'] = [];
  const heads = new Map<Outcome, number>(),
    tails = new Map<Outcome, number>();
  if (r.mode === 2) {
    const fruit = catchObjects(map, r);
    if (!fruit) return;
    for (const o of fruit) {
      chart.push([o.time, o.time, o.kind === 'fruit' ? 'note' : o.kind, 0, 0]);
    }
  } else
    for (const [i, o] of map.objects.entries()) {
      const head = a.heads[i],
        tail = a.tails[i];
      if (head) heads.set(head, i);
      if (tail) tails.set(tail, i);
      if (r.mode === 1 && o.kind !== 'circle') continue;
      if (o.kind === 'slider' && o.end > o.time && o.spans > 0) {
        if (legacy) chart.push([o.time, o.end, 'slider', o.ticks.length * o.spans, o.spans + 1]);
        else {
          if (chart.length + 1 + o.spans * (1 + o.ticks.length) > 250000) return;
          chart.push([o.time, o.time, 'note', 0, 0]);
          const length = (o.end - o.time) / o.spans;
          for (let j = 0; j < o.spans; j++) {
            for (const tick of o.ticks) {
              const t = o.time + length * (j + (j % 2 ? 1 - tick : tick));
              chart.push([t, t, 'tick', 0, 0]);
            }
            const t = o.time + length * (j + 1);
            chart.push([t, t, 'edge', 0, 0]);
          }
        }
      } else
        chart.push([
          r.mode === 0 && !legacy && o.kind === 'spinner' ? o.end : o.time,
          o.end,
          o.kind === 'hold' ? 'hold' : 'note',
          0,
          0,
        ]);
    }
  if ((!chart.length && r.mode !== 1) || chart.length > 250000) return;
  if (r.mode === 0 && !legacy) chart.sort((x, y) => x[0] - y[0]);
  for (const e of a.events) {
    const h = heads.get(e),
      t = tails.get(e),
      i = h ?? t;
    const o = i == null ? undefined : map.objects[i];
    let kind: Kind = 'note',
      flags = 0;
    if (r.mode === 0) {
      if (e.spin) kind = e.spin === 'normal' ? 'spin' : 'bonus';
      else if (e.sliderPart && !e.counts)
        kind =
          e.sliderPart === 'end'
            ? 'tail'
            : e.sliderPart === 'tick' && e.bonus !== 30
              ? 'tick'
              : 'edge';
      if (o && i != null) {
        if (h != null && (o.combo || i === 0)) flags |= 1;
        if (
          (t != null || o.kind !== 'slider') &&
          (i === map.objects.length - 1 || map.objects[i + 1]?.combo)
        )
          flags |= 2;
      }
    } else if (r.mode === 1 && !e.counts) {
      if (e.drumIndex == null || map.objects[e.drumIndex]?.kind !== 'spinner') continue;
      kind = 'swell';
    } else if (r.mode === 2) {
      kind = e.catchResult?.startsWith('small_tick')
        ? 'tiny'
        : e.catchResult?.startsWith('large_tick')
          ? 'droplet'
          : e.counts
            ? 'note'
            : 'banana';
    } else if (r.mode === 3) {
      if (!e.counts) continue;
      if (o?.kind === 'hold') kind = 'hold';
    }
    events.push([e.time, kind, e.result, flags]);
  }
  const start = map.objects[0]!.time,
    end = map.objects.at(-1)!.end;
  return { mode: r.mode, legacy, hp, retries, start, end, breaks: map.breaks ?? [], chart, events };
}

export function simulatedHealth(replay: Replay, time: number) {
  const curve = replay.health;
  if (!curve || !Number.isFinite(time)) return;
  const t = Math.min(time, replay.frames.at(-1)?.[0] ?? time);
  let lo = 0,
    hi = curve.points.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (curve.points[mid]![0] <= t) lo = mid + 1;
    else hi = mid;
  }
  const node = curve.points[lo - 1];
  return node ? Math.max(0, node[1] - (t - node[0]) * node[2]) : curve.initial;
}
