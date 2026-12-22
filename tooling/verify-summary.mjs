import { openSync, closeSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { join } from 'node:path';
import { stripVTControlCharacters, parseArgs } from 'node:util';
import { main, read, workDir } from './work-files.mjs';

export function summarize(raw, status) {
  const log = stripVTControlCharacters(raw).replaceAll('\r', '');
  const lines = log.split('\n');
  const results = lines
    .filter((l) =>
      /^(Validated \d+ agents|All matched files|UI reuse check|svelte-check found|Checked \d+ packages|\s*\d+ (passed|failed|skipped|flaky)($| \())/.test(
        l,
      ),
    )
    .map((l) => l.trim());
  const nodes = [...log.matchAll(/^ℹ pass (\d+)/gm)];
  if (nodes.length) results.push('Node passed ' + nodes.reduce((n, m) => n + Number(m[1]), 0));
  const rust = [
    ...log.matchAll(/^test result: (?:ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored/gm),
  ];
  if (rust.length)
    results.push(
      'Rust passed/failed/ignored ' +
        [1, 2, 3].map((i) => rust.reduce((n, m) => n + Number(m[i]), 0)).join('/'),
    );
  const warnings = lines.filter((l) =>
    /^\s*(warning[:[]|WARN\b|.*\[warn\])|chunk.*larger than/i.test(l),
  );
  if (warnings.length) results.push(warnings.length + ' warning lines (see log)');
  const failure = lines.findIndex((l) =>
    /^\s*(?:error(?:\[|\s|:)|fatal:|✖|×|FAIL\b|failed\b|\d+\) .* › |[^\s]+:\d+:\d+\s+-\s+error|thread .*panicked|\[warn\].*code style issues)/i.test(
      l,
    ),
  );
  if (status || (status === undefined && failure >= 0)) {
    const start = failure < 0 ? Math.max(0, lines.length - 10) : failure;
    const command = lines.slice(0, start).findLast((l) => l.startsWith('$ '));
    results.push(
      [command, ...lines.slice(Math.max(0, start - 1), start + 10)]
        .filter(Boolean)
        .join('\n')
        .slice(0, 1500),
    );
  }
  return results.join('\n') || 'No recognized test counts. Inspect the log.';
}

if (main(import.meta.url)) {
  const {
    values: { log, changed, base },
  } = parseArgs({
    options: { log: { type: 'string' }, changed: { type: 'boolean' }, base: { type: 'string' } },
  });
  if (log) {
    if (changed || base) throw Error('Choose a saved log or a new run');
    console.log('Saved log (exit status unknown)\n' + summarize(read(log)));
  } else {
    const path = join(workDir('logs'), 'verify-' + Date.now() + '-' + process.pid + '.log');
    const fd = openSync(path, 'wx', 0o600);
    const start = performance.now();
    const args = [changed || base ? 'verify:changed' : 'verify', ...(base ? ['--base', base] : [])];
    console.log('pnpm ' + args.join(' ') + ' → ' + path);
    const child = spawnSync(process.execPath, [process.env.npm_execpath, ...args], {
      stdio: ['ignore', fd, fd],
    });
    closeSync(fd);
    if (child.error) throw child.error;
    process.exitCode = child.status ?? 1;
    console.log(summarize(read(path), process.exitCode));
    console.log(
      (process.exitCode ? 'FAILED' : 'OK') +
        ' · ' +
        ((performance.now() - start) / 1000).toFixed(1) +
        's',
    );
  }
}
