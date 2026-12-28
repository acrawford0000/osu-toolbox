import { createHash } from 'node:crypto';
import { createReadStream, lstatSync } from 'node:fs';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { git, main, read } from './work-files.mjs';

const formats = {
  'windows-x64': ['-portable.zip', '-setup.exe'],
  'linux-x64': ['.deb', '.AppImage'],
  'macos-x64': ['.zip', '.dmg'],
};

const slintFormats = {
  'windows-x64': '-portable.zip',
  'linux-x64': '.tar.gz',
  'macos-x64': '.zip',
};

export function selectedHosts(host) {
  if (host === 'both') return ['tauri', 'slint'];
  if (host !== 'tauri' && host !== 'slint') throw Error('Choose --host tauri, slint or both.');
  return [host];
}

export function slintVersion(cargo) {
  const version = cargo.match(/^version = "(\d+\.\d+\.\d+)"$/m)?.[1];
  if (!version || !/^name = "toolbox-slint"$/m.test(cargo))
    throw Error('Check the toolbox-slint package name and version.');
  return version;
}

export function toolboxVersion(root = 'apps/desktop/toolbox', host = 'tauri') {
  selectedHosts(host);
  const version = JSON.parse(read(join(root, 'package.json'))).version;
  const cargo = read(join(root, 'src-tauri/Cargo.toml'));
  const tauri = JSON.parse(read(join(root, 'src-tauri/tauri.conf.json')));
  if (
    !/^\d+\.\d+\.\d+$/.test(version) ||
    cargo.match(/^version = "(.+)"$/m)?.[1] !== version ||
    (tauri.version !== undefined && tauri.version !== version) ||
    !/^name = "osu-toolbox"$/m.test(cargo) ||
    tauri.identifier !== 'dev.acrawford.osu-toolbox' ||
    !tauri.bundle.active ||
    !tauri.plugins.updater.requireSignedVersion
  )
    throw Error('Check Toolbox package version, Cargo, bundle identity and signed-version policy.');
  if (host !== 'tauri' && slintVersion(read(join(root, '../../native/Cargo.toml'))) !== version)
    throw Error('Align Tauri and Slint versions with pnpm release --bump X.Y.Z before packaging.');
  return version;
}

export function inventory(version, platform, host = 'tauri') {
  if (platform !== 'all' && !Object.hasOwn(formats, platform))
    throw Error('Choose all or ' + Object.keys(formats).join(', '));
  const targets = platform === 'all' ? Object.keys(formats) : [platform];
  return selectedHosts(host).flatMap((app) =>
    targets.flatMap((key) =>
      app === 'tauri'
        ? formats[key].map((s) => 'osu-toolbox-' + version + '-' + key + s)
        : ['osu-toolbox-slint-' + version + '-' + key + slintFormats[key]],
    ),
  );
}

export async function checkArtifacts(dir, expected) {
  const manifest = join(dir, 'SHA256SUMS.txt');
  if (!lstatSync(manifest).isFile() || lstatSync(manifest).size > 65536)
    throw Error('Invalid checksum manifest');
  const sums = new Map();
  for (const line of read(manifest).trim().split(/\r?\n/)) {
    const match = line.match(/^([a-f0-9]{64}) [ *]([^/\\]+)$/i);
    if (!match || sums.has(match[2])) throw Error('Malformed or duplicate SHA256SUMS.txt entry');
    sums.set(match[2], match[1].toLowerCase());
  }
  if (sums.size !== expected.length) throw Error('Unexpected package count in SHA256SUMS.txt');
  for (const name of expected) {
    const path = join(dir, name);
    const stat = lstatSync(path);
    if (!stat.isFile() || !stat.size) throw Error('Missing or empty package: ' + name);
    const hash = createHash('sha256');
    for await (const chunk of createReadStream(path)) hash.update(chunk);
    if (hash.digest('hex') !== sums.get(name))
      throw Error('Missing or incorrect checksum: ' + name);
  }
}

if (main(import.meta.url)) {
  const {
    values: { platform, artifacts, host },
  } = parseArgs({
    options: {
      host: { type: 'string', default: 'tauri' },
      platform: { type: 'string', default: 'all' },
      artifacts: { type: 'string' },
    },
  });
  const version = toolboxVersion(undefined, host);
  const expected = inventory(version, platform, host);
  const dirty = git('status', '--porcelain', '--untracked-files=all');
  console.log(
    'Toolbox ' +
      version +
      ' · ' +
      host +
      ' · ' +
      git('rev-parse', 'HEAD') +
      ' · ' +
      (dirty ? 'dirty, release blocked' : 'clean'),
  );
  console.log(expected.join('\n'));
  if (artifacts) {
    await checkArtifacts(artifacts, expected);
    console.log(
      'Matched ' +
        expected.length +
        ' files against SHA256SUMS.txt. Provenance and signatures require separate verification.',
    );
  } else
    console.log(
      'Source preflight only. Supply --artifacts <directory> to verify packaged checksums.',
    );
  console.log(
    'Before publishing run pnpm verify, native package checks (.github/workflows/package-toolbox.yml), and updater checks (docs/updates.md).',
  );
  if (dirty) process.exitCode = 1;
}
