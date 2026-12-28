import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import {
  closeSync,
  copyFileSync,
  createReadStream,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  openSync,
  readFileSync,
  writeFileSync,
} from 'node:fs';
import { parseArgs } from 'node:util';
import { dirname, join, resolve } from 'node:path';
import { checkArtifacts, inventory, toolboxVersion } from './release-prepare.mjs';
import { git, workDir, main } from './work-files.mjs';

async function digest(file) {
  const hash = createHash('sha256');
  for await (const chunk of createReadStream(file)) hash.update(chunk);
  return hash.digest('hex');
}

function pe(file, machine, gui = false) {
  if (!lstatSync(file).isFile()) throw Error('Missing binary: ' + file);
  const bytes = readFileSync(file);
  const offset = bytes.readUInt32LE(60);
  if (
    bytes.toString('ascii', 0, 2) !== 'MZ' ||
    bytes.readUInt32LE(offset) !== 0x4550 ||
    (machine && bytes.readUInt16LE(offset + 4) !== machine) ||
    (gui && bytes.readUInt16LE(offset + 92) !== 2)
  )
    throw Error('Unexpected Windows binary: ' + file);
}

export async function build(host = 'tauri') {
  if (!['tauri', 'slint', 'both'].includes(host))
    throw Error('Expected --host tauri, slint or both.');
  if (process.platform !== 'win32' || process.arch !== 'x64')
    throw Error('Use a Windows x64 machine.');
  if (git('status', '--porcelain', '--untracked-files=all'))
    throw Error('Commit changes before building a local release.');
  const version = toolboxVersion(undefined, host);
  const commit = git('rev-parse', 'HEAD');
  const root = resolve(
    mkdtempSync(join(workDir('releases'), version + '-' + commit.slice(0, 8) + '-')),
  );
  const log = join(root, 'build.log');
  console.log('Building Toolbox ' + version + ' for Windows x64 · ' + log);
  const docs = git(
    'ls-files',
    '-z',
    '*LICENSE*',
    'licenses/*',
    'THIRD_PARTY_NOTICES.md',
    'third-party/i-slint-renderer-femtovg/TOOLBOX.md',
    ...[
      'score-explorer',
      'beatmap-explorer',
      'replay-viewer',
      'skin-studio',
      'performance',
      'atlas',
    ].map((name) => 'docs/' + name + '.md'),
  )
    .split('\0')
    .filter(Boolean);
  const artifacts = join(root, 'packages');
  mkdirSync(artifacts);
  const names = inventory(version, 'windows-x64', host);
  const tar = join(process.env.SystemRoot, 'System32', 'tar.exe');
  function addDocs(folder) {
    for (const file of docs) {
      const dest = join(folder, file);
      mkdirSync(dirname(dest), { recursive: true });
      copyFileSync(file, dest);
    }
  }
  async function archive(portable, zip, exe, extras = []) {
    const binary = join(portable, exe);
    pe(binary, 0x8664, true);
    execFileSync(tar, ['-a', '-cf', zip, '-C', portable, '.']);
    const entries = execFileSync(tar, ['-tf', zip], { encoding: 'utf8' })
      .split(/\r?\n/)
      .map((f) => f.replaceAll('\\', '/').replace(/^\.\//, ''));
    for (const file of [exe, 'README.txt', ...docs, ...extras])
      if (!entries.includes(file)) throw Error('Missing ZIP entry: ' + file);
    const archiveBinary = execFileSync(tar, ['-xOf', zip, './' + exe], { maxBuffer: 256 << 20 });
    if (createHash('sha256').update(archiveBinary).digest('hex') !== (await digest(binary)))
      throw Error('ZIP executable mismatch');
  }
  if (host !== 'slint') {
    const resources = Object.fromEntries(docs.map((file) => [resolve(file), file]));
    const config = join(root, 'bundle.json');
    writeFileSync(config, JSON.stringify({ bundle: { resources } }));
    const target = resolve('target');
    const binary = join(target, 'release', 'osu-toolbox.exe');
    const setup = join(
      target,
      'release',
      'bundle',
      'nsis',
      'osu! Toolbox_' + version + '_x64-setup.exe',
    );
    const previous = lstatSync(setup, { throwIfNoEntry: false });
    if (previous && !previous.isFile()) throw Error('Unexpected installer path');
    const fd = openSync(log, 'wx');
    try {
      execFileSync(
        process.execPath,
        [
          process.env.npm_execpath,
          '--filter',
          '@osu-toolbox/toolbox',
          'tauri',
          'build',
          '--ci',
          '--bundles',
          'nsis',
          '--config',
          config,
        ],
        {
          env: { ...process.env, CARGO_TARGET_DIR: target },
          stdio: ['ignore', fd, fd],
        },
      );
    } catch {
      throw Error('Tauri build failed. See ' + log);
    } finally {
      closeSync(fd);
    }
    if (previous?.mtimeMs === lstatSync(setup).mtimeMs)
      throw Error('No fresh installer was produced.');
    pe(binary, 0x8664);
    pe(setup);
    if (
      git('rev-parse', 'HEAD') !== commit ||
      git('status', '--porcelain', '--untracked-files=all')
    )
      throw Error('Checkout changed during build.');
    const portable = join(root, 'portable');
    mkdirSync(portable);
    const zip = join(artifacts, names[0]);
    copyFileSync(setup, join(artifacts, names[1]));
    copyFileSync(binary, join(portable, 'osu-toolbox.exe'));
    addDocs(portable);
    writeFileSync(
      join(portable, 'README.txt'),
      [
        'osu! Toolbox ' + version + ' · Windows x64 · local unsigned build',
        commit,
        '',
        'Extract this entire archive into a new folder and open osu-toolbox.exe.',
        'Close other Toolbox copies first. Microsoft Edge WebView2 is required.',
        'Installer and portable editions use the shared Toolbox profile in AppData.',
        'See THIRD_PARTY_NOTICES.md, the licenses and docs for details.',
      ].join('\r\n'),
    );
    await archive(portable, zip, 'osu-toolbox.exe');
  }
  if (host !== 'tauri') {
    const portable = join(root, 'slint');
    const fd = openSync(log, 'a');
    try {
      execFileSync(
        'pwsh',
        ['-NoProfile', '-File', 'tooling/slint.ps1', 'package', '-Destination', portable],
        {
          env: { ...process.env, CARGO_TARGET_DIR: resolve('target') },
          stdio: ['ignore', fd, fd],
        },
      );
    } catch {
      throw Error('Slint package or smoke check failed. See ' + log);
    } finally {
      closeSync(fd);
    }
    addDocs(portable);
    writeFileSync(
      join(portable, 'README.txt'),
      [
        'osu! Toolbox Slint preview ' + version + ' · Windows x64 · unsigned',
        commit,
        '',
        'Extract the entire folder and open toolbox-slint.exe.',
        'This preview uses separate native preferences. Some tools and skin layouts are still in development.',
        'Keep backups of your data. Account actions may affect the shared login.',
        'F9 shows performance. Start with --software if GPU initialization fails.',
        'See THIRD_PARTY_NOTICES.md and the license files.',
      ].join('\r\n'),
    );
    await archive(
      portable,
      join(artifacts, inventory(version, 'windows-x64', 'slint')[0]),
      'toolbox-slint.exe',
      ['Inter-LICENSE.txt'],
    );
  }
  if (git('rev-parse', 'HEAD') !== commit || git('status', '--porcelain', '--untracked-files=all'))
    throw Error('Checkout changed during build.');
  const lines = [];
  for (const name of names) lines.push((await digest(join(artifacts, name))) + '  ' + name);
  writeFileSync(join(artifacts, 'SHA256SUMS.txt'), lines.join('\n') + '\n');
  await checkArtifacts(artifacts, names);
  console.log('Verified Windows x64 portable executable, ZIP and package checksums.\n' + artifacts);
  return root;
}
if (main(import.meta.url)) {
  const { values } = parseArgs({ options: { host: { type: 'string', default: 'tauri' } } });
  await build(values.host);
}
