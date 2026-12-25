import type { Beatmap, Replay, Viewer } from './model.ts';
import { analysisFor, fixedGeometry } from './review.ts';
import { classicSlider } from './windows.ts';

import { drumPresses, timingAt } from './drum.ts';
export type ScoreInput = NonNullable<ReturnType<typeof scoreInput>>;
export function scoreInput(map: Beatmap, r: Replay) {
  const lazer = r.version >= 30_000_000;
  if (r.auto || !fixedGeometry(r) || r.mods & (1 << 29)) return;
  const { events, available } = analysisFor(map, r);
  if (!available || !events.length) return;
  const notes = map.objects.length;
  const duration = Math.max(1, (map.objects.at(-1)?.end ?? 0) - (map.objects[0]?.time ?? 0));
  const difficulty = Math.round(
    (((map.hp ?? 5) + map.cs + map.od + Math.min(16, (notes * 8000) / duration)) * 5) / 38,
  );
  const drums = r.mode === 1 ? map.objects.filter((o) => o.kind === 'circle') : [];
  const hands = r.mode === 1 ? drumPresses(r) : [];
  let next = 0;
  const sequence = events.map((e, i) => {
    let kind = 0,
      bonus = 0;
    if (r.mode === 3 && !e.counts) kind = 9;
    if (r.mode === 2)
      kind = e.catchResult?.startsWith('small_tick')
        ? 4
        : e.catchResult?.startsWith('large_tick')
          ? 3
          : !e.counts
            ? 5
            : 0;
    if (r.mode === 0) {
      if (!lazer) {
        kind = e.sliderEnd ? 2 : e.counts ? 0 : 1;
        bonus = e.bonus ?? 0;
      } else if (!e.counts) kind = e.sliderPart === 'end' ? 2 : 1;
      if (!e.sliderPart && e.bonus) bonus = e.bonus;
    }
    if (r.mode === 1) {
      const obj = drums[i];
      while (next < hands.length && hands[next]!.time < e.time) next++;
      const strong = !!(
        obj &&
        obj.sound & 4 &&
        e.result &&
        (hands[next]?.strong || (hands[next + 1]?.strong && hands[next + 1]!.time - e.time <= 30))
      );
      if (lazer) bonus = strong ? 350 : 0;
      else kind = timingAt(map, obj?.time ?? e.time)?.kiai ? (strong ? 8 : 7) : strong ? 6 : 0;
    }
    return [e.result, kind, e.combo === 'add' ? 1 : e.combo === 'break' ? -1 : 0, bonus];
  });
  return { mode: r.mode, lazer, mods: r.mods, difficulty, notes, events: sequence };
}

type Checkpoint = {
  passed: number;
  combo: number;
  grades: number[];
  ticks: number;
  ends: number;
  smallTicks: number;
};

export type PerformanceRequest = {
  hash: string;
  progress: {
    mode: number;
    lazer: boolean;
    mods: number;
    rate: number;
    samples: Checkpoint[];
  };
};

