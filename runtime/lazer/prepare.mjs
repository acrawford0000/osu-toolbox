// Build-time only. Pins from Score Explorer d4c00c2 scripts/windows-build-inputs.json
// and scripts/package-tauri-unix.sh. npm lifecycle scripts must stay disabled.
import { execFileSync, execSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { pipeline } from 'node:stream/promises';

const nodeVersion = '26.13.1';
const realmVersion = '20.2.0';
const target = process.platform + '-' + process.arch;
const pins = {
  'win32-x64': {
    node: 'f5109dc868ec38703ad8f305e0aceece717cb60d4889873f434017af4e96cccb',
    realm: '95e8666624304adbffe80253197cf8357c5325258307e336658268a6a6319aec',
    binding: 'af30c823c4835580d3bbe5c3976c43cd1c67284d997bdfa0644135a18256ec2c',
  },
  'linux-x64': {
    node: '518674de2b621728a5e4486f5fb3b7d2900bb3cc4aa97969edaa463db99f9778',
    realm: 'e80871c908f966c6e763ce57bf4ccb978e4e86073372fcde320e63e83f526938',
  },
  'darwin-arm64': {
    node: 'aec2514ea1ceb2ba52455e9ec65986f6749a06dd759e5db2a72e6889668c9735',
    realm: '0da6dc8ee864f4c381ed89068bf51aeb181822f0ab5aa615417c884c7d5ba437',
  },
}[target];
if (!pins) throw Error('Expected Windows x64, Linux x64 or macOS arm64');
const source = import.meta.dirname;
const args = process.argv.slice(2);
if (args.length && (args.length !== 2 || args[0] !== '--stage' || !args[1]))
  throw Error('Usage: node runtime/lazer/prepare.mjs [--stage executable-directory]');
const location = args.length ? path.resolve(args[1], 'runtime/lazer') : path.join(source, 'dist');
if (fs.existsSync(location))
  throw Error(
    'Runtime destination already exists. Use a fresh staging directory or move the old runtime aside.',
  );
fs.mkdirSync(path.dirname(location), { recursive: true });
const work = fs.mkdtempSync(path.join(path.dirname(location), '.lazer-build-'));
const stage = path.join(work, 'stage');
const executable = path.join(stage, process.platform === 'win32' ? 'node.exe' : 'node');
const modules = path.join(work, 'node_modules');
const env = { ...process.env, NODE_PATH: '', NODE_OPTIONS: '', REALM_DISABLE_ANALYTICS: '1' };

async function digest(file) {
  const hash = createHash('sha256');
  for await (const chunk of fs.createReadStream(file)) hash.update(chunk);
  return hash.digest('hex');
}

async function fetchPinned(url, file, expected) {
  const response = await fetch(url, { signal: AbortSignal.timeout(180_000) });
  if (!response.ok) throw Error('Download failed for ' + url);
  await pipeline(response.body, fs.createWriteStream(file, { flags: 'wx' }));
  if ((await digest(file)) !== expected) throw Error('Digest mismatch for ' + url);
}

async function installNode() {
  const base = 'https://nodejs.org/dist/v' + nodeVersion + '/';
  const license = path.join(stage, 'NODE-LICENSE.txt');
  if (process.platform === 'win32') {
    if ((await digest(process.execPath)) === pins.node) {
      fs.copyFileSync(process.execPath, executable);
      if ((await digest(executable)) !== pins.node) throw Error('Node digest mismatch');
    } else {
      await fetchPinned(base + 'win-x64/node.exe', executable, pins.node);
    }
    await fetchPinned(
      'https://raw.githubusercontent.com/nodejs/node/v' + nodeVersion + '/LICENSE',
      license,
      '8e603aa87c70d36e497004f0dec63111511cb61b7d65ace12e10ea791599286c',
    );
  } else {
    const archive = path.join(work, 'node.tgz');
    const folder = 'node-v' + nodeVersion + '-' + target;
    await fetchPinned(base + folder + '.tar.gz', archive, pins.node);
    execFileSync('tar', ['-xzf', archive, '-C', work, folder + '/bin/node', folder + '/LICENSE']);
    fs.copyFileSync(path.join(work, folder, 'bin/node'), executable);
    fs.chmodSync(executable, 0o755);
    fs.copyFileSync(path.join(work, folder, 'LICENSE'), license);
  }
}

try {
  fs.mkdirSync(stage);
  for (const file of ['package.json', 'package-lock.json']) {
    fs.copyFileSync(path.join(source, file), path.join(work, file));
    fs.copyFileSync(path.join(source, file), path.join(stage, file));
  }
  for (const file of ['statistics.cjs', 'import-lazer.cjs'])
    fs.copyFileSync(path.join(source, file), path.join(stage, file));
  fs.copyFileSync(path.join(source, '../../licenses/GPL-3.0.txt'), path.join(stage, 'GPL-3.0.txt'));
  execSync('npm ci --ignore-scripts --no-audit --no-fund', {
    cwd: work,
    env,
    stdio: 'inherit',
    timeout: 300_000,
    windowsHide: true,
  });
  const installed = JSON.parse(fs.readFileSync(path.join(modules, 'realm/package.json'), 'utf8'));
  if (installed.version !== realmVersion) throw Error('Unexpected version of Realm');
  fs.cpSync(modules, path.join(stage, 'node_modules'), {
    recursive: true,
    filter(file) {
      const entry = path.relative(modules, file);
      return entry !== '.bin' && entry !== path.join('realm', 'prebuilds');
    },
  });
  const archive = path.join(work, 'realm.tgz');
  await fetchPinned(
    'https://static.realm.io/realm-js-prebuilds/' +
      realmVersion +
      '/realm-v' +
      realmVersion +
      '-napi-v6-' +
      target +
      '.tar.gz',
    archive,
    pins.realm,
  );
  const realm = path.join(stage, 'node_modules/realm');
  execFileSync('tar', ['-xzf', archive, '-C', realm, 'prebuilds/node/realm.node']);
  const binding = path.join(realm, 'prebuilds/node/realm.node');
  if (pins.binding && (await digest(binding)) !== pins.binding)
    throw Error('Realm binding digest mismatch');
  await fetchPinned(
    'https://raw.githubusercontent.com/realm/realm-js/v' + realmVersion + '/LICENSE',
    path.join(stage, 'REALM-LICENSE.txt'),
    '69849221bfb90053de2134ef5e6d540287b4b98062326492f1f96f5da685524b',
  );
  await installNode();
  execFileSync(
    executable,
    [
      '--no-global-search-paths',
      '-e',
      "const Realm = require('./node_modules/realm'); process.exit(typeof Realm.schemaVersion === 'function' && process.versions.node === process.argv[1] ? 0 : 1)",
      nodeVersion,
    ],
    { cwd: stage, env, timeout: 30_000, windowsHide: true, stdio: 'inherit' },
  );
  fs.renameSync(stage, location);
  console.log(
    'Prepared ' + target + ' lazer reader with Node ' + nodeVersion + ' and Realm ' + realmVersion,
  );
} finally {
  // Only this invocation's private temporary directory is removed.
  fs.rmSync(work, { recursive: true, force: true, maxRetries: 3 });
}
