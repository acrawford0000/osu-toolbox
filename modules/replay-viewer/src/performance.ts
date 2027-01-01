import type { Beatmap, Replay, Viewer } from './model.ts';
import { analysisFor, fixedGeometry } from './review.ts';
import { catchObjects } from './catch.ts';
import { classicSlider } from './windows.ts';

import { healthInput } from './health.ts';
import { timingAt } from './drum.ts';
export type ScoreInput = NonNullable<ReturnType<typeof scoreInput>>;
// Maxima follow chart order, even if a late head was judged after its first tick.
function maximumKinds(map: Beatmap, r: Replay) {
  const kinds: number[] = [];
  if (r.mode === 2) {
    for (const obj of catchObjects(map, r) ?? []) {
      if (obj.kind !== 'banana') kinds.push(obj.kind === 'fruit' ? 0 : obj.kind === 'tiny' ? 4 : 3);
      if (kinds.length > 250000) return;
    }
  } else {
    const classic = classicSlider(r);
    for (const obj of map.objects) {
      if (obj.kind !== 'slider' || obj.end <= obj.time) kinds.push(0);
      else {
        const parts = obj.spans * (obj.ticks.length + 1);
        if (kinds.length + parts + 1 > 250000) return;
        kinds.push(classic ? 1 : 0);
        for (let i = 1; i < parts; i++) kinds.push(1);
        kinds.push(classic ? 14 : 2);
      }
    }
  }
  return kinds;
}

/** Full-chart accuracy denominator, independent of how much was recorded. */
export function accuracyMaximum(map: Beatmap, r: Replay) {
  const lazer = r.version >= 30_000_000;
  if (r.mode === 0 && !lazer) return 300 * map.objects.length;
  if (r.mode === 1) return map.objects.reduce((n, o) => n + (o.kind === 'circle' ? 300 : 0), 0);
  if (r.mode === 3) {
    const releases = lazer || !!(r.mods & (1 << 29));
    const notes = map.objects.reduce(
      (n, o) => n + (releases && o.kind === 'hold' && o.end > o.time ? 2 : 1),
      0,
    );
    return (lazer ? 305 : 300) * notes;
  }
  const kinds = maximumKinds(map, r);
  if (!kinds) return;
  if (r.mode === 2) return 300 * kinds.length;
  // A Classic slider ends with both the whole grade and a small tick.
  return kinds.reduce(
    (n, kind) => n + (kind === 1 ? 30 : kind === 2 ? 150 : kind === 14 ? 310 : 300),
    0,
  );
}