// Only send aggregate checkpoints. Never send input frames or player identifiers.
// A chart can have 250k nested events. Sample at most 4096 prefixes once per play.
export function performanceRequest(map: Beatmap, replay: Replay) {
  if (
    replay.auto ||
    map.mode !== replay.mode ||
    !fixedGeometry(replay) ||
    replay.mods & (128 | 2048 | 8192 | (1 << 29)) ||
    replay.lazer?.mods?.some(
      (m) =>
        ![
          'NF',
          'EZ',
          'TD',
          'HD',
          'HR',
          'SD',
          'DT',
          'HT',
          'NC',
          'DC',
          'FL',
          'SO',
          'PF',
          'MR',
          'FI',
          'CL',
        ].includes(m.acronym) ||
        (m.acronym === 'CL' && m.settings?.no_slider_head_accuracy === false && replay.mode === 0),
    )
  )
    return;
  const { events, available } = analysisFor(map, replay);
  if (!available || !events.length) return;
  const samples: Checkpoint[] = [];
  const times: number[] = [];
  const progress = {
    mode: replay.mode,
    lazer: replay.version >= 30_000_000,
    mods: replay.mods,
    rate: replay.rate,
    samples,
  };
  const step = Math.ceil(events.length / 4096);
  const state = {
    passed: 0,
    combo: 0,
    grades: [0, 0, 0, 0, 0, 0],
    ticks: 0,
    ends: 0,
    smallTicks: 0,
  };
  const classic = classicSlider(replay);
  let combo = 0;
  for (const [index, e] of events.entries()) {
    if (e.combo === 'add') combo++;
    if (e.combo === 'break') combo = 0;
    state.combo = Math.max(state.combo, combo);
    if (progress.lazer && e.sliderPart && e.bonus) {
      if (e.sliderPart === 'end') {
        if (classic) state.smallTicks++;
        else state.ends++;
      } else if (e.sliderPart === 'tick' || classic) state.ticks++;
    }
    if (e.counts) {
      let grade = e.result;
      if (e.catchResult === 'small_tick_miss') grade = 4;
      if (e.catchResult === 'small_tick_hit') grade = 1;
      if (e.catchResult === 'large_tick_hit') grade = 2;
      state.grades[grade] = state.grades[grade]! + 1;
      // Catch tiny droplets and mania hold releases are nested judgements.
      if (!e.holdRelease && (e.combo !== 'keep' || replay.mode !== 2)) state.passed++;
    }
    if (!state.passed || ((index + 1) % step && index !== events.length - 1)) continue;
    if (samples.at(-1)?.passed === state.passed) {
      // rosu-pp advances once per hold. Keep the latest nested grade for
      // this prefix without moving that judgement back in time.
      if (!e.counts) continue;
      samples.pop();
      times.pop();
    }
    samples.push({ ...state, grades: [...state.grades] });
    times.push(e.time);
  }
  if (samples.length) return { request: { hash: replay.hash, progress }, times };
}

export function livePp(r: Replay, time: number) {
  const series = r.estimates;
  if (!series?.length) return;
  let low = 0;
  let high = series.length;
  while (low < high) {
    const mid = (low + high) >>> 1;
    if (series[mid]![0] <= time) low = mid + 1;
    else high = mid;
  }
  return series[low - 1]?.[1] ?? 0;
}

export function playbackLabel(replay: Replay) {
  if (replay.auto) return 'Generated Auto';
  return (replay.version >= 30_000_000 ? 'lazer' : 'stable') + ' · emulated';
}

export function estimateText(r: Replay, time: number) {
  const value = livePp(r, time);
  return value == null ? 'PP unavailable' : '≈' + value.toFixed(1) + ' pp';
}

// Serialize native work and discard removed tracks before building their
// summaries. Seeking and repainting never start a new calculation.
export function performanceQueue(
  viewer: Viewer,
  active: (r: Replay) => boolean,
  redraw: () => void,
) {
  const seen = new WeakSet<Replay>();
  let queue = Promise.resolve();
  return (map: Beatmap, replay: Replay) => {
    const calculate = viewer.performance;
    if (!calculate || replay.auto || seen.has(replay)) return;
    seen.add(replay);
    queue = queue
      .then(async () => {
        if (!active(replay)) {
          seen.delete(replay);
          return;
        }
        if (viewer.scoreCurve) {
          const input = scoreInput(map, replay);
          if (input) {
            const curve = await viewer.scoreCurve(input).catch(() => []);
            if (curve.length === input.events.length && active(replay)) {
              replay.simulated = curve;
              redraw();
            }
          }
        }
        const data = performanceRequest(map, replay);
        if (!data) return;
        const values = await calculate(data.request);
        if (values.length !== data.times.length || values.some((v) => !Number.isFinite(v) || v < 0))
          return;
        replay.estimates = data.times.map((time, i) => [time, values[i]!]);
        if (active(replay)) redraw();
      })
      .catch(() => {
        // Unsupported charts and cancelled jobs have no estimate.
        seen.delete(replay);
      });
  };
}
