import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import {
  copyFileSync,
  mkdirSync,
  mkdtempDisposableSync,
  readFileSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';

const desktop = join(import.meta.dirname, '../apps/desktop');
const cli = join(desktop, 'toolbox/node_modules/@tauri-apps/cli/tauri.js');

test('Tauri CLI signatures round-trip for all hosts and fail closed on altered inputs', (t) => {
  const tmp = mkdtempDisposableSync(join(tmpdir(), 'toolbox-update-test-'));
  t.after(() => tmp.remove());
  const configs = join(tmp.path, 'config');
  const assets = join(tmp.path, 'assets');
  mkdirSync(configs);
  mkdirSync(assets);
  const env = { ...process.env };
  for (const name of Object.keys(env)) {
    if (name.startsWith('TAURI_SIGNING_')) delete env[name];
  }
  function run(args, signer = false) {
    const { status, stderr } = spawnSync(process.execPath, args, {
      cwd: tmp.path,
      windowsHide: true,
      env,
      stdio: signer ? 'ignore' : 'pipe',
      encoding: 'utf8',
    });
    if (signer) assert.equal(status, 0, 'Tauri test signer failed');
    return { status, stderr };
  }
  const feeds = (...args) => run([join(import.meta.dirname, 'updates.mjs'), ...args]);
  let installer;
  for (const host of ['toolbox', 'score-explorer', 'chart']) {
    const binary = host === 'toolbox' ? 'osu-toolbox' : 'osu-toolbox-' + host;
    const { version } = JSON.parse(readFileSync(join(desktop, host, 'package.json')));
    const key = join(tmp.path, binary);
    installer = join(assets, binary + '-' + version + '-windows-x64-setup.exe');
    writeFileSync(installer, 'Synthetic installer bytes for ' + binary);
    writeFileSync(join(assets, binary + '.md'), 'Offline test release');
    // Disposable signer material stays in the OS temporary directory. No
    // secrets from the environment are used or printed by the signer.
    run([cli, 'signer', 'generate', '--write-keys', key, '--ci'], true);
    run(
      [cli, 'signer', 'sign', '--private-key-path', key, '--app-version', version, installer],
      true,
    );
  }
  for (const args of [
    ['configure', tmp.path, configs],
    ['prepare', configs, assets],
    ['verify', configs, assets],
  ]) {
    const result = feeds(...args);
    assert.equal(result.status, 0, result.stderr);
  }
  const feed = join(assets, 'osu-toolbox.json');
  const original = readFileSync(feed, 'utf8');
  writeFileSync(feed, original.replace('github.com', 'example.org'));
  assert.match(feeds('verify', configs, assets).stderr, /Manifest does not match/);
  writeFileSync(feed, original);
  writeFileSync(installer, 'changed');
  assert.match(feeds('verify', configs, assets).stderr, /Invalid installer signature/);
  copyFileSync(join(tmp.path, 'osu-toolbox.pub'), join(tmp.path, 'osu-toolbox-chart.pub'));
  assert.match(feeds('configure', tmp.path, configs).stderr, /separate signing keys/);
});
