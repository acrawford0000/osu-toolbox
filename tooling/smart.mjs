import { createHash } from 'node:crypto';
import { closeSync, existsSync, lstatSync, openSync, readFileSync, writeFileSync } from 'node:fs';
import { execFileSync, spawnSync } from 'node:child_process';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { changedFiles, plan } from './verify-changed.mjs';
import { summarize } from './verify-summary.mjs';
import { buildInputs } from './browser-builds.mjs';
import { git, main, read, workDir } from './work-files.mjs';

export function steps(files, full = false, base = 'HEAD') {
  const selected = files.length ? plan(files) : [];
  const agents = selected.includes('python tooling/check-agents.py') || full;
  const tasks = agents ? [['python', 'tooling/check-agents.py']] : [];
  if (full || selected.includes('pnpm verify')) return [...tasks, ['pnpm', 'verify']];
  for (const command of selected) {
    if (command.startsWith('python ')) continue;
    if (command === 'pnpm build') continue; // test:affected builds the relevant hosts.
    tasks.push(
      command === 'pnpm test'
        ? ['pnpm', 'test:affected', '--base', base, '--reuse']
        : command.split(' '),
    );
  }
  return tasks;
}
export function fingerprint(base, commands) {
  const state = buildInputs();
  if (!state) return null;
  const hash = createHash('sha256');
  const versions = ['rustc', 'cargo', 'python'].map((cmd) =>
    execFileSync(cmd, ['--version'], { encoding: 'utf8' }),
  );
  hash.update(
    JSON.stringify([
      process.version,
      process.platform,
      process.arch,
      process.env.npm_config_user_agent,
      versions,
      state,
      git('rev-parse', 'HEAD'),
      git('rev-parse', '--verify', '--end-of-options', base + '^{commit}'),
      commands,
      git('ls-files', '--stage', '-z'),
      Object.entries(process.env)
        .filter(([k]) => /^(RUST|CARGO|PLAYWRIGHT|OSU_|CI$|PYTHON)/i.test(k))
        .sort(),
    ]),
  );
  for (const path of git('ls-files', '--cached', '--others', '--exclude-standard', '-z')
    .split('\0')
    .filter(Boolean)
    .sort()) {
    const stat = lstatSync(path, { throwIfNoEntry: false });
    hash.update(JSON.stringify([path, stat?.size, stat?.mode]));
    if (!stat) continue;
    if (!stat.isFile()) return null;
    hash.update(readFileSync(path));
  }
  return hash.digest('hex');
}
export function reusable(record, key, now = Date.now()) {
  return !!(
    key &&
    record?.key === key &&
    record.status === 0 &&
    record.at <= now &&
    now - record.at < 3600000
  );
}
function run() {
  const { values: o } = parseArgs({
    options: {
      base: { type: 'string', default: 'HEAD' },
      full: { type: 'boolean' },
      reuse: { type: 'boolean' },
      plan: { type: 'boolean' },
      help: { type: 'boolean' },
    },
  });
  if (o.help) return console.log('pnpm verify:smart [--base HEAD~1] [--plan] [--reuse] [--full]');
  const commands = steps(changedFiles(o.base), o.full, o.base);
  if (!commands.length) {
    console.log('No changes to verify. Supply --base HEAD~1 or --full.');
    return;
  }
  console.log(commands.map((c) => c.join(' ')).join(' → '));
  if (o.plan) return;
  const full = commands.some((c) => c[1] === 'verify');
  let key = null;
  if (o.reuse && !full) {
    try {
      key = fingerprint(o.base, commands);
    } catch {
      console.warn('Fingerprint unavailable. Running fresh checks.');
    }
  }
  const folder = workDir('logs');
  const stamp = join(folder, 'smart-last.json');
  if (o.reuse && key && existsSync(stamp) && lstatSync(stamp).isFile()) {
    const last = JSON.parse(read(stamp));
    if (
      reusable(last, key) &&
      /^\.toolbox-work[\\/]logs[\\/]verify-[\d-]+\.log$/.test(last.path) &&
      existsSync(last.path) &&
      lstatSync(last.path).isFile() &&
      createHash('sha256').update(read(last.path)).digest('hex') === last.digest
    ) {
      console.log(
        'Reused successful development checks from ' +
          new Date(last.at).toISOString() +
          ' · ' +
          last.path,
      );
      return;
    }
  }
  const path = join(folder, 'verify-' + Date.now() + '-' + process.pid + '.log');
  console.log('Log', path);
  if (existsSync(stamp) && !lstatSync(stamp).isFile()) throw Error('Invalid result cache');
  writeFileSync(stamp, '{}');
  const fd = openSync(path, 'wx', 0o600);
  let status = 0;
  try {
    for (const [exe, ...args] of commands) {
      writeFileSync(fd, '$ ' + [exe, ...args].join(' ') + '\n');
      const child = spawnSync(
        exe === 'pnpm' ? process.execPath : exe,
        exe === 'pnpm' ? [process.env.npm_execpath, ...args] : args,
        { stdio: ['ignore', fd, fd] },
      );
      if (child.error) throw child.error;
      status = child.status ?? 1;
      if (status) break;
    }
  } finally {
    closeSync(fd);
  }
  const raw = read(path);
  console.log(summarize(raw, status));
  if (!status && key && fingerprint(o.base, commands) !== key)
    throw Error('Workspace changed while checks ran. Retry.');
  writeFileSync(
    stamp,
    JSON.stringify({
      key,
      path,
      status,
      at: Date.now(),
      digest: createHash('sha256').update(raw).digest('hex'),
    }),
  );
  console.log(status ? 'FAILED' : 'OK');
  process.exitCode = status;
}
if (main(import.meta.url)) run();
