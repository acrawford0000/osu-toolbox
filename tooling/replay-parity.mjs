import { parseArgs } from 'node:util';
import { spawnSync } from 'node:child_process';
import { lstatSync, openSync, fstatSync, readSync, closeSync } from 'node:fs';
import { resolve, dirname } from 'node:path';
import { main } from './work-files.mjs';
import { example } from './engine-tools.mjs';
import { effectiveReplay, review } from '../modules/replay-viewer/src/review.ts';
import { skinJudgements } from '../modules/replay-viewer/src/skin-hud.ts';
import { healthInput, simulatedHealth } from '../modules/replay-viewer/src/health.ts';
import { windows, grade } from '../modules/replay-viewer/src/windows.ts';
import { playfield } from '../modules/replay-viewer/src/playfield.ts';
import { scoreInput } from '../modules/replay-viewer/src/performance.ts';

const modes = ['standard', 'taiko', 'catch', 'mania'];
export function fixture(mode, lazer) {
  const x = mode === 3 ? 64 : 256;
  const objects = [1000, 2000].map((time) => ({
    time,
    end: time,
    x,
    y: 192,
    kind: 'circle',
    sound: 0,
    combo: false,
    path: [],
    ticks: [],
    spans: 1,
  }));
  const k = mode === 3 ? 1 : x,
    idle = mode === 3 ? 0 : x;
  const frames = [
    [0, idle, 192, 0],
    [1000, k, 192, 1],
    [1100, idle, 192, 0],
    [2010, k, 192, 1],
    [2100, idle, 192, 0],
    [3000, idle, 192, 0],
  ];
  const replay = {
    mode,
    frames,
    mods: 0,
    rate: 1,
    version: lazer ? 30000016 : 20190101,
    hash: 'a'.repeat(32),
    score: lazer || mode === 3 ? 1000000 : 600,
    combo: 2,
    misses: 0,
    accuracy: 100,
  };
  const beatmap = { mode, ar: 5, cs: 4, od: 5, hp: 5, stackLeniency: 0.7, objects };
  const grade = mode === 3 ? 5 : 3;
  const expected = {
    counts: [0, 0, 0, 0, 0, 0],
    times: [1000, mode === 2 ? 2000 : 2010],
    grades: [grade, grade],
    curve: [lazer ? (mode === 0 ? 457107 : 500000) : mode === 3 ? 500000 : 300, replay.score],
  };
  expected.counts[grade] = 2;
  return { beatmap, replay, expected };
}
function engine(bin, cmd, input) {
  const r = spawnSync(bin, [cmd], { input, maxBuffer: 96 << 20 });
  if (r.error || r.status !== 0)
    throw Error('Engine rejected ' + cmd + ' input (check size, format and chart revision).');
  return JSON.parse(r.stdout.toString());
}
export function limited(path, max) {
  const stat = lstatSync(path);
  if (!stat.isFile() || stat.size > max) throw Error('Expected a bounded regular file');
  const fd = openSync(path, 'r');
  try {
    const current = fstatSync(fd);
    if (
      !current.isFile() ||
      current.size !== stat.size ||
      current.ino !== stat.ino ||
      current.dev !== stat.dev
    )
      throw Error('File changed');
    const data = Buffer.alloc(current.size + 1);
    let n = 0;
    while (n < data.length) {
      const read = readSync(fd, data, n, data.length - n, null);
      if (!read) break;
      n += read;
    }
    if (n !== current.size) throw Error('File changed');
    return data.subarray(0, n);
  } finally {
    closeSync(fd);
  }
}
function local(root, file) {
  if (typeof file !== 'string' || !file || /[:]/.test(file)) throw Error('Invalid file');
  let path = root;
  for (const component of file.replaceAll(String.fromCharCode(92), '/').split('/')) {
    if (!component || component === '.' || component === '..') throw Error('Invalid path');
    path = resolve(path, component);
    if (lstatSync(path).isSymbolicLink()) throw Error('Invalid link');
  }
  return path;
}
export function reference(value) {
  if (
    !value ||
    typeof value !== 'object' ||
    Array.isArray(value) ||
    Object.entries(value).some(
      ([key, row]) =>
        !['times', 'curve', 'grades'].includes(key) ||
        !Array.isArray(row) ||
        !row.every(Number.isFinite),
    )
  )
    throw Error('Invalid reference');
  return value;
}
const catchGrade = {
  great: 3,
  large_tick_hit: 2,
  small_tick_hit: 1,
  small_tick_miss: 4,
  miss: 0,
  large_tick_miss: 0,
};
export function catchCounts(events) {
  const counts = [0, 0, 0, 0, 0, 0];
  for (const { catchResult } of events) {
    const index = catchGrade[catchResult];
    if (index !== undefined) counts[index]++;
  }
  return counts;
}
export function pair(bin, root, entry) {
  const bytes = limited(local(root, entry.replay), 64 << 20),
    chart = limited(local(root, entry.chart), 8 << 20);
  const size = Buffer.alloc(4);
  size.writeUInt32LE(bytes.length);
  const [beatmap, replay] = engine(bin, 'decode', Buffer.concat([size, bytes, chart]));
  return { beatmap, replay, expected: reference(entry.expected ?? {}) };
}
// A prefix can disprove the final counters, but cannot identify which earlier
// input caused the error. Only call an event exact when a reference series exists.
function tracePrefix(actual, baseline, events, judgements, mode, lazer) {
  let reference, bound;
  for (const key of ['times', 'grades', 'curve']) {
    const values = baseline[key];
    if (!values) continue;
    const n = Math.max(values.length, actual[key].length);
    for (let i = 0; i < n; i++) {
      if (actual[key][i] === values[i]) continue;
      if (!reference || i < reference.index)
        reference = { index: i, time: actual.times[i] ?? baseline.times?.[i] ?? null, reason: key };
      break;
    }
  }
  const counts = [0, 0, 0, 0, 0, 0];
  for (const [index, e] of events.entries()) {
    const entry = {
      index,
      time: e.time,
      object:
        e.catchResult ??
        e.sliderPart ??
        e.spin ??
        (e.holdRelease ? 'release' : e.counts ? 'note' : 'bonus'),
    };
    if (mode === 2) {
      const k = catchGrade[e.catchResult];
      if (k !== undefined) counts[k]++;
    } else if (e.counts) counts[e.result]++;
    const excess = baseline.counts?.findIndex((v, i) => counts[i] > v) ?? -1;
    if (excess >= 0) bound = { ...entry, reason: 'counts[' + excess + ']' };
    else if (judgements[index].combo > baseline.combo) bound = { ...entry, reason: 'combo' };
    else if (!lazer && actual.curve[index] > baseline.score) bound = { ...entry, reason: 'score' };
    if (bound) break;
  }
  return { reference, bound };
}

