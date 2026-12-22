import { lstatSync, readdirSync, unlinkSync, rmdirSync } from 'node:fs';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { main, git } from './work-files.mjs';

// Only disposable outputs with known names. Keep benchmarks and unknown files.
export function expired(root, cutoff) {
  const rows = [];
  const stat = (path) => lstatSync(path, { throwIfNoEntry: false });
  if (!stat(root)?.isDirectory()) return rows;
  for (const [area, pattern] of [
    ['logs', /^verify-\d+-\d+\.log$/],
    ['builds', /^[a-z-]+\.json$/],
    ['screenshots', /^[a-z-]+-[a-zA-Z0-9]{6}$/],
  ]) {
    const folder = join(root, area);
    if (!stat(folder)?.isDirectory()) continue;
    for (const name of readdirSync(folder)) {
      if (!pattern.test(name)) continue;
      const path = join(folder, name);
      const isDir = area === 'screenshots';
      const s = stat(path);
      if (!s || s.mtimeMs >= cutoff || !(isDir ? s.isDirectory() : s.isFile())) continue;
      const paths = isDir
        ? readdirSync(path)
            .filter((f) => /^[a-z0-9-]+-\d+x\d+\.png$/.test(f))
            .map((f) => join(path, f))
        : [path];
      if (isDir && paths.length !== readdirSync(path).length) continue;
      const entries = paths.map(stat);
      if (entries.every((e) => e?.isFile() && e.mtimeMs < cutoff))
        rows.push({ path, paths, isDir, bytes: entries.reduce((n, e) => n + e.size, 0) });
    }
  }
  return rows;
}
if (main(import.meta.url)) {
  const {
    values: { days, apply },
  } = parseArgs({
    options: { days: { type: 'string', default: '14' }, apply: { type: 'boolean' } },
  });
  if (!Number.isSafeInteger(Number(days)) || Number(days) < 1)
    throw Error('Use an age in whole days, at least 1.');
  const root = '.toolbox-work';
  if (git('ls-files', '--', root)) throw Error('Refusing cleanup in a tracked directory');
  const rows = expired(root, Date.now() - Number(days) * 86400000);
  console.log(
    (apply ? 'Removing ' : 'Preview only · ') +
      rows.length +
      ' entries · ' +
      rows.reduce((n, r) => n + r.bytes, 0) +
      ' bytes',
  );
  for (const row of rows) {
    console.log(row.path);
    if (apply) {
      for (const file of row.paths) unlinkSync(file);
      if (row.isDir) rmdirSync(row.path);
    }
  }
}
