import { spawnSync } from 'node:child_process';
import { lstatSync } from 'node:fs';
import { parseArgs } from 'node:util';
import { changedFiles } from './verify-changed.mjs';
import { git, main } from './work-files.mjs';

export function svelteFiles(paths) {
  return paths.filter(
    (path) =>
      /\.svelte(?:\.[jt]s)?$/.test(path) && lstatSync(path, { throwIfNoEntry: false })?.isFile(),
  );
}
if (main(import.meta.url)) {
  const { positionals, values } = parseArgs({
    allowPositionals: true,
    options: { base: { type: 'string' }, plan: { type: 'boolean' }, details: { type: 'boolean' } },
  });
  const files = svelteFiles(changedFiles(values.base));
  if (positionals.length) {
    if (values.base) throw Error('Use explicit files or --base');
    const allowed = new Set(
      git('ls-files', '-z', '--cached', '--others', '--exclude-standard').split('\0'),
    );
    const explicit = svelteFiles([...new Set(positionals)]);
    if (explicit.length !== new Set(positionals).size || explicit.some((f) => !allowed.has(f)))
      throw Error('Specify existing repository Svelte files with forward slashes');
    files.splice(0, files.length, ...explicit);
  }
  if (!files.length) console.log('No changed Svelte sources to check (deleted paths excluded).');
  else if (values.plan) console.log(files.join('\n'));
  else {
    const check = spawnSync('python', ['-X', 'utf8', 'tooling/mcp_tools.py'], {
      env: { ...process.env, TOOLBOX_SVELTE_DETAILS: values.details ? '1' : '0' },
      input: JSON.stringify(files),
      stdio: ['pipe', 'inherit', 'inherit'],
    });
    if (check.error) throw check.error;
    process.exitCode = check.status ?? 1;
  }
}
