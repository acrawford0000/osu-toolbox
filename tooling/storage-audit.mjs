// Metadata only. No SQLite connection, profile activation or cleanup.
import { lstatSync, readFileSync } from 'node:fs';
import { join, isAbsolute } from 'node:path';
import { main } from './work-files.mjs';

function inspect(path, folder = false) {
  const stat = lstatSync(path, { throwIfNoEntry: false });
  if (stat && (stat.isSymbolicLink() || !(folder ? stat.isDirectory() : stat.isFile())))
    throw Error('Unsafe storage entry');
  return stat;
}
export function inventory(root) {
  if (!root || !isAbsolute(root) || !inspect(root, true))
    throw Error('Choose an absolute local data directory');
  const result = [];
  for (const [label, suffix] of [
    ['Production', '.folders'],
    ['Development', '.development'],
    ['Prior Toolbox', ''],
    ['Prior Explorer', '.score-explorer'],
  ]) {
    const home = join(root, 'dev.acrawford.osu-toolbox' + suffix);
    if (!inspect(home, true)) continue;
    const prior = label.startsWith('Prior');
    const history = join(home, 'score-explorer-v1');
    if (inspect(history, true)) {
      const path = join(history, 'library.sqlite');
      const db = inspect(path);
      if (db) {
        const marker = join(history, '.toolbox-profile');
        const owner = inspect(marker)?.size === 30 ? readFileSync(marker, 'utf8') : '';
        const verified =
          owner === (prior ? 'osu-toolbox/score-explorer/v1\n' : 'osu-toolbox/shared-history/v1\n');
        result.push({
          label,
          store: 'library.sqlite',
          bytes: db.size,
          wal: inspect(path + '-wal')?.size ?? 0,
          role: !verified
            ? 'Unknown owner · preserve'
            : prior
              ? 'Prior import source · retain for recovery'
              : 'Shared history · active profile',
        });
      }
    }
    if (!prior)
      for (const file of ['beatmaps-v1.sqlite', 'player-flags-v1.sqlite']) {
        const path = join(home, file);
        const db = inspect(path);
        if (db)
          result.push({
            label,
            store: file,
            bytes: db.size,
            wal: inspect(path + '-wal')?.size ?? 0,
            role: 'Shared data · preserve',
          });
      }
  }
  return result;
}
if (main(import.meta.url)) {
  const root =
    process.argv[2] ?? (process.platform === 'win32' ? process.env.LOCALAPPDATA : undefined);
  const rows = inventory(root);
  for (const row of rows)
    console.log(
      row.label,
      row.store,
      (row.bytes / 1048576).toFixed(3) + ' MiB',
      '+ WAL ' + (row.wal / 1048576).toFixed(2) + ' MiB',
      row.role,
    );
  console.log('Metadata only. Older profiles can contain unique plays. No files changed.');
}
