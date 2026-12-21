import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import {
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { compile } from 'svelte/compiler';

const toolbox = 'apps/desktop/toolbox';

function fixture(t) {
  const root = mkdtempSync(join(tmpdir(), 'osu-toolbox-program-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const path = (file) => join(root, file);
  const read = (file) => readFileSync(path(file), 'utf8').replaceAll('\r\n', '\n');
  const json = (file) => JSON.parse(read(file));
  function write(file, data) {
    mkdirSync(dirname(path(file)), { recursive: true });
    writeFileSync(path(file), data);
  }
  for (const file of [
    'tooling/new-program.mjs',
    'apps/showcase/package.json',
    'packages/ui/package.json',
    `${toolbox}/package.json`,
    'apps/desktop/score-explorer/src/main.ts',
    `${toolbox}/src-tauri/tauri.conf.json`,
    `${toolbox}/src-tauri/icons`,
  ]) {
    cpSync(join(import.meta.dirname, '..', file), path(file), { recursive: true });
  }
  function run(...args) {
    const result = spawnSync(process.execPath, ['tooling/new-program.mjs', ...args], {
      cwd: root,
      encoding: 'utf8',
    });
    if (result.error) throw result.error;
    return result;
  }
  return { path, read, write, json, run };
}

test('builds separate shells with one reusable module each and the shared UI bootstrap', (t) => {
  const { json, read, write, run } = fixture(t);
  const before = read(`${toolbox}/package.json`);
  const native = json(`${toolbox}/src-tauri/tauri.conf.json`);
  native.app.security.capabilities = ['toolbox-only'];
  write(`${toolbox}/src-tauri/tauri.conf.json`, JSON.stringify(native));
  write('apps/preview/package.json', '{"scripts":{"dev":"vite --port=1422"}}');
  write(
    'apps/desktop/test/src-tauri/tauri.conf.json',
    '{"build":{"devUrl":"http://localhost:1423"}}',
  );
  for (const [slug, port] of [
    ['first-tool', 1424],
    ['next-tool', 1425],
  ]) {
    const app = `apps/desktop/${slug}`;
    const feature = `modules/${slug}`;
    const result = run(slug);
    assert.equal(result.status, 0, result.stderr);
    const shell = json(`${app}/package.json`);
    const module = json(`${feature}/package.json`);
    const config = json(`${app}/src-tauri/tauri.conf.json`);
    assert.equal(shell.name, `@osu-toolbox/${slug}`);
    assert.equal(module.name, `@osu-toolbox/module-${slug}`);
    assert.equal(shell.dependencies[module.name], 'workspace:*');
    assert.equal(module.dependencies['@osu-toolbox/api-bridge'], 'workspace:*');
    assert.match(read(`${app}/src-tauri/src/main.rs`), /api_bridge::with_connection!/);
    assert.match(read(`${app}/src-tauri/Cargo.toml`), /api-bridge.workspace = true/);
    assert.equal(module.dependencies['@osu-toolbox/ui'], 'workspace:*');
    assert.equal(read(`${app}/src/main.ts`), read('apps/desktop/score-explorer/src/main.ts'));
    const standalone = read(`${app}/src/App.svelte`);
    const program = read(`${feature}/${module.exports}`);
    assert.deepEqual(compile(standalone, { filename: 'App.svelte' }).warnings, []);
    assert.deepEqual(compile(program, { filename: 'Program.svelte' }).warnings, []);
    assert.ok(standalone.includes(`import Program from '${module.name}'`));
    assert.match(standalone, /<Program \/>/);
    assert.doesNotMatch(standalone, /AppShell|backToToolbox/);
    assert.match(program, /{#if visible}\s*<AppShell\s/);
    assert.match(program, /<AppShell\b[^>]*{rail}/);
    assert.match(program, /{backToToolbox}/);
    assert.match(program, /{#snippet rail\(\)}/);
    assert.match(program, /<RailItem /);
    assert.match(program, /settings={{ current: settings,/);
    assert.match(program, /<GlobalSettings \/>/);
    assert.match(standalone, /<UpdateHost>/);
    assert.match(read(`${app}/src-tauri/src/main.rs`), /score_bridge::managed::score_sources/);
    assert.match(program, /<PageHeader /);
    assert.ok(result.stdout.includes(`Add #${slug} to the launcher titles`));
    assert.ok(result.stdout.includes(`visible={hash === '#${slug}'} backToToolbox="#tools"`));
    assert.match(shell.scripts.dev, new RegExp(`--port ${port} --strictPort`));
    assert.equal(config.build.devUrl, `http://127.0.0.1:${port}`);
    assert.equal(config.identifier, `dev.acrawford.osu-toolbox.${slug}`);
    assert.deepEqual(config.plugins.updater, {
      pubkey: '',
      endpoints: [],
      requireSignedVersion: true,
    });
    assert.deepEqual(config.app.security.capabilities, [
      {
        identifier: 'update-notifications',
        windows: ['main'],
        permissions: ['core:event:allow-listen', 'core:event:allow-unlisten'],
      },
    ]);
    assert.match(read(`${app}/src-tauri/Cargo.toml`), /layer = "desktop"/);
    assert.match(read(`${app}/src-tauri/Cargo.toml`), new RegExp(`name = "osu-toolbox-${slug}"`));
  }
  assert.equal(read(`${toolbox}/package.json`), before);
});

test('rejects traversal, reserved names and ambiguous arguments before writing', (t) => {
  const { run, path } = fixture(t);
  for (const args of [
    [],
    ['a', 'b'],
    ['../x'],
    ['..\\x'],
    ['NUL'],
    ['com1'],
    ['bad--slug'],
    ['a'.repeat(49)],
  ]) {
    const result = run(...args);
    assert.equal(result.status, 1);
    assert.match(result.stderr, /Usage/);
  }
  assert.match(run('dist').stderr, /reserved/);
  assert.ok(!existsSync(path('modules')));
});

test('refuses existing paths, package names, app IDs and crate names without partial output', (t) => {
  const { path, read, write, run } = fixture(t);
  write('modules/taken/file', 'preserve');
  write(
    'apps/desktop/other/src-tauri/tauri.conf.json',
    '{"identifier":"dev.acrawford.osu-toolbox.duplicate"}',
  );
  write('crates/example/Cargo.toml', '[package]\nname = "osu-toolbox-existing"');
  for (const slug of ['taken', 'toolbox', 'ui', 'showcase', 'duplicate', 'existing']) {
    const result = run(slug);
    assert.equal(result.status, 1, result.stdout);
    assert.match(result.stderr, /already exists/);
    if (slug !== 'toolbox') assert.ok(!existsSync(path(`apps/desktop/${slug}`)));
    if (slug !== 'taken') assert.ok(!existsSync(path(`modules/${slug}`)));
  }
  assert.equal(read('modules/taken/file'), 'preserve');
});

test('rejects redirected output directories', (t) => {
  const { path, run } = fixture(t);
  symlinkSync(path('packages'), path('modules'), 'junction');
  const result = run('redirected');
  assert.equal(result.status, 1);
  assert.match(result.stderr, /link/);
  assert.ok(!existsSync(path('packages/redirected')));
  assert.ok(!existsSync(path('apps/desktop/redirected')));
});
