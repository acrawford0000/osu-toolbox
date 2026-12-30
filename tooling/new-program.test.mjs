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

test('defaults to a Toolbox module without a desktop host, ports or native resources', (t) => {
  const { path, read, json, run } = fixture(t);
  const before = read(`${toolbox}/package.json`);
  const result = run('new-tool');
  assert.equal(result.status, 0, result.stderr);
  const module = json('modules/new-tool/package.json');
  assert.equal(module.name, '@osu-toolbox/module-new-tool');
  assert.equal(module.dependencies['@osu-toolbox/ui'], 'workspace:*');
  const program = read('modules/new-tool/' + module.exports);
  assert.deepEqual(compile(program, { filename: 'Program.svelte' }).warnings, []);
  assert.match(program, /{backToToolbox}/);
  assert.match(program, /{#if visible}/);
  assert.match(program, /<AppShell\b[^>]*{rail}/);
  assert.match(program, /<GlobalSettings \/>/);
  assert.equal(module.dependencies['@osu-toolbox/api-bridge'], 'workspace:*');
  assert.match(result.stdout, /Register #new-tool/);
  assert.match(result.stdout, /pnpm dev/);
  assert.doesNotMatch(result.stdout, /tauri dev|cargo check|on port/);
  assert.equal(existsSync(path('apps/desktop/new-tool')), false);
  assert.equal(read(`${toolbox}/package.json`), before);
  assert.match(run('new-tool').stderr, /already exists/);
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
  assert.match(run('global-settings').stderr, /reserved/);
  assert.match(run('music').stderr, /reserved/);
  assert.ok(!existsSync(path('modules')));
});

test('refuses existing paths and package names without partial output', (t) => {
  const { path, read, write, run } = fixture(t);
  write('modules/taken/file', 'preserve');
  for (const slug of ['taken', 'toolbox', 'ui', 'showcase']) {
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
