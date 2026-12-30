import { existsSync, lstatSync } from 'node:fs';
import { parseArgs } from 'node:util';
import { git, main, read } from './work-files.mjs';
import { changedFiles, plan } from './verify-changed.mjs';
import { find, workspace } from './backend.mjs';
import {
  appPaths,
  launcherApps,
  publicComponents,
  componentTags,
  sharedScreens,
} from './catalog.mjs';

const files = (...paths) =>
  git('ls-files', '--cached', '--others', '--exclude-standard', '-z', '--', ...paths)
    .split('\0')
    .filter((f) => f && lstatSync(f, { throwIfNoEntry: false })?.isFile());
const words = (text) => text.toLowerCase().match(/[a-z0-9]+/g) ?? [];
const location = (file, source, index) => file + ':' + source.slice(0, index).split('\n').length;
const aliases = {
  dropdown: 'select picker',
  searchable: 'search',
  filter: 'search',
  input: 'field',
  modal: 'dialog',
  pagination: 'pager',
  slider: 'range',
  combobox: 'searchpicker',
  hitsound: 'sample sound',
  stars: 'rangefield',
  rating: 'rangefield',
  client: 'select',
  skin: 'searchpicker skinrow',
  music: 'librarysearch audioplayer',
};

// Match a user task even if its name only appears in a consumer, not the primitive.
const intents = [
  [/\bmods? (filter|toggle|checkbox|picker)|\bfilter mods?\b/, 'Checkbox'],
  [/\bskins?\b.*\b(search|picker)\b|\b(search|pick)\b.*\bskins?\b/, 'SearchPicker'],
  [
    /\b(music|songs?)\b.*\b(search|filter)\b|\b(search|filter)\b.*\b(music|songs?)\b/,
    'LibrarySearch',
  ],
  [/\bstars?\s*[<>=]|\bstar(s| rating)? (filter|range|rating)\b/, 'RangeField'],
  [/\b(client|installation) (filter|selector)\b/, 'Select'],
];
function rank(text, terms) {
  const lower = text.toLowerCase();
  return terms.reduce(
    (n, w) =>
      n + (lower.includes(w) ? 3 : words(aliases[w] ?? '').some((a) => lower.includes(a)) ? 2 : 0),
    0,
  );
}

export function components(query) {
  const terms = words(query);
  if (!terms.length) throw Error('Supply a component name or search words');
  const doc = read('DESIGN_SYSTEM.md').split('\n');
  const matches = [];
  const preferred = intents.find(([pattern]) => pattern.test(query.toLowerCase()))?.[1];
  for (const { name, file: actual } of publicComponents()) {
    if (!existsSync(actual)) continue;
    const content = read(actual);
    const props =
      content
        .match(/(?:let|const)\s*\{([^{}]*)\}\s*(?::[\s\S]*?)?=\s*\$props\(\)/)?.[1]
        ?.split(',')
        .map((p) => p.trim().match(/^\w+/)?.[0])
        .filter(Boolean) ?? [];
    const refs = doc
      .map((line, i) => [line, i + 1])
      .filter(
        ([line]) =>
          line.includes('"' + name + '"') ||
          line.includes(String.fromCharCode(96) + name + String.fromCharCode(96)),
      );
    refs.sort((a, b) => rank(b[0], terms) - rank(a[0], terms));
    const score =
      rank(name, terms) * 4 +
      rank(props.join(' '), terms) * 2 +
      terms.filter((t) => props.includes(t)).length * 12 +
      rank(refs[0]?.[0] ?? '', terms) +
      (name.toLowerCase() === query.toLowerCase() ? 100 : 0) +
      (name === preferred ? 80 : 0);
    if (score) matches.push({ name, file: actual, score, props, doc: refs[0]?.[1] });
  }
  return matches.sort((a, b) => b.score - a.score);
}

// Prefer the matching task within a consumer. One file can have several
// pickers and the first one may be for an unrelated field.
export function bestUse(file, tags, name, query) {
  const terms = words(query).filter((word) => !['search', 'filter', 'picker'].includes(word));
  let best;
  for (const tag of tags) {
    if (tag.name !== name) continue;
    const score = rank(file, terms) + rank(tag.props, terms);
    if (!best || score > best.score) best = { index: tag.start, score };
  }
  return best;
}

