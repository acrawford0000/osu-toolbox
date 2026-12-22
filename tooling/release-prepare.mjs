import { createHash } from 'node:crypto';
import { createReadStream, lstatSync } from 'node:fs';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { git, main, read } from './work-files.mjs';

const formats = {
  'windows-x64': ['-portable.zip', '-setup.exe'],
  'linux-x64': ['.deb', '.AppImage'],
  'macos-arm64': ['.zip', '.dmg'],
  'macos-x64': ['.zip', '.dmg'],
};

export function toolboxVersion(root = 'apps/desktop/toolbox') {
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
  return version;
}

export function inventory(version, platform) {
  if (platform !== 'all' && !Object.hasOwn(formats, platform))
    throw Error('Choose all or ' + Object.keys(formats).join(', '));
  return Object.entries(formats)
    .filter(([key]) => platform === 'all' || platform === key)
    .flatMap(([key, suffixes]) => suffixes.map((s) => 'osu-toolbox-' + version + '-' + key + s));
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
    values: { platform, artifacts },
  } = parseArgs({
    options: { platform: { type: 'string', default: 'all' }, artifacts: { type: 'string' } },
  });
  const version = toolboxVersion();
  const expected = inventory(version, platform);
  const dirty = git('status', '--porcelain');
  console.log(
    'Toolbox ' +
      version +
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
