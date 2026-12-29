// Use the same decoded map, score prefixes and held inputs as the Canvas HUD.
// Private recordings and expected rows travel by pipe and never enter test output.
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { resolve } from 'node:path';
import { before } from '../../modules/replay-viewer/src/drum.ts';
import { keys } from '../../modules/replay-viewer/src/review.ts';
import { skinJudgements } from '../../modules/replay-viewer/src/skin-hud.ts';
import { skinInput } from '../../modules/replay-viewer/src/skin-input.ts';
import { limited } from '../replay-parity.mjs';

function load(item, max) {
  const data = limited(item.path, max);
  if (createHash('sha256').update(data).digest('hex') !== item.sha256.toLowerCase())
    throw Error('Fixture changed');
  return data;
}
function block(data) {
  const size = Buffer.alloc(4);
  size.writeUInt32LE(data.length);
  return Buffer.concat([size, data]);
}
function run(example, input) {
  const exe = resolve(
    'target/debug/examples',
    example + (process.platform === 'win32' ? '.exe' : ''),
  );
  const result = spawnSync(exe, example === 'replay_check' ? ['decode'] : [], {
    input,
    maxBuffer: 96 << 20,
    windowsHide: true,
  });
  if (result.status !== 0) {
    if (example === 'hud_check') {
      const diagnostic = result.stderr
        ?.toString()
        .match(
          /^First mismatch at sample \d+\. Mismatches by accuracy, combo, input, catch meter \[\d+, \d+, \d+, \d+\]/,
        );
      if (diagnostic) console.error(diagnostic[0]);
    }
    throw Error(example + ' failed. Build both validation examples before running.');
  }
  return result.stdout;
}
function compare(c) {
  const chart = load(c.chart, 8 << 20);
  const bytes = block(load(c.replay, 64 << 20));
  const [map, replay] = JSON.parse(run('replay_check', Buffer.concat([bytes, chart])));
  const results = skinJudgements({ map, replay });
  if (!results.length) throw Error('No Canvas judgements');
  if (!Number.isSafeInteger(c.time) || c.time < 0 || c.time > 3600000)
    throw Error('Invalid fixture time');
  const sample = new Set([0, c.time]);
  function addBoundaries(entries, limit) {
    const stride = Math.max(1, Math.ceil(entries.length / limit));
    for (let i = 0; i < entries.length; i += stride) {
      const t = Math.ceil(entries[i].time);
      if (t > 0) {
        sample.add(t - 1);
        sample.add(t);
      }
    }
  }
  addBoundaries(results, replay.mode === 2 ? 2000 : 4000);
  if (replay.mode === 2) {
    const changes = [];
    let previous = 0;
    for (const [i, f] of replay.frames.entries()) {
      const mask = keys(f, replay, i);
      if (mask !== previous) changes.push({ time: f[0] });
      previous = mask;
    }
    addBoundaries(changes, 2000);
  }
  // Read backwards so a forward-only playback cursor cannot pass.
  const expected = Array.from(sample)
    .sort((a, b) => b - a)
    .map((time) => {
      const last = results[before(results, time) - 1];
      const accuracy = last?.judged
        ? (100 * (last.value / last.judged)).toFixed(2) + '%'
        : last?.combo || time < map.objects[0].time
          ? '100.00%'
          : '—';
      const row = { time, accuracy, combo: last?.combo ?? 0 };
      if (replay.mode === 2) {
        const keys = skinInput({ map, replay, time });
        const grades = [];
        let i = last?.lastGrade ?? -1;
        while (i >= 0 && grades.length < 28) {
          grades.push(results[i].result > 0);
          i = results[i - 1]?.lastGrade ?? -1;
        }
        row.catch = {
          grades: grades.reverse(),
          counts: keys.map((k) => k.count),
          active: keys.map((k) => k.active),
        };
      }
      return row;
    });
  const summary = run(
    'hud_check',
    Buffer.concat([bytes, block(chart), block(Buffer.from(JSON.stringify(expected)))]),
  );
  if (summary.toString().trim() !== expected.length + ' matched')
    throw Error('Incomplete comparison');
  console.log('Mode', replay.mode, expected.length, 'matched');
}
let index = 0;
try {
  const { cases } = JSON.parse(
    limited(process.argv[2], 1 << 20)
      .toString()
      .replace(/^\uFEFF/, ''),
  );
  if (!Array.isArray(cases) || !cases.length || cases.length > 20)
    throw Error('Expected up to 20 mode fixtures');
  for (const c of cases) {
    index++;
    try {
      compare(c);
    } catch {
      console.error('HUD check failed for fixture', index, '– check the examples and NM inputs.');
      process.exitCode = 1;
    }
  }
} catch {
  console.error('Invalid or unreadable HUD fixture manifest.');
  process.exitCode = 1;
}