function ui(query) {
  const candidates = components(query).slice(0, 4);
  if (!candidates.length)
    return console.log('No ranked match. Check packages/ui/src/index.ts and DESIGN_SYSTEM.md.');
  const sources = files('apps', 'modules', 'packages/ui/src', 'tests')
    .filter((f) => /\.svelte$|\.spec\.ts$/.test(f))
    .map((file) => {
      const body = read(file);
      if (!file.endsWith('.svelte')) return { file, body };
      try {
        return { file, body, tags: componentTags(body, file) };
      } catch (error) {
        console.warn('Skipping ' + file + ' during editing: ' + error.message.split('\n')[0]);
        return { file, body, tags: [] };
      }
    });
  for (const c of candidates) {
    const consumers = [];
    for (const { file: f, body, tags } of sources) {
      if (f === c.file) continue;
      const hit = tags
        ? bestUse(f, tags, c.name, query)
        : { index: body.search(new RegExp('\\b' + c.name + '\\b')), score: rank(f, words(query)) };
      if (hit && hit.index >= 0)
        consumers.push({ ref: location(f, body, hit.index), score: hit.score });
    }
    console.log(c.name + ' · ' + c.file + (c.doc ? ' · DESIGN_SYSTEM.md:' + c.doc : ''));
    if (c.props.length) console.log('  Destructured props: ' + c.props.join(', '));
    for (const [label, pattern] of [
      ['Example', /^apps\/showcase/],
      ['Uses', /^(modules|packages|apps\/desktop)\//],
      ['Tests', /^tests\//],
    ]) {
      const hits = consumers
        .filter((c) => pattern.test(c.ref))
        .sort((a, b) => b.score - a.score)
        .map((c) => c.ref);
      if (hits.length)
        console.log('  ' + label + ' (' + hits.length + '): ' + hits.slice(0, 2).join(', '));
    }
  }
}

export function context(app, topic) {
  const owner = sharedScreens.find((screen) => screen.id === app)?.workspace ?? app;
  if (
    !/^[a-z0-9-]+$/.test(app ?? '') ||
    !['modules', 'apps/desktop', 'packages'].some((dir) =>
      existsSync(dir + '/' + owner + '/package.json'),
    )
  )
    throw Error('Supply a workspace name, e.g. replay-viewer --topic hitsounds');
  const terms = words(topic || app).map((w) => (w.length > 4 ? w.replace(/s$/, '') : w));
  if (!terms.length) throw Error('Supply search words');
  const index = files(
    'modules',
    'packages',
    'apps/desktop',
    'docs',
    'tests',
    'TODO.md',
    'DESIGN_SYSTEM.md',
    'BACKEND.md',
  );
  const owners = index
    .filter((f) => f.endsWith('/package.json') && f.split('/').at(-2) === owner)
    .map((f) => JSON.parse(read(f)).name);
  const users = index.filter(
    (f) =>
      f.endsWith('/package.json') &&
      owners.some((o) => Object.hasOwn(JSON.parse(read(f)).dependencies ?? {}, o)),
  );
  const consumers = users.slice(0, 5).join(', ') || 'none declared';
  console.log(
    owners.join(', ') +
      ' · direct consumers: ' +
      consumers +
      (users.length > 5 ? ' and ' + (users.length - 5) + ' more' : ''),
  );
  const map = describeApp(app);
  if (map) console.log(map);
  const buckets = { Guides: [], Source: [], Tests: [], Backlog: [] };
  for (const f of index) {
    if (!/\.(svelte|ts|md)$/.test(f)) continue;
    const category =
      f === 'TODO.md'
        ? 'Backlog'
        : f.endsWith('.md')
          ? 'Guides'
          : f.startsWith('tests/')
            ? 'Tests'
            : 'Source';
    const fileScore = rank(f, terms);
    const source = read(f);
    let best = fileScore ? 0 : -1,
      at = 0;
    source.split('\n').forEach((l, i) => {
      const score = rank(l, terms);
      if (score > best) {
        best = score;
        at = i;
      }
    });
    if (best < 1 && !fileScore && !f.endsWith('/' + app + '.md')) continue;
    const score = fileScore * 2 + best + (f.includes(app) ? 4 : 0);
    buckets[category].push({ score, ref: f + ':' + (at + 1) });
  }
  for (const [label, rows] of Object.entries(buckets)) {
    if (rows.length)
      console.log(
        label +
          ': ' +
          rows
            .sort((a, b) => b.score - a.score)
            .slice(0, 5)
            .map((r) => r.ref)
            .join(', '),
      );
  }
  const candidates = find(workspace(), JSON.parse(read('docs/extraction.json')), []);
  const ranked = candidates
    .map((row) => ({
      score: rank(row.slice(1, 3).join(' '), terms) * 4 + rank(row.slice(3).join(' '), terms),
      row,
    }))
    .filter((r) => r.score)
    .sort((a, b) => b.score - a.score);
  for (const { row } of ranked.slice(0, 4))
    console.log(
      row.slice(0, 3).join(' · ').slice(0, 180) +
        (row[0] === 'REGISTERED' ? ' · ' + row.at(-1) : ''),
    );
  console.log('Rust discovery: pnpm capability ' + terms.join(' '));
}

export function describeApp(id) {
  if (!/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(id)) return '';
  const screen = sharedScreens.find((s) => s.id === id);
  if (screen)
    return [
      'Guide: ' + screen.guide,
      'Tauri: ' + screen.source + ' · ' + screen.spec,
      'UI preview: reuse the owner’s Toolbox server for this checkout · http://127.0.0.1:1420/ · docs/ui-development.md',
    ].join('\n');
  if (!existsSync('modules/' + id + '/package.json')) return '';
  const { guide, module, spec, brief } = appPaths(id);
  const integrated = launcherApps().some((app) => app.id === id);
  return [
    'Guide: ' + guide + (existsSync(brief) ? ' · Brief: ' + brief : ''),
    'Tauri: ' + module + ' · apps/desktop/toolbox/src · ' + spec,
    ...(existsSync('modules/' + id + '/native')
      ? ['Slint: modules/' + id + '/native · packages/ui/native/README.md']
      : []),
    'UI preview: reuse the owner’s server for this checkout · ' +
      (integrated ? 'http://127.0.0.1:1420/#' + id : 'pending Toolbox integration') +
      ' · docs/ui-development.md',
  ].join('\n');
}

export function reviewGuides(paths) {
  const ids = new Set(
    paths.map((p) => p.match(/^(?:modules|apps\/desktop)\/([^/]+)\//)?.[1]).filter(Boolean),
  );
  const guides = new Set();
  for (const screen of sharedScreens) {
    if (paths.includes(screen.source) || paths.includes(screen.spec)) guides.add(screen.guide);
  }
  for (const name of ids) {
    if (!/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(name)) continue;
    const { guide } = appPaths(name);
    if (existsSync(guide)) guides.add(guide);
  }
  return [...guides].sort().map((guide) => 'Guide: ' + guide);
}

export function review(base = 'HEAD') {
  const paths = changedFiles(base);
  const sorted = paths.map((f) => f.replace(/[\r\n\t]/g, '?')).sort();
  const text = [
    git('rev-parse', '--short', 'HEAD') +
      ' vs ' +
      base +
      ' (including working tree) · ' +
      paths.length +
      ' paths',
  ];
  for (const f of sorted.slice(0, 22)) text.push('  ' + f);
  if (paths.length > 22)
    text.push('  … ' + (paths.length - 22) + ' more. Inspect git status and diff.');
  if (paths.length) text.push('Checks planned (not executed): ' + plan(paths).join(' → '));
  text.push(...reviewGuides(paths));
  if (paths.some((p) => p.startsWith('packages/ui/')))
    text.push('Shared UI: check the showcase and affected Toolbox routes.');
  if (paths.some((p) => p.endsWith('.rs') || p.endsWith('Cargo.toml')))
    text.push('Check BACKEND.md, capability ownership, callers and client-specific tests.');
  return text.join('\n');
}

if (main(import.meta.url)) {
  const {
    positionals: [action, ...args],
    values,
  } = parseArgs({
    allowPositionals: true,
    options: { topic: { type: 'string' }, base: { type: 'string' } },
  });
  if (action === 'ui') ui(args.join(' '));
  else if (action === 'context') context(args[0], values.topic);
  else if (action === 'review') console.log(review(values.base));
  else throw Error('Choose ui, context or review');
}
