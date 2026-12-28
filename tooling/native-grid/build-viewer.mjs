// The two Tauri hosts embed the same locally built Rust WASM module.
import { spawnSync } from 'node:child_process';
import { mkdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
const root = fileURLToPath(new URL('../../', import.meta.url));
const web = join(root, 'tooling/native-grid/web');
const target = resolve(process.env.CARGO_TARGET_DIR || join(root, 'target'));
function run(command, args, cwd = root, env = {}) {
  const result = spawnSync(command, args, {
    cwd,
    env: { ...process.env, CARGO_TARGET_DIR: target, ...env },
    stdio: 'inherit',
  });
  if (result.error) throw result.error;
  if (result.status !== 0) throw Error(command + ' failed');
}
const pkg = join(web, 'pkg');
const frontend = process.argv.includes('--frontend');
const pnpm = process.env.npm_execpath;
if (!pnpm) throw Error('Run via pnpm');
const compatibility = process.env.OSU_REPLAY_COMPATIBILITY === '1';
if (frontend && !compatibility && process.env.OSU_REPLAY_REUSE_BINDINGS !== '1') {
  run('cargo', [
    'build',
    '--locked',
    '--release',
    '--target',
    'wasm32-unknown-unknown',
    '--manifest-path',
    join(web, 'Cargo.toml'),
  ]);
  mkdirSync(pkg, { recursive: true });
  run(process.env.WASM_BINDGEN || 'wasm-bindgen', [
    '--target',
    'web',
    '--out-dir',
    pkg,
    join(target, 'wasm32-unknown-unknown/release/web_grid_probe.wasm'),
  ]);
}
const env = { OSU_REPLAY_WASM_DIR: compatibility ? '' : pkg };
if (frontend) {
  run(process.execPath, [pnpm, 'build'], process.cwd(), env);
} else {
  for (const app of ['toolbox', 'replay-viewer']) {
    run(
      process.execPath,
      [pnpm, 'tauri', 'build', '--no-bundle'],
      join(root, 'apps/desktop', app),
      { OSU_REPLAY_REUSE_BINDINGS: process.argv.includes('--reuse-bindings') ? '1' : '0' },
    );
  }
}
