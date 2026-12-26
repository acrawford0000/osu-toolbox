import { execFileSync, spawnSync } from 'node:child_process';
import { createHash, randomUUID } from 'node:crypto';
import {
  existsSync,
  globSync,
  lstatSync,
  realpathSync,
  readFileSync,
  readdirSync,
  renameSync,
  statSync,
  unlinkSync,
  writeFileSync,
} from 'node:fs';
import { join, resolve } from 'node:path';
import { workDir } from './work-files.mjs';

export const hosts = {
  toolbox: 4420,
  'playstyle-analyzer': 4432,
  'tournament-client': 4434,
  showcase: 4421,
  'score-explorer': 4422,
  chart: 4423,
  'beatmap-explorer': 4424,
  'replay-viewer': 4425,
  'skin-studio': 4426,
  'score-downloader': 4427,
  'collection-manager': 4428,
  'replay-manager': 4430,
  'beatmap-auditor': 4431,
  'lyric-storyboard': 4433,
  'medal-browser': 4429,
};
export const hostNames = Object.keys(hosts);
export const hostPath = (host) => (host === 'showcase' ? 'apps/showcase' : 'apps/desktop/' + host);

export function runPnpm(args, env = process.env) {
  const executable = process.env.npm_execpath;
  if (!executable) throw new Error('Run this command through the repository pnpm script.');
  const result = spawnSync(process.execPath, [executable, ...args], { stdio: 'inherit', env });
  if (result.error) throw result.error;
  if (result.status !== 0) {
    process.exitCode = result.status ?? 1;
    return false;
  }
  return true;
}

function digestFiles(paths) {
  const hash = createHash('sha256');
  for (const path of [...new Set(paths)].sort()) {
    const stat = lstatSync(path);
    // An unexpected symlink may depend on content outside the checkout.
    if (!stat.isFile()) throw new Error('Expected ordinary file: ' + path);
    hash.update(JSON.stringify([path, stat.size])).update(readFileSync(path));
  }
  return hash.digest('hex');
}

export function buildInputs() {
  const installFiles = [
    'node_modules/.modules.yaml',
    'node_modules/.package-map.json',
    'node_modules/.pnpm-workspace-state-v1.json',
    'node_modules/.pnpm/lock.yaml',
  ].filter(existsSync);
  if (!installFiles.includes('node_modules/.modules.yaml')) return undefined;
  try {
    const sources = execFileSync(
      'git',
      ['ls-files', '-z', '--cached', '--others', '--exclude-standard'],
      {
        encoding: 'utf8',
        maxBuffer: 16 << 20,
        stdio: 'pipe',
      },
    )
      .split('\0')
      .filter(
        (path) =>
          /^(?:apps\/|modules\/|packages\/|tooling\/vite\.ts$|[^/]+$)/.test(path) &&
          existsSync(path),
      );
    const envFiles = ['.', ...hostNames.map(hostPath)].flatMap((directory) =>
      readdirSync(directory)
        .filter((name) => /^\.env(?:\.|$)|^\.npmrc$/.test(name))
        .map((name) => join(directory, name)),
    );
    const env = Object.entries(process.env)
      .filter(([name]) => /^(?:VITE_|TAURI_|NODE_|PNPM_|npm_config_|BROWSERSLIST|CI$)/i.test(name))
      .sort(([a], [b]) => a.localeCompare(b));
    return createHash('sha256')
      .update(
        JSON.stringify([
          process.version,
          process.platform,
          process.arch,
          env,
          installFiles.map((file) => [file, statSync(file).ctimeMs]),
          digestFiles([...sources, ...installFiles, ...envFiles]),
        ]),
      )
      .digest('hex');
  } catch {
    return undefined;
  }
}

export function distributionDigest(host, root = '.') {
  const directory = join(root, hostPath(host), 'dist');
  if (!existsSync(join(directory, 'index.html'))) return undefined;
  try {
    if (!lstatSync(directory).isDirectory()) return undefined;
    const entries = readdirSync(directory, { recursive: true, withFileTypes: true });
    if (entries.some((entry) => !(entry.isFile() || entry.isDirectory()))) return undefined;
    return digestFiles(
      entries.filter((entry) => entry.isFile()).map((entry) => join(entry.parentPath, entry.name)),
    );
  } catch {
    return undefined;
  }
}

function readStamp(stamps, app) {
  try {
    const file = join(stamps, app + '.json');
    if (!lstatSync(file).isFile()) return undefined;
    return JSON.parse(readFileSync(file, 'utf8'));
  } catch {
    return undefined;
  }
}

export function prepareBuilds(apps, reuse) {
  if (!apps.length) return true;
  const inputs = reuse ? buildInputs() : undefined;
  const stamps = inputs ? workDir('builds') : undefined;
  const root = realpathSync('.');
  for (const app of apps) {
    const dir = join(root, hostPath(app));
    const dist = join(dir, 'dist');
    if (
      realpathSync(dir) !== resolve(dir) ||
      (lstatSync(dist, { throwIfNoEntry: false }) && realpathSync(dist) !== resolve(dist))
    )
      throw new Error('Refusing linked preview build path: ' + dir);
  }
  const pending = apps.filter((app) => {
    const previous = stamps && readStamp(stamps, app);
    if (previous?.inputs !== inputs || !previous?.dist) return true;
    if (previous.dist !== distributionDigest(app)) return true;
    console.log('Reusing ' + app + ' browser build');
    return false;
  });
  if (!pending.length) return true;
  const filters = pending.flatMap((app) => ['--filter', '@osu-toolbox/' + app]);
  if (!runPnpm([...filters, '--fail-if-no-match', '-r', 'run', 'build'])) return false;
  if (stamps && inputs === buildInputs()) {
    for (const app of pending) {
      const dist = distributionDigest(app);
      if (!dist) continue;
      const temporary = join(stamps, randomUUID() + '.tmp');
      writeFileSync(temporary, JSON.stringify({ inputs, dist }), { flag: 'wx', mode: 0o600 });
      try {
        renameSync(temporary, join(stamps, app + '.json'));
      } finally {
        if (existsSync(temporary)) unlinkSync(temporary);
      }
    }
  }
  return true;
}