export function scoreInput(map: Beatmap, r: Replay) {
  const lazer = r.version >= 30_000_000;
  if (r.auto || !fixedGeometry(r) || (r.mods & (1 << 29) && (r.mode !== 3 || lazer))) return;
  const { events, available } = analysisFor(map, r);
  if (!available || !events.length) return;
  const notes = map.objects.length;
  const duration = Math.max(1, (map.objects.at(-1)?.end ?? 0) - (map.objects[0]?.time ?? 0));
  const difficulty =
    map.legacyStars ??
    Math.round(
      (((map.hp ?? 5) + map.cs + map.od + Math.min(16, (notes * 8000) / duration)) * 5) / 38,
    );
  const nested = lazer && (r.mode === 0 || r.mode === 2);
  const maximum = nested ? maximumKinds(map, r) : undefined;
  if (nested && !maximum) return;
  const sequence = events.map((e) => {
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
      if (e.spin) return [3, e.spin === 'bonus' ? 16 : 15, 0, 0];
      if (!lazer) {
        kind = e.sliderEnd ? 2 : e.counts ? 0 : 1;
        bonus = e.bonus ?? 0;
      } else if (e.sliderEnd) {
        kind = 14;
        bonus = e.bonus ? 1 : 0;
      } else if (!e.counts) kind = e.sliderPart === 'end' ? 2 : 1;
      if (!e.sliderPart && e.bonus) bonus = e.bonus;
    }
    if (r.mode === 1) {
      const obj = e.drumIndex === undefined ? undefined : map.objects[e.drumIndex];
      if (obj && !e.counts) {
        const kind =
          obj.kind === 'spinner'
            ? timingAt(map, obj.end)?.kiai
              ? 13
              : 12
            : (!lazer && timingAt(map, obj.time)?.kiai ? 17 : 10) + (obj.sound & 4 ? 1 : 0);
        return [e.result, kind, 0, e.bonus ?? 0];
      }
      const strong = e.strong;
      if (lazer) bonus = strong ? 350 : 0;
      else kind = timingAt(map, obj?.time ?? e.time)?.kiai ? (strong ? 8 : 7) : strong ? 6 : 0;
    }
    return [e.result, kind, e.combo === 'add' ? 1 : e.combo === 'break' ? -1 : 0, bonus];
  });
  const build = /^(\d{4})\.(\d{3,4})\./.exec(r.lazer?.client_version ?? '');
  const keyPenalty = build
    ? Number(build[1]) * 10000 + Number(build[2]) >= 20250718
    : r.date >= '2025-07-18';
  const retries = r.lazer?.mods?.find((m) => m.acronym === 'EZ')?.settings?.retries;
  const classic = r.lazer?.mods?.find((m) => m.acronym === 'CL');
  return {
    mode: r.mode,
    lazer,
    version: r.version,
    rate: r.rate,
    keyPenalty,
    easyRetries:
      typeof retries === 'number' && Number.isInteger(retries) && retries >= 0 && retries <= 10
        ? retries
        : undefined,
    classic: classic ? (classic.settings?.classic_note_lock === false ? 1 : 2) : 0,
    mods: r.mods | (r.lazer?.mods?.some((m) => m.acronym === 'DC') ? 256 : 0),
    difficulty,
    notes,
    maximum,
    judgements:
      r.mode === 3 && (lazer || r.mods & (1 << 29))
        ? notes + map.objects.filter((o) => o.kind === 'hold' && o.end > o.time).length
        : r.mode === 1 && lazer
          ? map.objects.filter((o) => o.kind === 'circle').length
          : undefined,
    events: sequence,
  };
}

type Checkpoint = {
  passed: number;
  combo: number;
  grades: number[];
  ticks: number;
  ends: number;
  smallTicks: number;
  judgedSliderParts?: [number, number];
};

export type DifficultyRequest = {
  hash: string;
  duration: number;
  settings: {
    mode: number;
    lazer: boolean;
    classicSlider: boolean;
    mods: number;
    rate: number;
  };
};

export type PerformanceRequest = {
  hash: string;
  progress: DifficultyRequest['settings'] & { samples: Checkpoint[] };
};

