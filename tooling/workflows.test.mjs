import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, rmSync, writeFileSync, utimesSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { summarize } from './verify-summary.mjs';
import { bestUse, components, describeApp, reviewGuides } from './discovery.mjs';
import { launcherApps, validateApp, componentTags } from './catalog.mjs';
import { expired } from './cleanup.mjs';
import { inventory, checkArtifacts } from './release-prepare.mjs';
import { median, compare, replayMetrics } from './benchmark.mjs';
import { skew, summarize as beamSummary } from './beam-report.mjs';
import { gridStats, gridTargets, unlimitedStats } from './grid-metrics.mjs';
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
  assert.equal(components('skin search')[0].name, 'SearchPicker');
  assert.equal(components('music search')[0].name, 'LibrarySearch');
  assert.equal(components('stars>5')[0].name, 'RangeField');
  assert.equal(components('mod filter')[0].name, 'Checkbox');
  assert.equal(components('BeatmapStats')[0].name, 'BeatmapStats');
  assert.equal(components('searchable dropdown')[0].name, 'SearchPicker');
  assert.equal(components('clearable input')[0].name, 'Field');
  const paths = [
    'packages/ui/src/screen-history.svelte.ts',
    'packages/ui/src/components/Field.svelte',
  ];
  assert.deepEqual(svelteFiles([...paths, 'AGENTS.md', 'missing.svelte']), paths);
});

test('handoffs resolve guide aliases, shared screens and Toolbox routes', () => {
  assert.deepEqual(
    reviewGuides([
      'modules/chart/src/Program.svelte',
      'modules/chart/src/model.ts',
      'modules/score-downloader/src/model.ts',
      'modules/replay-viewer/src/ReplaySearch.svelte',
    ]),
    ['Guide: docs/osu-chart.md', 'Guide: docs/replay-viewer.md', 'Guide: docs/score-downloader.md'],
  );
  assert.match(describeApp('chart'), /tests\/osu-chart.spec.ts/);
  assert.match(describeApp('mapset-verifier'), /1420\/#mapset-verifier/);
  assert.match(describeApp('music'), /MusicBrowser.svelte .*tests\/playback.spec.ts/);
  assert.match(describeApp('global-settings'), /docs\/toolbox.md#global-settings/);
  assert.deepEqual(reviewGuides(['tests/playback.spec.ts']), ['Guide: docs/music.md']);
});

test('component lookup ignores commented examples and finds the relevant picker', () => {
  const source = [
    '<script>const sample = "<Button />";</script>',
    '<!-- <Button/> --><ButtonGroup/>',
    '<Table.Root><SearchPicker label="Player"/><SearchPicker label="Skin"/></Table.Root>',
  ].join('\n');
  const tags = componentTags(source, 'Example.svelte');
  assert.deepEqual(
    tags.map((t) => t.name),
    ['ButtonGroup', 'Table', 'SearchPicker', 'SearchPicker'],
  );
  const skin = bestUse('Example.svelte', tags, 'SearchPicker', 'skin search');
  assert.equal(skin.index, source.lastIndexOf('<SearchPicker'));
  assert.ok(
    skin.score >
      bestUse('ReplaySearch.svelte', tags.slice(0, 3), 'SearchPicker', 'skin search').score,
  );
});

test('the app catalog rejects ambiguous routes and missing guides', () => {
  const example = "{id:'chart',href:'#chart',title:'Progress'}";
  assert.throws(
    () => launcherApps('export const apps=[' + example + ',' + example + ']'),
    /unique launcher IDs/,
  );
  assert.throws(
    () => launcherApps('export const apps=[' + example.replace('#chart', '#wrong') + ']'),
    /launcher route/,
  );
  const app = launcherApps().find((a) => a.id === 'score-downloader');
  assert.throws(
    () => validateApp({ ...app, guide: 'docs/missing-guide.md' }),
    /Missing catalog target/,
  );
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
    p99: 50,
    worst: 50,
    over10Pct: 100 / 3,
    stalls: 2,
  });
  assert.equal(gridStats([50, 60, 70], 0, 150).over10Pct, 0);
  assert.equal(gridStats([5, 16, 28], 0, 29).over10Pct, 100);
  assert.throws(() => gridStats([100], 0, 180), /stopped/);
  assert.deepEqual(gridTargets([1600, 10000]), [1600, 10000]);
  for (const input of [[], [1400], [2000, 2000], [null], ['2100']])
    assert.throws(() => gridTargets(input));
});

