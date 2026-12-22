import { lstatSync, mkdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { execFileSync } from 'node:child_process';

export const main = (url) => process.argv[1] && pathToFileURL(process.argv[1]).href === url;
export const read = (path) => readFileSync(path, 'utf8');
export function git(...args) {
  return execFileSync('git', args, {
    encoding: 'utf8',
    stdio: 'pipe',
    maxBuffer: 32 << 20,
  }).trimEnd();
}

export function workDir(area) {
  if (!/^[a-z-]+$/.test(area)) throw Error('Invalid output directory');
  const root = '.toolbox-work';
  const dest = join(root, area);
  for (const path of [root, dest]) {
    if (!lstatSync(path, { throwIfNoEntry: false })) mkdirSync(path, { mode: 0o700 });
    if (!lstatSync(path).isDirectory())
      throw Error('Refusing linked or invalid directory: ' + path);
  }
  return dest;
}
