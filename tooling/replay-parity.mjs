import { parseArgs } from 'node:util';
import { spawnSync } from 'node:child_process';
import { lstatSync, openSync, fstatSync, readSync, closeSync } from 'node:fs';
import { resolve, dirname } from 'node:path';
import { main } from './work-files.mjs';
import { example } from './engine-tools.mjs';
import { effectiveReplay, review } from '../modules/replay-viewer/src/review.ts';
import { skinJudgements } from '../modules/replay-viewer/src/skin-hud.ts';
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
function limited(path, max) {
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
export function catchCounts(events) {
  const counts = [0, 0, 0, 0, 0, 0];
  for (const { catchResult } of events) {
    const index = {
      great: 3,
      large_tick_hit: 2,
      small_tick_hit: 1,
      small_tick_miss: 4,
      miss: 0,
      large_tick_miss: 0,
    }[catchResult];
    if (index !== undefined) counts[index]++;
  }
  return counts;
}
function pair(bin, root, entry) {
  const bytes = limited(local(root, entry.replay), 64 << 20),
    chart = limited(local(root, entry.chart), 8 << 20);
  const size = Buffer.alloc(4);
  size.writeUInt32LE(bytes.length);
  const [beatmap, replay] = engine(bin, 'decode', Buffer.concat([size, bytes, chart]));
  return { beatmap, replay, expected: reference(entry.expected ?? {}) };
}
export function compare({ beatmap, replay: raw, expected }, curve) {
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
  return {
    client: input.lazer ? 'lazer' : 'stable',
    mode: modes[input.mode],
    mismatches,
    events: scores.length,
    timing: !!expected.times,
  };
}
if (main(import.meta.url)) {
  const { values: o } = parseArgs({
    options: { manifest: { type: 'string' }, help: { type: 'boolean' }, plan: { type: 'boolean' } },
  });
  if (o.help || o.plan)
    console.log(
      'pnpm replay:parity [--manifest pairs.json] · eight synthetic mode/client references or explicit local replay/chart pairs.',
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
        const result = compare(test, (input) => engine(bin, 'curve', JSON.stringify(input)));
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