test('Unlimited measures complete samples separately from tile draws and display commits', () => {
  const run = {
    start: 0,
    end: 20,
    completed: [2, 4, 6.5, 10],
    callbacks: [1, 4, 5, 9, 10, 11, 13, 17, 20],
    times: [1000, 1002, 1004, 1006],
    ages: [5, 3, 4, 1],
    counters: { completed: 4, tiles: 16, displayed: 2, dropped: 1 },
  };
  const measured = {
    ...run,
    frames: Array.from({ length: 4 }, () => [7, 13]),
    commits: [
      [8, 1004, 4, true],
      [14, 1006, 8, true],
    ],
  };
  const grid = beamSummary([measured], 4);
  assert.equal(grid.sets, 200);
  assert.equal(grid.commitRate, 100);
  assert.equal(grid.commitAge50, 6);
  assert.equal(grid.canvasWorst, 7);
  assert.throws(() => beamSummary([{ ...measured, commits: [] }], 4), /inconsistent/);
  const stats = unlimitedStats(run, 4);
  assert.equal(stats['completed-per-s'], 200);
  assert.equal(stats['distinct-times-per-s'], 200);
  assert.equal(unlimitedStats({ ...run, times: [1, 1, 2, 3] }, 4)['distinct-times-per-s'], 150);
  assert.equal(stats['ms-per-completion'], 5);
  assert.equal(stats['ms-per-distinct-time'], 5);
  assert.equal(unlimitedStats({ ...run, times: [1, 1, 2, 3] }, 4)['ms-per-distinct-time'], 20 / 3);
  assert.equal(stats['age-p50-ms'], 3);
  assert.equal(stats['age-p95-ms'], 5);
  assert.throws(() => unlimitedStats({ ...run, ages: [1] }, 4), /inconsistent/);
  assert.equal(stats['displayed-per-s'], 100);
  assert.equal(stats['complete-p99-ms'], 10);
  assert.equal(stats['raf-during-worst-gap'], 3);
  const middle = unlimitedStats({ ...run, completed: [2, 4, 10, 16] }, 4);
  assert.equal(middle['raf-during-worst-gap'], 2);
  const leading = unlimitedStats({ ...run, completed: [9, 11, 13, 17] }, 4);
  assert.equal(leading['raf-during-worst-gap'], 3);
  assert.equal(stats['over-360-budget'], 1);
  assert.equal(stats['over-480-budget'], 2);
  assert.throws(() => unlimitedStats(run, 1), /inconsistent/);
  assert.throws(() => unlimitedStats({ ...run, counters: undefined }, 4), /inconsistent/);
  assert.throws(() => unlimitedStats({ ...run, times: [0, 1, 1, 0] }, 4), /inconsistent/);
});

test('Beam pairs commits across clock origins and clips non-overlapping edges', () => {
  const main = {
    timeOrigin: 1000,
    runs: [
      {
        trial: 1,
        target: 30,
        end: 18,
        commits: [
          [5, 50],
          [12, 58],
        ],
      },
    ],
  };
  const grid = {
    timeOrigin: 1002,
    runs: [
      {
        trial: 1,
        target: 30,
        commits: [
          [2, 39],
          [4, 51],
          [10, 55],
          [18, 71],
        ],
      },
    ],
  };
  assert.deepEqual(skew(main, grid), { n: 2, p50: 2, p95: 3, max: 3 });
  assert.throws(() => skew(main, { ...grid, timeOrigin: 5000 }), /overlapping/);
  grid.runs[0].trial = 2;
  assert.throws(() => skew(main, grid), /Unpaired/);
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
  assert.throws(() => compare(run, { ...run, environment: { host: 'toolbox-chromium' } }));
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
