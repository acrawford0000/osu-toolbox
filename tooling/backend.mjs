import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { dirname, relative, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const layers = {
  portable: ['portable'],
  adapter: ['adapter', 'portable'],
  ipc: ['portable', 'adapter'],
  desktop: ['portable', 'adapter', 'ipc'],
};
const hostOnly = /^(tauri(?:-|$)|wry$|egui$|slint$)/;
const native = /^(rusqlite|windows(?:-.+)?|keyring|webview2-com|rodio|cpal|notify)$/;
const shared =
  /^(osu-db|rosu-.+|lazer-pp|parsecore|symphonia|rodio|cpal|rusqlite|realm|osu-downloader)$/;

export function inspect(packages) {
  const byPath = new Map(packages.map((p) => [dirname(p.manifest_path), p]));
  const owners = new Map();
  const portable = [];
  const errors = [];
  for (const pkg of packages) {
    const { layer, capabilities = {} } = pkg.metadata?.toolbox ?? {};
    const fail = (msg) => errors.push(pkg.name + ': ' + msg);
    // CI excludes this prefix from Cargo builds and tests. Never let a
    // shared crate fall outside verification by inheriting a shell name.
    if (pkg.name.startsWith('osu-toolbox-') && layer !== 'desktop')
      fail('reserve osu-toolbox-* for legacy desktop packages excluded from CI');
    if (!Object.hasOwn(layers, layer)) {
      fail('classify package.metadata.toolbox.layer');
      continue;
    }
    const lib = pkg.targets.find((t) => t.kind.includes('lib') || t.kind.includes('rlib'));
    if (layer === 'desktop' || layer === 'ipc') {
      if (layer === 'ipc' && !lib) fail('IPC wiring needs a library');
      if (Object.keys(capabilities).length) fail('move reusable APIs to a library');
    } else {
      if (!lib || !pkg.description || !Object.keys(capabilities).length)
        fail('provide a library, description and capability APIs');
      for (const [id, api] of Object.entries(capabilities)) {
        if (
          !/^[a-z][a-z0-9-]*$/.test(id) ||
          typeof api !== 'string' ||
          !lib ||
          !api.startsWith(lib.name + '::') ||
          !/^\w+(?:::[A-Za-z_]\w*)+$/.test(api)
        )
          fail('invalid capability ' + id + ' or library path ' + api);
        if (owners.has(id)) fail(id + ' is already provided by ' + owners.get(id));
        owners.set(id, pkg.name);
      }
    }
    if (layer === 'portable') portable.push(pkg.name);
    for (const dep of pkg.dependencies) {
      if (dep.path) {
        const target = byPath.get(resolve(dep.path));
        if (!target || !layers[layer].includes(target.metadata?.toolbox?.layer))
          fail('invalid ' + layer + ' dependency on ' + dep.name);
      }
      if (layer !== 'desktop' && layer !== 'ipc' && hostOnly.test(dep.name))
        fail('keep ' + dep.name + ' in the host');
      if (layer === 'portable' && native.test(dep.name))
        fail('keep ' + dep.name + ' in an adapter');
      if ((layer === 'desktop' || layer === 'ipc') && !dep.path && shared.test(dep.name))
        fail('use a shared capability for ' + dep.name);
    }
  }
  return { portable, errors };
}

export function workspace() {
  return JSON.parse(
    execFileSync('cargo', ['metadata', '--format-version', '1', '--no-deps', '--locked'], {
      encoding: 'utf8',
      maxBuffer: 8 * 1024 * 1024,
    }),
  ).packages;
}

export function find(packages, plan, terms) {
  const rows = [];
  for (const p of packages) {
    const data = p.metadata?.toolbox;
    for (const [id, api] of Object.entries(data?.capabilities ?? {})) {
      rows.push([
        'REGISTERED',
        id,
        api,
        data.layer,
        p.description,
        (data.keywords ?? []).join(' '),
        relative(process.cwd(), dirname(p.manifest_path)),
      ]);
    }
  }
  for (const c of plan.candidates) {
    rows.push([
      'REVIEW ONLY',
      c.id,
      c.description,
      c.symbols,
      c.files.join(', '),
      ...(c.github ?? []).map((repo) => 'https://github.com/' + repo),
    ]);
  }
  return rows.filter((row) =>
    terms.every((word) => row.join(' ').toLowerCase().includes(word.toLowerCase())),
  );
}

function main([command, ...terms]) {
  const packages = workspace();
  if (command === 'find') {
    const plan = JSON.parse(
      readFileSync(new URL('../docs/extraction.json', import.meta.url), 'utf8'),
    );
    const rows = find(
      packages,
      plan,
      terms.flatMap((term) => term.split(/\s+/)),
    );
    for (const row of rows) console.log(row.join(' | '));
    if (rows.some((r) => r[0] === 'REVIEW ONLY'))
      console.log(
        'Upstream reference only: ' + plan.upstream + '/tree/' + plan.revision + '/src-tauri/src',
      );
    if (!rows.length)
      console.log(
        'No match. Try synonyms, inspect local APIs and tests, then search GitHub and crates.io. See BACKEND.md.',
      );
    return;
  }
  if (command !== 'check') throw new Error('Expected find or check');
  const { errors, portable } = inspect(packages);
  if (errors.length) throw new Error(errors.join('\n'));
  for (const name of portable)
    execFileSync(
      'cargo',
      [
        'check',
        '--locked',
        '--lib',
        '-p',
        name,
        '--all-features',
        '--target',
        'wasm32-unknown-unknown',
      ],
      { stdio: 'inherit' },
    );
  console.log(
    'Checked ' + packages.length + ' packages and ' + portable.length + ' portable libraries.',
  );
}

if (process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url)
  main(process.argv.slice(2));
