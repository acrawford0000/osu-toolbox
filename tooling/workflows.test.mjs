import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, rmSync, writeFileSync, utimesSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { summarize } from './verify-summary.mjs';
import { components } from './discovery.mjs';
import { expired } from './cleanup.mjs';
import { inventory, checkArtifacts } from './release-prepare.mjs';
import { median, compare, replayMetrics } from './benchmark.mjs';
import { gridStats, gridTargets } from './grid-metrics.mjs';
import { benchmarkBinary, debugEndpoint } from './grid-webview2.mjs';
import { svelteFiles } from './validate-svelte.mjs';

function temp(t) {
  const dir = mkdtempSync(join(tmpdir(), 'toolbox-tools-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  return dir;
}
test('a summary retains failure evidence even after noisy output', () => {
  const message = summarize(
    '$ cargo test\nerror[E0432]: missing type\n--> module.rs:9\n' + 'irrelevant\n'.repeat(200),
    1,
  );
  assert.match(message, /cargo test/);
  assert.match(message, /module.rs:9/);
  assert.ok(message.length < 1600);
  assert.match(
    summarize('test result: ok. 8 passed; 0 failed; 2 ignored\n  15 passed (4s)\n', 0),
    /8\/0\/2/,
  );
});
test('discovery ranks existing controls and changed Svelte modules', () => {
  assert.equal(components('searchable dropdown')[0].name, 'SearchPicker');
  assert.equal(components('clearable input')[0].name, 'Field');
  const paths = [
    'packages/ui/src/screen-history.svelte.ts',
    'packages/ui/src/components/Field.svelte',
  ];
  assert.deepEqual(svelteFiles([...paths, 'AGENTS.md', 'missing.svelte']), paths);
});
test('cleanup targets only old managed outputs', (t) => {
  const dir = temp(t);
  mkdirSync(join(dir, 'logs'));
  for (const file of ['verify-123-1.log', 'other.log', 'verify-456-1.log']) {
    const path = join(dir, 'logs', file);
    writeFileSync(path, 'log');
    if (!file.includes('456')) utimesSync(path, 1, 1);
  }
  assert.deepEqual(
    expired(dir, 5000).map((r) => r.path),
    [join(dir, 'logs', 'verify-123-1.log')],
  );
});
test('release inventory checks content, duplicate entries and unsupported platforms', async (t) => {
  const dir = temp(t);
  assert.equal(inventory('1.0.0', 'all').length, 6);
  assert.throws(() => inventory('1.0.0', 'macos-arm64'));
  assert.throws(() => inventory('1.0.0', 'bsd'));
  const file = inventory('1.0.0', 'windows-x64')[0];
  const line = 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  ' + file + '\n';
  const manifest = join(dir, 'SHA256SUMS.txt');
  writeFileSync(manifest, line);
  writeFileSync(join(dir, file), 'abc');
  await checkArtifacts(dir, [file]);
  writeFileSync(join(dir, file), 'bad');
  await assert.rejects(checkArtifacts(dir, [file]), /checksum/);
  writeFileSync(manifest, line + line);
  await assert.rejects(checkArtifacts(dir, [file]), /duplicate/);
});
test('grid timing counts missed updates, including a pause at the end', () => {
  assert.deepEqual(gridStats([10, 20, 30, 70], 0, 120), {
    rate: 4000 / 120,
    p95: 50,
    worst: 50,
    stalls: 2,
  });
  assert.throws(() => gridStats([100], 0, 180), /stopped/);
  assert.deepEqual(gridTargets([1600, 10000]), [1600, 10000]);
  for (const input of [[], [1400], [2000, 2000], [null], ['2100']])
    assert.throws(() => gridTargets(input));
});

test('WebView2 rejects older executables before starting the launcher', () => {
  assert.throws(() => benchmarkBinary(Buffer.from('old binary')), /Rebuild Toolbox/);
  assert.match(benchmarkBinary(Buffer.from('OSU_TOOLBOX_GRID_BENCHMARK_V1')), /^[a-f0-9]{64}$/);
});

test('WebView2 only connects to a local browser endpoint in the temporary profile', () => {
  const path = '/devtools/browser/1ce72ec0-6950-47de-8acc-244a7cafdfc6';
  assert.equal(debugEndpoint('49312\r\n' + path), 'ws://127.0.0.1:49312' + path);
  for (const value of ['0\n' + path, '65536\n' + path, '123@host\n' + path, '123\n//remote'])
    assert.throws(() => debugEndpoint(value));
});

test('grid comparison distinguishes linked WebView2 from an isolated browser', () => {
  const run = {
    suite: 'grid',
    environment: { host: 'toolbox-linked-webview2' },
    samples: { fps: [90] },
  };
  assert.throws(() => compare(run, { ...run, environment: { host: 'standalone-chromium' } }));
});

test('benchmark units and environment matching', () => {
  const result = replayMetrics(
    '5 frames in 50µs, 40 sliders included in 1ms\n300000 frames in 3ms, 8000 sliders included in 1s\n'.repeat(
      3,
    ),
  );
  assert.equal(median(result['5-decode-ms']), 0.05);
  assert.equal(median(result['300000-with-map-ms']), 1000);
  const run = { suite: 'replay', environment: { version: 1 }, samples: result };
  assert.throws(() => compare(run, { ...run, suite: 'atlas' }));
  assert.throws(() => compare(run, { ...run, environment: { version: 2 } }));
  assert.match(compare(run, run)[0], /0\.0%/);
});
