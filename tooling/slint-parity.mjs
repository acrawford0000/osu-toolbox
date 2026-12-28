import { readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { resolve } from 'node:path';
import { extractEvents } from './slint-events.mts';

const [manifest, target = process.env.CARGO_TARGET_DIR ?? 'target'] = process.argv.slice(2);
if (!manifest) throw Error('Pass the private fixture manifest.');
const { mayday } = JSON.parse(readFileSync(manifest, 'utf8').replace(/^\uFEFF/, ''));
const probe = resolve(
  target,
  'release',
  process.platform === 'win32' ? 'replay-probe.exe' : 'replay-probe',
);
function validated(item) {
  const data = readFileSync(item.path);
  if (createHash('sha256').update(data).digest('hex') !== item.sha256.toLowerCase())
    throw Error('Fixture hash mismatch');
  return item.path;
}
function load(action, paths) {
  // Keep paths, player metadata and raw frame data out of diagnostics.
  try {
    return JSON.parse(
      execFileSync(probe, [action, ...paths], {
        maxBuffer: 128 * 1024 * 1024,
        stdio: ['ignore', 'pipe', 'pipe'],
      }),
    );
  } catch {
    throw Error('Unable to inspect the selected fixture');
  }
}
function near(a, b) {
  return Number.isFinite(a) && Number.isFinite(b) && Math.abs(a - b) < 1e-6;
}
for (const i of [0, 1, 2]) {
  const { replay, skin } = mayday.cells[i];
  const paths = [mayday.chart, replay, skin].map(validated);
  const reference = extractEvents(load('--events-input', paths));
  const native = load('--events-native', paths);
  const failures = reference.events.filter(({ time, result, combo, counts }, j) => {
    const [a, b, c, d] = native.events[j] ?? [];
    return (
      !near(time, a) ||
      result !== b ||
      ({ add: 1, break: -1, keep: 0 }[combo] ?? 0) !== c ||
      counts !== d
    );
  }).length;
  const audio = reference.sounds.filter(({ time, name, volume }, j) => {
    const [a, b, c] = native.sounds[j] ?? [];
    return !near(time, a) || name !== b || !near(volume, c);
  }).length;
  console.log({
    slot: i + 1,
    judgments: native.events.length,
    sounds: native.sounds.length,
    failures,
    audio,
  });
  if (
    failures ||
    audio ||
    native.events.length !== reference.events.length ||
    native.sounds.length !== reference.sounds.length ||
    !native.events.length ||
    !native.sounds.length
  )
    process.exitCode = 1;
}