function chartSettings(map: Beatmap, replay: Replay) {
  if (
    map.mode !== replay.mode ||
    !fixedGeometry(replay) ||
    replay.mods & (128 | (replay.auto ? 0 : 2048) | 8192 | (1 << 29)) ||
    replay.lazer?.mods?.some(
      (m) =>
        !(replay.auto && m.acronym === 'AT') &&
        (![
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
          (m.acronym === 'CL' &&
            m.settings?.no_slider_head_accuracy === false &&
            replay.mode === 0)),
    )
  )
    return;
  return {
    mode: replay.mode,
    lazer: replay.version >= 30_000_000,
    classicSlider: replay.mode === 0 && replay.version >= 30_000_000 && classicSlider(replay),
    mods:
      (replay.mods & ~2048) |
      (replay.mods & 512 ? 64 : 0) |
      (replay.mods & 16384 ? 32 : 0) |
      (replay.lazer?.mods?.some((m) => m.acronym === 'DC') ? 256 : 0),
    rate: replay.rate,
  };
}

export function difficultyRequest(map: Beatmap, replay: Replay, duration: number) {
  const settings = chartSettings(map, replay);
  if (settings) return { hash: replay.hash, duration, settings };
}

// Only send aggregate checkpoints. Never send input frames or player identifiers.
// A chart can have 250k nested events. Sample at most 4096 prefixes once per play.
export function performanceRequest(map: Beatmap, replay: Replay) {
  if (replay.auto) return;
  const settings = chartSettings(map, replay);
  if (!settings) return;
  const { events, available } = analysisFor(map, replay);
  if (!available || !events.length) return;
  const samples: Checkpoint[] = [];
  const times: number[] = [];
  const progress = { ...settings, samples };
  // Downsample whole instants. A stride through raw events can land inside
  // a chord, crediting only some of its lanes until the next checkpoint.
  const limit = 4096;
  const instants =
    events.length <= limit
      ? events.length
      : events.reduce((n, e, i) => n + Number(e.time !== events[i + 1]?.time), 0);
  const step = Math.ceil(instants / limit);
  let instant = 0;
  const state = {
    passed: 0,
    combo: 0,
    grades: [0, 0, 0, 0, 0, 0],
    ticks: 0,
    ends: 0,
    smallTicks: 0,
  };
  const classic = classicSlider(replay);
  let combo = 0,
    judgedTicks = 0,
    judgedEnds = 0;
  for (const [index, e] of events.entries()) {
    if (e.combo === 'add') combo++;
    if (e.combo === 'break') combo = 0;
    state.combo = Math.max(state.combo, combo);
    if (e.sliderPart === 'tick') judgedTicks++;
    if (e.sliderPart === 'end') judgedEnds++;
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
    if (e.time === events[index + 1]?.time) continue;
    instant++;
    // Hold releases, tiny droplets and slider parts can reuse a difficulty prefix.
    if (!state.passed || (instant % step && index !== events.length - 1)) continue;
    samples.push({
      ...state,
      grades: [...state.grades],
      judgedSliderParts:
        progress.lazer && !classic && replay.mode === 0 ? [judgedTicks, judgedEnds] : undefined,
    });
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

// Both inspectors use the same labels. Only presentation text crosses
// the panel boundary, keeping replay frames and score curves in the viewer.
export function resultLabels(r: Replay) {
  if (r.auto) return {};
  const pp = r.lazer?.pp;
  const recordedPp =
    pp != null && Number.isFinite(pp) && pp >= 0 ? pp.toFixed(1) + ' pp' : 'No recorded PP';
  const simulated = r.simulated?.at(-1);
  return {
    playback: playbackLabel(r),
    recordedFinal:
      'Recorded final · ' +
      r.score.toLocaleString() +
      ' points · ' +
      r.combo +
      '× · ' +
      r.misses +
      ' misses' +
      (r.lazer?.passed === false ? ' · Failed' : '') +
      ' · ' +
      recordedPp,
    simulatedFinal:
      simulated === undefined
        ? undefined
        : 'Simulated · ' +
          simulated.toLocaleString() +
          ' points · ' +
          (simulated === r.score ? 'Matches recording' : 'Estimate'),
  };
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
  redraw: (r: Replay) => void,
) {
  const seen = new WeakSet<Replay>();
  let queue = Promise.resolve();
  return (map: Beatmap, replay: Replay) => {
    const calculate = viewer.performance;
    if (replay.auto || seen.has(replay)) return;
    seen.add(replay);
    queue = queue
      .then(async () => {
        if (!active(replay)) {
          seen.delete(replay);
          return;
        }
        if (viewer.healthCurve) {
          const input = healthInput(map, replay);
          if (input) {
            const health = await viewer.healthCurve(input).catch(() => undefined);
            if (!active(replay)) {
              seen.delete(replay);
              return;
            }
            if (health?.points) {
              replay.health = health;
              redraw(replay);
            }
          }
        }
        if (viewer.scoreCurve) {
          const input = scoreInput(map, replay);
          if (input) {
            const curve = await viewer.scoreCurve(input).catch(() => []);
            if (curve.length === input.events.length && active(replay)) {
              replay.simulated = curve;
              redraw(replay);
            }
          }
        }
        if (!active(replay)) {
          seen.delete(replay);
          return;
        }
        if (!calculate) return;
        const data = performanceRequest(map, replay);
        if (!data) return;
        // Loading a second comparison can supersede the native job for the
        // first track. Retry a cancellation once if the first is still visible.
        const values = await calculate(data.request).catch((error: unknown) => {
          if (!active(replay) || !/cancelled/i.test(String(error))) throw error;
          return calculate(data.request);
        });
        if (!active(replay)) {
          seen.delete(replay);
          return;
        }
        if (values.length !== data.times.length || values.some((v) => !Number.isFinite(v) || v < 0))
          return;
        replay.estimates = data.times.map((time, i) => [time, values[i]!]);
        redraw(replay);
      })
      .catch(() => {
        // Unsupported charts and cancelled jobs have no estimate.
        seen.delete(replay);
      });
  };
}
