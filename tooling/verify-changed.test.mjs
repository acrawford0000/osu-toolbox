import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { changedFiles, plan } from './verify-changed.mjs';

const ui = ['pnpm format:check', 'pnpm check', 'pnpm build', 'pnpm test'];
const rust = ['pnpm format:check', 'pnpm check:rust'];
const agentCheck = 'python tooling/check-agents.py';

test('shared UI, feature consumers and Toolbox run against fresh builds', () => {
  for (const file of [
    'modules/replay-viewer/src/Player.svelte',
    'packages/ui/src/index.ts',
    'apps/desktop/toolbox/src/main.ts',
    'DESIGN_SYSTEM.md',
    'tests/skin-studio.spec.ts',
  ]) {
    assert.deepEqual(plan([file, 'docs/skin-studio.md']), ui, file);
  }
});

test('Rust includes reverse dependencies, and mixed or uncertain changes integrate both sides', () => {
  const shared = 'crates/osu-media/src/lib.rs';
  assert.deepEqual(plan([shared, 'crates/osu-lazer/tests/reader.rs']), rust);
  for (const file of [
    'Cargo.toml',
    'pnpm-lock.yaml',
    'apps/desktop/toolbox/src-tauri/src/lib.rs',
    'crates/score-engine/src/lib.rs',
    'crates/toolbox-storage/src/lib.rs',
    'modules/chart/src/metrics.json',
    'packages/score-bridge/src/lib.rs',
    'packages/score-queries/src/index.ts',
    'tooling/new-program.mjs',
    'unknown',
  ]) {
    assert.deepEqual(plan([file]), ['pnpm verify'], file);
  }
  assert.deepEqual(plan([shared, 'packages/ui/src/index.ts']), ['pnpm verify']);
});

test('configuration is checked once even when integration is also required', () => {
  for (const file of [
    'AGENTS.md',
    '.codex/config.toml',
    '.codex/agents/component_reviewer.toml',
    '.agents/skills/svelte-development/SKILL.md',
    'tooling/check-agents.py',
    'docs/agent-setup.md',
  ]) {
    assert.deepEqual(plan([file]), [agentCheck, 'pnpm format:check']);
    assert.deepEqual(plan([file, 'AGENTS.md', 'package.json']), [agentCheck, 'pnpm verify']);
  }
  assert.deepEqual(plan(['docs/music.md']), ['pnpm catalog', 'pnpm format:check']);
  assert.deepEqual(plan(['docs/catalog.md', 'docs/osu-chart.md']), [
    'pnpm catalog',
    'pnpm format:check',
  ]);
  assert.throws(() => plan([]), /--base/);
});

test('real git diff includes moves, staged, deleted and untracked files, and committed ranges', (t) => {
  const cwd = mkdtempSync(join(tmpdir(), 'toolbox-diff-'));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  const git = (...args) => execFileSync('git', args, { cwd, stdio: 'pipe' });
  const write = (name, data) => writeFileSync(join(cwd, name), data);
  git('init', '-q');
  write('old name.md', 'one');
  write('deleted.md', 'two');
  write('staged.md', 'three');
  git('add', '.');
  const commit = () =>
    git(
      '-c',
      'user.name=Test',
      '-c',
      'user.email=test@example.invalid',
      '-c',
      'commit.gpgsign=false',
      'commit',
      '-qm',
      'fixture',
    );
  commit();
  git('mv', 'old name.md', 'new name.md');
  rmSync(join(cwd, 'deleted.md'));
  write('staged.md', 'changed');
  git('add', 'staged.md');
  write('staged.md', 'three');
  write('untracked song.md', 'four');
  assert.deepEqual(changedFiles('HEAD', cwd).sort(), [
    'deleted.md',
    'new name.md',
    'old name.md',
    'staged.md',
    'untracked song.md',
  ]);
  git('add', '-A');
  commit();
  assert.deepEqual(changedFiles('HEAD', cwd), []);
  assert.deepEqual(changedFiles('HEAD~1', cwd).sort(), [
    'deleted.md',
    'new name.md',
    'old name.md',
    'untracked song.md',
  ]);
  assert.throws(() => changedFiles('--help', cwd));
  const script = fileURLToPath(new URL('./verify-changed.mjs', import.meta.url));
  const preview = (...args) =>
    execFileSync(process.execPath, [script, '--plan', ...args], {
      cwd,
      encoding: 'utf8',
      stdio: 'pipe',
    });
  assert.throws(() => preview(), /--base/);
  assert.equal(preview('--base', 'HEAD~1').trim(), 'pnpm format:check');
});
