// Lookup and drift checks for the Slint library. README is the only hand-edited index.
import { readFileSync, globSync } from 'node:fs';
import { dirname, relative, resolve, sep } from 'node:path';
import { parseArgs } from 'node:util';
import { execFileSync } from 'node:child_process';

const here = import.meta.dirname;
const repo = resolve(here, '../../..');
const pathFrom = (dir, file) => relative(dir, file).split(sep).join('/');
const read = (file) => readFileSync(file, 'utf8');
const problems = [];
const files = new Map();
const entries = new Map();
const imports = [];
const check = (valid, message) => {
  if (!valid) problems.push(message);
};

// Only inspect source directories. Ignore examples of import syntax in comments.
const paths = globSync(
  [
    'packages/ui/native/*.slint',
    'apps/native/**/*.slint',
    'apps/desktop/*/native/**/*.slint',
    'modules/*/native/**/*.slint',
  ],
  { cwd: repo },
)
  .map((path) => path.split(sep).join('/'))
  .sort();
for (const path of paths) {
  const file = resolve(repo, path);
  const code = read(file).replace(/\/\*[\s\S]*?\*\/|\/\/[^\n]*/g, (m) => m.replace(/[^\n]/g, ' '));
  const local = dirname(file) === here;
  if (local) {
    const published = new Set();
    files.set(file, published);
    for (const m of code.matchAll(
      /^\s*export\s+(component|struct|global|enum)\s+([\w-]+)(?:\s+inherits\s+([\w-]+))?/gm,
    )) {
      const [, kind, name, base] = m;
      check(!entries.has(name), 'Duplicate export ' + name);
      const line = code.slice(0, m.index + m[0].indexOf('export')).split('\n').length;
      entries.set(name, {
        name,
        kind: base === 'Window' ? 'gallery' : kind,
        file: path,
        line,
        consumers: [],
      });
      published.add(name);
    }
    for (const m of code.matchAll(/export\s*\{([^}]+)\}/g)) {
      for (const name of m[1]
        .split(',')
        .map((s) => s.trim())
        .filter(Boolean))
        published.add(name);
    }
  }
  for (const m of code.matchAll(/import\s*\{([^}]+)\}\s*from\s*"([^"]+)"/g)) {
    if (m[2] === 'std-widgets.slint') continue;
    const target = resolve(dirname(file), m[2]);
    if (!local && dirname(target) !== here) continue;
    for (const symbol of m[1]
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean)) {
      imports.push({ path, target, name: symbol.split(/\s+as\s+/)[0] });
    }
  }
}

for (const { path, target, name } of imports) {
  check(
    files.get(target)?.has(name),
    path + ' imports missing ' + name + ' from ' + pathFrom(repo, target),
  );
  const item = entries.get(name);
  if (item) {
    check(item.kind !== 'gallery', path + ' imports the ' + name + ' example window');
    item.consumers.push(path);
  }
}
for (const [file, names] of files) {
  for (const name of names) {
    const item = entries.get(name);
    const path = pathFrom(repo, file);
    if (item?.file === path) continue;
    check(
      item &&
        imports.some(
          (i) => i.path === path && i.name === name && pathFrom(repo, i.target) === item.file,
        ),
      path + ' has an unresolved re-export ' + name,
    );
  }
}

const guide = read(resolve(here, 'README.md'));
for (const [, symbols, link, description] of guide.matchAll(
  /^- \[([\w -]+)\]\(([\w-]+\.slint)\) — (.+)$/gm,
)) {
  for (const name of symbols.split(/\s+/)) {
    const item = entries.get(name);
    check(
      item?.file === pathFrom(repo, resolve(here, link)),
      'Stale catalog entry ' + name + ' in ' + link,
    );
    if (!item) continue;
    check(!item.description, 'Repeated catalog entry ' + name);
    item.description = description.trim();
  }
}
for (const item of entries.values()) {
  check(item.description, 'Document ' + item.name + ' in README.md');
  if (item.kind === 'component')
    check(item.consumers.length, 'Add a gallery example or consumer for ' + item.name);
}
if (problems.length) throw Error(problems.join('\n'));

const { values, positionals } = parseArgs({
  allowPositionals: true,
  options: {
    check: { type: 'boolean' },
    json: { type: 'boolean' },
    from: { type: 'string' },
    help: { type: 'boolean' },
  },
});
const all = [...entries.values()];
if (values.help) {
  console.log(
    'node packages/ui/native/catalog.mjs [symbol or terms] [--from path/to/view.slint] [--json] [--check]',
  );
} else if (values.check) {
  execFileSync(process.execPath, [resolve(here, 'generate.mjs'), '--check'], { cwd: repo });
  const galleries = all.filter((x) => x.kind === 'gallery').length;
  console.log(
    'Checked ' +
      (all.length - galleries) +
      ' shared exports, ' +
      galleries +
      ' galleries, ' +
      imports.length +
      ' imported symbols and palette tokens.',
  );
} else {
  const terms = positionals.join(' ').toLowerCase().split(/\s+/);
  const exact = all.find((x) => x.name.toLowerCase() === terms.join(' '));
  const matches = exact
    ? [exact]
    : all.filter((x) =>
        terms.every((term) =>
          [x.name, x.kind, x.file, x.description].join(' ').toLowerCase().includes(term),
        ),
      );
  if (values.from && !values.from.endsWith('.slint')) throw Error('--from expects a .slint file');
  const dir = values.from ? dirname(resolve(values.from)) : repo;
  for (const entry of matches) {
    const path = pathFrom(dir, resolve(repo, entry.file));
    if (entry.kind !== 'gallery')
      entry.import = 'import { ' + entry.name + ' } from "' + path + '";';
  }
  if (values.json) console.log(JSON.stringify(matches, null, 2));
  else
    for (const x of matches) {
      console.log(x.name + ' [' + x.kind + '] ' + x.file + ':' + x.line + '\n  ' + x.description);
      if (x.import) console.log('  ' + x.import);
      const examples = x.consumers.filter((p) => p.endsWith('gallery.slint'));
      const consumer = x.consumers.find((p) => !p.startsWith('packages/ui/'));
      if (examples.length || consumer)
        console.log('  See ' + [...examples, consumer].filter(Boolean).join(', '));
    }
  if (!matches.length) {
    console.error('No Slint components matched. Try a shorter term.');
    process.exitCode = 1;
  }
}
