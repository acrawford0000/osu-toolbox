import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { affectedPlan, browserSpecs, specHosts } from './affected-tests.mjs';
import { distributionDigest, hostNames } from './browser-builds.mjs';
import { capturePlan } from './screenshots.mjs';

const pkg = (name, directory, deps = []) => ({
  name: '@osu-toolbox/' + name,
  directory,
  requires: Object.fromEntries(deps.map((dep) => ['@osu-toolbox/' + dep, 'workspace:*'])),
});
const packages = [
  pkg('module-replay-viewer', 'modules/replay-viewer'),
  pkg('module-skin-studio', 'modules/skin-studio', ['module-replay-viewer']),
  pkg('toolbox', 'apps/desktop/toolbox', ['module-skin-studio']),
  pkg('skin-studio', 'apps/desktop/skin-studio', ['module-skin-studio']),
  pkg('replay-viewer', 'apps/desktop/replay-viewer', ['module-replay-viewer']),
];
const specs = browserSpecs();

test('preview coverage is known for current specs and includes computed ports', () => {
  for (const path of specs)
    assert.notEqual(specHosts(path, readFileSync(path, 'utf8')), null, path);
  for (const [path, expected] of [
    ['collection-manager', ['toolbox', 'collection-manager']],
    ['replay-manager', ['toolbox', 'replay-manager']],
    ['fullscreen', ['toolbox', 'replay-viewer', 'skin-studio']],
    ['playback', ['toolbox', 'score-explorer']],
    ['beatmap-auditor', ['toolbox', 'beatmap-auditor']],
    ['medal-browser', ['toolbox', 'medal-browser']],
    ['replay-preview', ['toolbox', 'replay-viewer']],
    ['skin-studio-workspace', ['skin-studio']],
  ]) {
    const spec = 'tests/' + path + '.spec.ts';
    assert.deepEqual(specHosts(spec, readFileSync(spec, 'utf8')), expected);
  }
  assert.equal(specHosts('tests/osu-chart.spec.ts', 'const port = 4424;'), null);
});

test('affected graph includes the replay viewer, Skin Studio and Toolbox consumers', () => {
  const scoped = affectedPlan(['modules/replay-viewer/src/Program.svelte'], specs, packages);
  for (const app of ['toolbox', 'replay-viewer', 'skin-studio'])
    assert.ok(scoped.hosts.includes(app));
  for (const name of [
    'replay-viewer',
    'skin-studio-workspace',
    'file-drops',
    'studio-skin-projection',
  ])
    assert.ok(scoped.specs.includes('tests/' + name + '.spec.ts'));
  assert.equal(scoped.reason, undefined);
  assert.ok(!scoped.specs.includes('tests/themes.spec.ts'));
});

test('scoped checks build only necessary hosts and unclassified changes fall back to all tests', () => {
  const narrower = affectedPlan(['tests/osu-chart.spec.ts'], specs, packages);
  assert.deepEqual(narrower, {
    specs: ['tests/osu-chart.spec.ts'],
    hosts: ['toolbox', 'chart'],
  });
  for (const change of [
    'packages/ui/src/tokens.css',
    'tooling/vite.ts',
    'pnpm-lock.yaml',
    'crates/osu-stable/src/lib.rs',
    'tests/replay-recording.ts',
    'tests/removed.spec.ts',
  ]) {
    const broad = affectedPlan([change], specs, packages);
    assert.deepEqual(broad.specs, specs);
    assert.deepEqual(broad.hosts, hostNames);
  }
});

test('future dynamically routed specs expand workspace changes to full coverage', () => {
  const spec = 'tests/a-new-feature.spec.ts';
  const read = (path) =>
    path === spec ? 'await page.goto(config.url)' : readFileSync(path, 'utf8');
  const all = [...specs, spec];
  for (const change of [spec, 'modules/replay-viewer/src/clock.ts'])
    assert.deepEqual(affectedPlan([change], all, packages, read).specs, all);
});

test('screenshot plans validate names, safe routes and deterministic viewports', () => {
  assert.deepEqual(
    capturePlan({
      app: 'toolbox',
      route: '#api',
      theme: 'dark,light',
      viewport: '800x650,1200x860',
    }),
    {
      app: 'toolbox',
      route: '#api',
      themes: ['dark', 'light'],
      viewports: [
        { width: 800, height: 650 },
        { width: 1200, height: 860 },
      ],
      ready: undefined,
    },
  );
  for (const invalid of [
    { app: '../../elsewhere' },
    { route: 'https://example.org/' },
    { theme: 'unknown' },
    { viewport: '0x0' },
  ])
    assert.throws(() => capturePlan(invalid));
});

test('missing, modified or added assets invalidate a preview distribution', (t) => {
  const root = mkdtempSync(join(tmpdir(), 'osu-preview-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const dist = join(root, 'apps', 'showcase', 'dist');
  assert.equal(distributionDigest('showcase', root), undefined);
  mkdirSync(dist, { recursive: true });
  writeFileSync(join(dist, 'index.html'), 'index');
  const initial = distributionDigest('showcase', root);
  writeFileSync(join(dist, 'asset.js'), 'one');
  const added = distributionDigest('showcase', root);
  assert.notEqual(initial, added);
  writeFileSync(join(dist, 'asset.js'), 'two');
  assert.notEqual(added, distributionDigest('showcase', root));
});
