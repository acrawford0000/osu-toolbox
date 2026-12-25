import test from 'node:test';
import assert from 'node:assert/strict';
import { steps, reusable } from './smart.mjs';
import { bumpFiles, validateRun, manifestDigest } from './release.mjs';
import { matrix, differences } from './ui-review.mjs';
import { fixture, compare, reference, catchCounts } from './replay-parity.mjs';
import { brief } from './task.mjs';
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
test('full verification and one-hour cache boundary', () => {
  assert.deepEqual(steps([], true), [
    ['python', 'tooling/check-agents.py'],
    ['pnpm', 'verify'],
  ]);
  const r = { key: 'a', status: 0, at: 1 };
  assert.ok(reusable(r, 'a', 2));
  assert.ok(!reusable(r, 'a', 3600001));
  assert.ok(!reusable(r, 'b', 2));
  assert.ok(!reusable({ ...r, status: 1 }, 'a', 2));
});
test('versions increase and lock edits are scoped', () => {
  const s = 'name = "foo"\nversion = "1.0.0"\nname = "osu-toolbox"\nversion = "1.0.0"';
  assert.equal(bumpFiles('1.0.0', '1.0.1', [['Cargo.lock', s]])[0][1], s.slice(0, -2) + '1"');
  assert.throws(() => bumpFiles('1.0.0', '0.9.0', []));
});
test('validate dispatch source and both remote build steps', () => {
  const job = {
    conclusion: 'success',
    steps: [{ name: 'Build and verify packages', conclusion: 'success' }],
  };
  const info = {
    workflowName: 'Package Toolbox',
    event: 'workflow_dispatch',
    headSha: 'abc',
    displayTitle: 'Package Toolbox abc',
    headBranch: 'main',
    conclusion: 'success',
    jobs: ['linux', 'macos'].map((os) => ({ ...job, name: 'package (runner, ' + os + '-x64)' })),
  };
  validateRun(info, 'abc');
  assert.throws(() => validateRun({ ...info, displayTitle: 'Package Toolbox other' }, 'abc'));
  assert.throws(() => validateRun({ ...info, jobs: [] }, 'abc'));
});
test('replacement manifest invalidates receipt', (t) => {
  const root = mkdtempSync(join(tmpdir(), 'toolbox-test-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  mkdirSync(join(root, 'packages'));
  const p = join(root, 'packages', 'SHA256SUMS.txt');
  writeFileSync(p, 'a');
  const digest = manifestDigest(root);
  writeFileSync(p, 'b');
  assert.notEqual(digest, manifestDigest(root));
});
test('compare both hosts and count changed pixels once', () => {
  assert.equal(matrix({ app: 'score-downloader' }).length, 2);
  assert.equal(differences([0, 0, 0, 0, 0, 0, 0, 0], [17, 17, 17, 0, 16, 0, 0, 0]), 50);
  assert.throws(() => differences([], []));
});
test('manifest references cannot mask header mismatches', () => {
  assert.throws(() => reference({ score: 1 }));
  assert.throws(() => reference({ times: ['1'] }));
  assert.throws(() => reference({ curve: [Infinity] }));
  const rounded = fixture(3, true);
  rounded.replay.version = 30000000;
  rounded.replay.frames.find((f) => f[0] === 1000)[0] = 1019;
  rounded.expected.counts = [0, 0, 0, 1, 0, 1];
  const diagnostic = compare(
    rounded,
    () => [500000, 1000000],
    () => ({ initial: 1, points: [] }),
  );
  assert.deepEqual(diagnostic.trace.sensitive, {
    first: { index: 0, time: 1019, reason: 'hit grade 5 to 3' },
    total: 1,
  });
  const other = fixture(3, true);
  other.expected.grades[0] = 3;
  other.expected.times[1]++;
  other.replay.combo = 1;
  other.replay.lifeGraph = [
    [1000, 0.99],
    [2010, 0.5],
  ];
  const { trace } = compare(
    other,
    () => [500000, 1000000],
    (request) => {
      assert.equal('lifeGraph' in request, false);
      return { initial: 1, points: [] };
    },
  );
  assert.deepEqual(trace.reference, { index: 0, time: 1000, reason: 'grades' });
  assert.deepEqual(trace.bound, { index: 1, time: 2010, reason: 'combo', object: 'note' });
  assert.deepEqual(trace.health, { samples: 2, within: 1, first: { time: 2010, delta: 0.5 } });
  const failed = compare(
    fixture(3, true),
    () => [500000, 1000000],
    () => {
      throw Error('HP');
    },
  );
  assert.deepEqual(failed.trace.health, { unavailable: true });
  assert.deepEqual(failed.mismatches, []);
  const sample = fixture(3, true);
  sample.expected.times[0]++;
  assert.deepEqual(compare(sample, () => [500000, 1000000]).mismatches, ['times[0] 1000 vs 1001']);
});
test('Catch slider droplets, tiny misses and bonus bananas', () => {
  assert.deepEqual(
    catchCounts(
      [
        'great',
        'large_tick_hit',
        'small_tick_hit',
        'small_tick_miss',
        'miss',
        'large_tick_miss',
        'large_bonus',
        'banana_miss',
      ].map((catchResult) => ({ catchResult })),
    ),
    [2, 1, 1, 1, 1, 0],
  );
});
test('brief requires scope and acceptance checks', () =>
  assert.throws(() => brief('project_reviewer', { goal: 'check' })));

import { inventory as storage } from './storage-audit.mjs';
test('storage audit distinguishes old, shared and unknown history owners without SQLite writes', (t) => {
  const root = mkdtempSync(join(tmpdir(), 'toolbox-storage-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  for (const [suffix, owner] of [
    ['.folders', 'shared-history'],
    ['', 'score-explorer'],
    ['.development', 'unknown'],
  ]) {
    const folder = join(root, 'dev.acrawford.osu-toolbox' + suffix, 'score-explorer-v1');
    mkdirSync(folder, { recursive: true });
    writeFileSync(join(folder, '.toolbox-profile'), 'osu-toolbox/' + owner + '/v1\n');
    writeFileSync(join(folder, 'library.sqlite'), 'deliberately invalid');
  }
  const rows = storage(root);
  assert.equal(rows.length, 3);
  assert.match(rows[0].role, /Shared/);
  assert.match(rows[1].role, /Unknown/);
  assert.match(rows[2].role, /Prior/);
});
