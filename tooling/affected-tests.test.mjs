import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { affectedPlan, browserSpecs, specHosts } from './affected-tests.mjs';
import { distributionDigest, hostNames, hostPath, hosts } from './browser-builds.mjs';
import { launcherApps } from './catalog.mjs';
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
];
const specs = browserSpecs();

test('browser specs use only the registered preview servers', () => {
  assert.deepEqual(hostNames, ['toolbox', 'showcase']);
  assert.equal(hostPath('toolbox'), 'apps/desktop/toolbox');
  assert.equal(hostPath('showcase'), 'apps/showcase');
  assert.throws(() => hostPath('skin-studio'), /Unknown preview host/);
  for (const path of specs) {
    const source = readFileSync(path, 'utf8');
    assert.notEqual(specHosts(path, source), null, path);
    // Check HTTP previews and environment defaults. Tournament fixtures also mock WebSockets.
    for (const [, port] of source.matchAll(
      /(?:https?:\/\/(?:127\.0\.0\.1|localhost):|_PORT\s*(?:\?\?|\|\|)\s*['"]?)(\d+)\b/g,
    ))
      assert.ok(Object.values(hosts).includes(Number(port)), path + ' uses preview port ' + port);
  }
});

test('computed app URLs select Toolbox and mismatched ports force full coverage', () => {
  for (const name of [
    'collection-manager',
    'mapset-verifier',
    'skin-studio-workspace',
    'fullscreen',
  ]) {
    const spec = 'tests/' + name + '.spec.ts';
    assert.deepEqual(specHosts(spec, readFileSync(spec, 'utf8')), ['toolbox']);
  }
  assert.equal(specHosts('tests/osu-chart.spec.ts', 'const port = 4421;'), null);
});

test('affected modules use Toolbox for direct and cross-app coverage', () => {
  const scoped = affectedPlan(['modules/replay-viewer/src/Program.svelte'], specs, packages);
  assert.deepEqual(scoped.hosts, ['toolbox', 'showcase']);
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
    hosts: ['toolbox'],
  });
  assert.deepEqual(affectedPlan(['tests/foundation.spec.ts'], specs, packages).hosts, [
    'toolbox',
    'showcase',
  ]);
  assert.deepEqual(affectedPlan(['tests/themes.spec.ts'], specs, packages).hosts, ['showcase']);
  assert.deepEqual(affectedPlan(['tests/atlas-pan.spec.ts'], specs, packages).hosts, []);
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

test('screenshots open every launcher ID on Toolbox and keep showcase separate', () => {
  for (const { id } of launcherApps()) {
    const plan = capturePlan({ app: id });
    assert.equal(plan.app, id);
    assert.equal(plan.host, 'toolbox');
    assert.equal(plan.route, '#' + id);
    assert.deepEqual(capturePlan({ app: id, route: '#' + id }), plan);
  }
  assert.equal(capturePlan({ route: '#components' }).host, 'showcase');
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
      host: 'toolbox',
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
    { app: 'not-a-launcher-app' },
    { app: 'mapset-verifier', route: '#chart' },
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