// A rounded input can straddle a grade boundary. Report candidates only
// after simulation. No input, event, judgement or score is ever reassigned.
function timingCandidates(beatmap, replay, events, counts, expected) {
  if (
    !expected ||
    replay.mode === 2 ||
    replay.version < 30000000 ||
    counts.every((v, i) => v === expected[i])
  )
    return;
  const w = windows(playfield(beatmap, replay), replay);
  let first,
    total = 0;
  for (const [index, e] of events.entries()) {
    const error = e.error ?? e.missedError;
    if (!e.counts || error == null || counts[e.result] <= expected[e.result]) continue;
    const scale = e.holdRelease ? 1.5 : 1;
    const d = Math.abs(error);
    // A cadence estimate can already have moved the simulated result
    // across this boundary. Ignore caps unrelated to timing.
    if (
      grade(w, d / scale) !== e.result &&
      grade(w, Math.max(0, d - 0.499999) / scale) !== e.result &&
      grade(w, (d + 0.499999) / scale) !== e.result
    )
      continue;
    for (const offset of [-0.499999, 0.499999]) {
      const adjacent = grade(w, Math.max(0, d + offset) / scale);
      if (counts[adjacent] >= expected[adjacent]) continue;
      first ??= {
        index,
        time: e.time,
        reason: (e.holdRelease ? 'release' : 'hit') + ' grade ' + e.result + ' to ' + adjacent,
      };
      total++;
      break;
    }
  }
  if (first) return { first, total };
}

