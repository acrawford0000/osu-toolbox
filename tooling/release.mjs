// Manual prerelease preparation. Never creates a tag, signs, uploads or publishes.
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { copyFileSync, lstatSync, mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { checkArtifacts, inventory, toolboxVersion } from './release-prepare.mjs';
import { git, main, read, workDir } from './work-files.mjs';

const platforms = ['windows-x64', 'linux-x64', 'macos-x64'];
const usage =
  'pnpm release [--plan] | --bump X.Y.Z | --build | --collect RUN_ID --windows <release folder> | --check <packages>';
const run = (exe, ...args) =>
  execFileSync(exe, args, {
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'inherit'],
    maxBuffer: 8 << 20,
  }).trim();
function clean() {
  if (git('status', '--porcelain', '--untracked-files=all'))
    throw Error('Commit changes before preparing a build.');
  return git('rev-parse', 'HEAD');
}
export function bumpFiles(old, next, files) {
  const nums = next.split('.').map(Number);
  if (
    !/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(next) ||
    nums.some((n) => n > 65535) ||
    !(nums.map((n, i) => n - Number(old.split('.')[i])).find((n) => n !== 0) > 0)
  )
    throw Error('Use a higher numeric X.Y.Z version.');
  const replace = (s, start) => {
    const at = s.indexOf(old, start);
    if (start < 0 || at < 0 || s.slice(start, at).includes('\n'))
      throw Error('Missing Toolbox version');
    return s.slice(0, at) + next + s.slice(at + old.length);
  };
  return files.map(([file, body]) => {
    let start;
    if (file === 'Cargo.lock') {
      const match = /^name = "osu-toolbox"\r?\nversion = "/m.exec(body);
      if (!match || !body.startsWith(old + '"', match.index + match[0].length))
        throw Error('Lock version mismatch');
      start = match.index + match[0].length;
    } else if (file.endsWith('.toml')) start = body.search(/^version = "/m);
    else if (JSON.parse(body).version === undefined) return [file, body];
    else start = body.search(/"version"\s*:\s*"/);
    return [file, replace(body, start)];
  });
}
function bump(old, next) {
  clean();
  const files = [
    'apps/desktop/toolbox/package.json',
    'apps/desktop/toolbox/src-tauri/Cargo.toml',
    'apps/desktop/toolbox/src-tauri/tauri.conf.json',
    'Cargo.lock',
  ].map((f) => [f, read(f)]);
  const updated = bumpFiles(old, next, files);
  try {
    for (const [file, body] of updated) writeFileSync(file, body);
    if (toolboxVersion() !== next) throw Error('Version check failed');
    run('cargo', 'metadata', '--offline', '--locked', '--no-deps', '--format-version', '1');
  } catch (e) {
    for (const [file, body] of files) writeFileSync(file, body);
    throw e;
  }
  console.log('Updated ' + old + ' → ' + next + '. Review, commit and push before --build.');
}
export function validateRun(info, sha) {
  if (
    info.displayTitle !== 'Package Toolbox ' + sha ||
    info.headSha !== sha ||
    info.workflowName !== 'Package Toolbox' ||
    info.headBranch !== 'main' ||
    info.event !== 'workflow_dispatch' ||
    info.conclusion !== 'success'
  )
    throw Error('Expected a successful Package Toolbox dispatch on this main commit.');
  for (const target of platforms.slice(1)) {
    const jobs = info.jobs.filter((j) => j.name.endsWith(', ' + target + ')'));
    if (
      jobs.length !== 1 ||
      jobs[0].conclusion !== 'success' ||
      !jobs[0].steps.some(
        (s) => s.name.startsWith('Build and verify ') && s.conclusion === 'success',
      )
    )
      throw Error('No verified build for ' + target);
  }
}
export async function combine(version, dirs, output) {
  const lines = [];
  for (const platform of platforms) {
    const root = dirs[platform];
    const manifest = join(
      root,
      platform === 'windows-x64'
        ? 'SHA256SUMS.txt'
        : 'osu-toolbox-' + version + '-' + platform + '.sha256',
    );
    const stat = lstatSync(manifest);
    if (!stat.isFile() || stat.size > 65536) throw Error('Invalid package manifest');
    const entries = read(manifest).trim().split(/\r?\n/);
    if (entries.length !== 2) throw Error('Expected two packages per platform');
    for (const name of inventory(version, platform)) {
      const match = entries.find(
        (line) => /^[a-f0-9]{64} [ *]/i.test(line) && line.slice(66) === name,
      );
      if (!match || !lstatSync(join(root, name)).isFile())
        throw Error('Unexpected package ' + name);
      copyFileSync(join(root, name), join(output, name), 1);
      lines.push(match.slice(0, 64).toLowerCase() + '  ' + name);
    }
  }
  writeFileSync(join(output, 'SHA256SUMS.txt'), lines.sort().join('\n') + '\n', { flag: 'wx' });
  await checkArtifacts(output, inventory(version, 'all'));
}
export function manifestDigest(win) {
  const path = join(win, 'packages', 'SHA256SUMS.txt');
  const stat = lstatSync(path);
  if (!stat.isFile() || stat.size > 65536) throw Error('Invalid Windows manifest');
  return createHash('sha256').update(readFileSync(path)).digest('hex');
}
async function collect(version, sha, id, win) {
  if (!/^\d+$/.test(id) || !win) throw Error(usage);
  const info = JSON.parse(
    run(
      'gh',
      'run',
      'view',
      id,
      '--json',
      'displayTitle,headSha,headBranch,event,workflowName,conclusion,jobs',
    ),
  );
  validateRun(info, sha);
  if (!lstatSync(join(win, 'build.json')).isFile()) throw Error('Invalid receipt');
  const receipt = JSON.parse(read(join(win, 'build.json')));
  if (
    receipt.digest !== manifestDigest(win) ||
    receipt.sha !== sha ||
    receipt.version !== version ||
    receipt.run !== id
  )
    throw Error('Windows receipt and workflow must match.');
  const root = mkdtempSync(join(workDir('releases'), 'assembled-'));
  const dirs = { 'windows-x64': join(win, 'packages') };
  for (const platform of platforms.slice(1)) {
    dirs[platform] = join(root, platform);
    run('gh', 'run', 'download', id, '--name', 'toolbox-' + platform, '--dir', dirs[platform]);
  }
  const out = join(root, 'packages');
  mkdirSync(out);
  await combine(version, dirs, out);
  if (clean() !== sha) throw Error('Checkout changed.');
  writeFileSync(
    join(root, 'release.md'),
    '# osu! Toolbox v' +
      version +
      '\n\nUnsigned manual packages for Windows, Linux and Intel macOS (x64). Verify SHA256SUMS.txt before installing.\n\nBuild ' +
      sha +
      ' · GitHub Actions run ' +
      id +
      '\n',
    { flag: 'wx' },
  );
  console.log(
    'Verified six packages · ' +
      out +
      '\nReview the release notes, checksums and updater policy before any publication.',
  );
}
async function build(version) {
  const sha = clean();
  if (process.platform !== 'win32' || process.arch !== 'x64')
    throw Error('Use Windows x64 for the local Toolbox build.');
  if (
    git('branch', '--show-current') !== 'main' ||
    git('ls-remote', 'origin', 'refs/heads/main').split(/\s/)[0] !== sha
  )
    throw Error('Push the exact main commit first.');
  const repo = run('gh', 'repo', 'view', '--json', 'nameWithOwner', '--jq', '.nameWithOwner');
  if (
    !git('remote', 'get-url', 'origin')
      .replace(/\.git$/, '')
      .endsWith('/' + repo) &&
    !git('remote', 'get-url', 'origin')
      .replace(/\.git$/, '')
      .endsWith(':' + repo)
  )
    throw Error('GitHub repository differs from origin.');
  const pnpm = (...args) =>
    execFileSync(process.execPath, [process.env.npm_execpath, ...args], { stdio: 'inherit' });
  pnpm('verify:smart', '--full');
  if (clean() !== sha || toolboxVersion() !== version)
    throw Error('Source changed during verification');
  const result = run(
    'gh',
    'workflow',
    'run',
    'package-toolbox.yml',
    '--ref',
    'main',
    '-f',
    'source=' + sha,
    '-f',
    'platform=all',
  );
  const id = /\/actions\/runs\/(\d+)/.exec(result)?.[1];
  if (!id)
    throw Error(
      'Could not identify the dispatched workflow. Inspect GitHub Actions before retrying.',
    );
  console.log('Remote run ' + id);
  const win = await (await import('./release-build.mjs')).build();
  if (clean() !== sha) throw Error('Source changed during build');
  writeFileSync(
    join(win, 'build.json'),
    JSON.stringify({ version, sha, run: id, digest: manifestDigest(win) }),
    { flag: 'wx' },
  );
  console.log('Resume with pnpm release --collect ' + id + ' --windows "' + win + '"');
  run('gh', 'run', 'watch', id, '--exit-status', '--interval', '30', '--compact');
  await collect(version, sha, id, win);
}
if (main(import.meta.url)) {
  const str = { type: 'string' },
    flag = { type: 'boolean' };
  const { values: o } = parseArgs({
    options: {
      plan: flag,
      help: flag,
      bump: str,
      build: flag,
      collect: str,
      windows: str,
      check: str,
    },
  });
  const version = toolboxVersion();
  if (o.help) console.log(usage);
  else if (
    Object.keys(o).some((k) => o[k] === '') ||
    [o.plan, o.bump, o.build, o.collect, o.check].filter(Boolean).length > 1 ||
    !!o.windows !== !!o.collect
  )
    throw Error(usage);
  else if (o.bump) bump(version, o.bump);
  else if (o.check) {
    await checkArtifacts(resolve(o.check), inventory(version, 'all'));
    console.log('Six package checksums match.');
  } else if (o.collect) await collect(version, clean(), o.collect, o.windows);
  else if (o.build) await build(version);
  else
    console.log(
      usage +
        '\nPlan only · v' +
        version +
        ' · clean pushed main → full verification → dispatch Linux and macOS → build Windows → verify checksums and prepare local notes\n' +
        inventory(version, 'all').join('\n'),
    );
}
