import type { Beatmap, Replay, Skin } from './model.ts';

export type DrumPress = {
  time: number;
  rim: boolean;
  right: boolean;
  strong: boolean;
  key: number;
};

const drumKeys = [1, 4, 2, 8] as const;
// ppy/osu TaikoReplayFrame maps Left1, Left2, Right1 and Right2 to
// left centre, right centre, left rim and right rim respectively.
const presses = new WeakMap<Replay, DrumPress[]>();
export function drumPresses(replay: Replay) {
  const cached = presses.get(replay);
  if (cached) return cached;
  const result: DrumPress[] = [];
  let previous = 0;
  for (const [time, , , state] of replay.frames) {
    const rising = state & ~previous;
    previous = state;
    for (const [key, mask] of drumKeys.entries()) {
      if (!(rising & mask)) continue;
      const rim = key > 1;
      const right = key % 2 === 1;
      const last = result.at(-1);
      const strong = !!last && time - last.time <= 30 && rim === last.rim && right !== last.right;
      result.push({ time, rim, right, strong, key });
    }
  }
  presses.set(replay, result);
  return result;
}

export function before<T extends { time: number }>(values: readonly T[], time: number) {
  let lo = 0;
  let hi = values.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (values[mid]!.time <= time) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}

export function drumSampleNames(press: DrumPress) {
  const base = press.rim ? 'hitclap' : 'hitnormal';
  return press.strong ? [base, press.rim ? 'hitwhistle' : 'hitfinish'] : [base];
}

export function timingAt(map: Beatmap, time: number) {
  const timing = map.timing ?? [];
  return timing[Math.max(0, before(timing, time) - 1)];
}

function beatIndex(elapsed: number, step: number) {
  const n = elapsed / step;
  const nearest = Math.round(n);
  return Math.abs(n - nearest) <= 4 * Number.EPSILON * Math.abs(n) ? nearest : n;
}

// Legacy faces use the tempo at the note head. The next section may
// already be visible, and inherited scroll changes do not reset the beat.
export function drumFaceFrame(map: Beatmap, head: number, time: number, combo: number) {
  if (combo < 50) return 0;
  const point = timingAt(map, head);
  const step = (point?.beatLength ?? 1000) / (combo >= 150 ? 2 : 1);
  const anchor = point?.tempoStart ?? point?.time ?? 0;
  return step > 0 && Math.floor(beatIndex(Math.abs(time - anchor), step)) % 2 === 0 ? 1 : 0;
}

type BarSection = { time: number; anchor: number; period: number; first: number; stop: number };
const barSections = new WeakMap<NonNullable<Beatmap['timing']>, BarSection[]>();

// Index only intervals containing a measure. Dense inherited changes keep
// the old tempo phase and never exhaust the visible bar budget.
export function* drumBars(map: Beatmap, time: number) {
  const points = map.timing;
  if (!points?.length) return;
  let sections = barSections.get(points);
  if (!sections) {
    sections = [];
    for (const [i, point] of points.entries()) {
      const period = point.beatLength * (point.meter ?? 4);
      if (!(period > 0)) continue;
      const anchor = point.tempoStart ?? point.time;
      const first = Math.max(
        point.omitFirstBarLine ? 1 : 0,
        Math.ceil(beatIndex(point.time - anchor, period)),
      );
      const stop = beatIndex((points[i + 1]?.time ?? Infinity) - anchor, period);
      if (first < stop) sections.push({ time: point.time, anchor, period, first, stop });
    }
    barSections.set(points, sections);
  }
  let remaining = 32;
  for (let i = Math.max(0, before(sections, time) - 1); i < sections.length && remaining; i++) {
    const { anchor, period, first, stop } = sections[i]!;
    const next = Math.max(first, Math.ceil(beatIndex(time - anchor, period)));
    for (let j = 0; remaining; j++) {
      if (!(next + j < stop)) break;
      remaining--;
      yield anchor + (next + j) * period;
    }
  }
}

// MultiplierControlPoint uses a one-second reference beat in taiko. Unlike
// mania, each object keeps the control point at its head while it scrolls.
export function taikoVelocity(map: Beatmap, time: number) {
  const point = timingAt(map, time);
  if (!point || point.beatLength <= 0 || point.velocity <= 0) return 1;
  return (1000 * point.velocity) / point.beatLength;
}

const constantRates = new WeakMap<Beatmap, number>();
export function constantVelocity(map: Beatmap) {
  const cached = constantRates.get(map);
  if (cached !== undefined) return cached;
  const timing = map.timing ?? [];
  const end = map.objects.at(-1)?.end ?? 0;
  const durations = new Map<number, number>();
  for (const [i, point] of timing.entries()) {
    if (point.time > end) break;
    const stop = Math.min(timing[i + 1]?.time ?? end, end);
    const start = i ? point.time : 0;
    const beat = Math.round(point.beatLength * 1000) / 1000;
    durations.set(beat, (durations.get(beat) ?? 0) + Math.max(0, stop - start));
  }
  let most = -1,
    velocity = 1;
  for (const [beat, duration] of durations) {
    if (beat <= 0 || duration <= most) continue;
    most = duration;
    velocity = 1000 / beat;
  }
  constantRates.set(map, velocity);
  return velocity;
}

export function bankName(bank?: number) {
  return bank === 2 ? 'soft' : bank === 3 ? 'drum' : 'normal';
}

export function taikoWindows(od: number, fractional = false) {
  const limit = (n: number) => (fractional ? n : Math.floor(n) - 0.5);
  const great = limit(50 - 3 * od);
  const ok = limit(od <= 5 ? 120 - 8 * od : 110 - 6 * od);
  return { great, ok };
}

// Some legacy taiko skins supply their drums as ordinary bank samples. Keep
// dedicated drum overrides first, including intentional empty/muted clips.
export function drumSampleKey(skin: Skin, bank: string, sample: string) {
  const selected = bank + '-' + sample;
  const normal = 'normal-' + sample;
  const keys = [
    'taiko-' + selected,
    'taiko-' + normal,
    'taiko-' + sample,
    selected,
    normal,
    sample,
  ];
  return keys.find((key) => skin.sounds[key]) ?? keys[0]!;
}

export function drumClip(skin: Skin, bank: string, sample: string) {
  return skin.sounds[drumSampleKey(skin, bank, sample)];
}