export function compare({ beatmap, replay: raw, expected }, curve, health) {
  const replay = effectiveReplay(raw),
    analysis = review(beatmap, replay),
    input = scoreInput(beatmap, replay);
  if (!input || !analysis?.available) throw Error('Unsupported simulation');
  const scores = curve(input);
  const judgements = skinJudgements({ map: beatmap, replay });
  const actual = {
    score: scores.at(-1),
    combo: judgements.reduce((a, j) => Math.max(a, j.combo), 0),
    counts: input.mode === 2 ? catchCounts(analysis.events) : judgements.at(-1)?.counts,
    curve: scores,
    grades: analysis.events.map((e) => e.result),
    times: analysis.events.map((e) => e.time),
  };
  const mismatches = [];
  const h = raw.hits;
  const counts = h && [
    h.misses,
    input.mode === 1 ? 0 : h.n50,
    h.n100,
    h.n300,
    input.mode >= 2 ? h.nKatu : 0,
    input.mode === 3 ? h.nGeki : 0,
  ];
  const baseline = {
    score: raw.score,
    combo: raw.combo,
    ...(counts ? { counts } : {}),
    ...expected,
  };
  for (const [field, want] of Object.entries(baseline)) {
    const got = actual[field];
    if (!Object.hasOwn(actual, field) || want === undefined) throw Error('Invalid reference field');
    if (Array.isArray(want)) {
      if (!Array.isArray(got)) throw Error('Missing simulation series');
      const i = want.findIndex((v, n) => got[n] !== v);
      if (i >= 0 || want.length !== got.length) {
        const at = i === -1 ? want.length : i;
        mismatches.push(
          field + '[' + at + '] ' + (got[at] ?? 'missing') + ' vs ' + (want[at] ?? 'missing'),
        );
      }
    } else if (got !== want) mismatches.push(field + ' ' + got + ' vs ' + want);
  }
  const trace = tracePrefix(
    actual,
    baseline,
    analysis.events,
    judgements,
    input.mode,
    input.lazer || !!(input.mods & (1 << 29)),
  );
  if (health) {
    trace.sensitive = timingCandidates(
      beatmap,
      replay,
      analysis.events,
      actual.counts,
      baseline.counts,
    );
    try {
      const request = healthInput(beatmap, replay);
      if (request) {
        const calculated = { frames: replay.frames, health: health(request) };
        let samples = 0,
          within = 0,
          first;
        for (const [time, hp] of raw.lifeGraph ?? []) {
          if (time < raw.frames[0][0] || time > raw.frames.at(-1)[0]) continue;
          const value = simulatedHealth(calculated, time);
          if (value == null) continue;
          samples++;
          if (Math.abs(hp - value) <= 0.0100001) within++;
          else first ??= { time, delta: value - hp };
        }
        trace.health = { samples, within, first };
      } else trace.health = { unavailable: true };
    } catch {
      trace.health = { unavailable: true };
    }
  }
  return {
    trace,
    client: input.lazer ? 'lazer' : 'stable',
    mode: modes[input.mode],
    mismatches,
    events: scores.length,
    timing: !!expected.times,
  };
}
if (main(import.meta.url)) {
  const { values: o } = parseArgs({
    options: {
      trace: { type: 'boolean' },
      manifest: { type: 'string' },
      help: { type: 'boolean' },
      plan: { type: 'boolean' },
    },
  });
  if (o.help || o.plan)
    console.log(
      'pnpm replay:parity [--trace] [--manifest pairs.json] · eight synthetic mode/client references or explicit local replay/chart pairs.',
    );
  else {
    function loadManifest() {
      try {
        return JSON.parse(limited(o.manifest, 1 << 20));
      } catch {
        throw Error('Cannot read local pairs manifest');
      }
    }
    const data = o.manifest
      ? loadManifest()
      : modes.flatMap((_, i) => [fixture(i, false), fixture(i, true)]);
    if (!Array.isArray(data) || !data.length || data.length > 500)
      throw Error('Expected 1–500 pairs');
    const bin = example('replay_check');
    const stats = new Map();
    let failures = 0;
    for (const [index, entry] of data.entries()) {
      try {
        const test = o.manifest ? pair(bin, dirname(resolve(o.manifest)), entry) : entry;
        const result = compare(
          test,
          (input) => engine(bin, 'curve', JSON.stringify(input)),
          o.trace ? (input) => engine(bin, 'health', JSON.stringify(input)) : undefined,
        );
        if (o.trace) {
          const { reference, bound, health, sensitive } = result.trace;
          const show = (event) =>
            'event ' +
            (event.index + 1) +
            ' at ' +
            (event.time == null ? 'unknown time' : event.time.toFixed(2) + ' ms') +
            ' (' +
            event.reason +
            ')';
          console.log(
            '#' + (index + 1),
            result.client,
            result.mode,
            reference
              ? 'first reference mismatch ' + show(reference)
              : bound
                ? 'conflict by ' + show(bound)
                : result.mismatches.length
                  ? 'final only'
                  : 'no final discrepancy',
            sensitive
              ? '· first possible rounded input ' +
                  show(sensitive.first) +
                  ' of ' +
                  sensitive.total +
                  ' candidates'
              : '',
            health?.unavailable
              ? '· HP simulation unavailable'
              : health?.first
                ? '· first HP sample differing >1 pp at ' + health.first.time.toFixed(2) + ' ms'
                : health?.samples
                  ? '· HP within 1 pp'
                  : '· no HP reference',
          );
        }
        const key = result.client + ' ' + result.mode;
        const s = stats.get(key) ?? { total: 0, passed: 0, timing: 0 };
        stats.set(key, s);
        s.total++;
        if (result.timing) s.timing++;
        if (result.mismatches.length) {
          if (++failures <= 12)
            console.error('#' + (index + 1), key, result.mismatches.join(' · '));
        } else s.passed++;
      } catch (e) {
        if (++failures <= 12)
          console.error('#' + (index + 1), o.manifest ? 'Invalid or unsupported pair' : e.message);
      }
    }
    for (const [name, s] of stats)
      console.log(name, s.passed + '/' + s.total, 'matched · timing references', s.timing);
    console.log(
      o.manifest ? 'Explicit pairs' : 'Synthetic two-note checks only',
      data.length - failures + '/' + data.length,
    );
    if (failures) process.exitCode = 1;
  }
}
