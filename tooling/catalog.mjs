import { existsSync, globSync, writeFileSync } from 'node:fs';
import { posix } from 'node:path';
import { parseArgs } from 'node:util';
import { parse } from 'svelte/compiler';
import ts from 'typescript';
import { specHosts } from './affected-tests.mjs';
import { main, read } from './work-files.mjs';

const launcher = 'apps/desktop/toolbox/src/catalog.ts';
const uiEntry = 'packages/ui/src/index.ts';
const destination = 'docs/catalog.md';

// Shared screens have no launcher route of their own.
export const sharedScreens = [
  {
    id: 'toolbox',
    workspace: 'toolbox',
    guide: 'docs/toolbox.md',
    source: 'apps/desktop/toolbox/src/App.svelte',
    spec: 'tests/home.spec.ts',
  },
  {
    id: 'global-settings',
    workspace: 'api-bridge',
    guide: 'docs/toolbox.md#global-settings',
    source: 'packages/api-bridge/src/GlobalSettings.svelte',
    spec: 'tests/global-settings.spec.ts',
  },
  {
    id: 'music',
    workspace: 'ui',
    guide: 'docs/music.md',
    source: 'packages/ui/src/components/MusicBrowser.svelte',
    spec: 'tests/playback.spec.ts',
  },
];

// Keep stable module IDs. Guides and primary specs normally share their name.
export function appPaths(id) {
  if (!/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(id)) throw Error('Invalid app ID');
  const slug = id === 'chart' ? 'osu-chart' : id;
  return {
    guide: 'docs/' + slug + '.md',
    module: 'modules/' + id + '/src',
    spec: 'tests/' + slug + '.spec.ts',
    brief: 'docs/briefs/' + id + '.md',
  };
}

function literalApp(node) {
  if (!ts.isObjectLiteralExpression(node)) throw Error('Expected a launcher app object');
  const value = (key) => {
    const pair = node.properties.find(
      (p) => ts.isPropertyAssignment(p) && p.name.getText(node.getSourceFile()) === key,
    );
    if (!pair || !ts.isStringLiteral(pair.initializer))
      throw Error('Expected literal ' + key + ' in ' + launcher);
    return pair.initializer.text;
  };
  const id = value('id');
  if (value('href') !== '#' + id) throw Error('Check the launcher route for ' + id);
  return { id, title: value('title'), ...appPaths(id) };
}

export function launcherApps(text = read(launcher)) {
  const source = ts.createSourceFile(launcher, text, ts.ScriptTarget.Latest, true);
  for (const statement of source.statements) {
    if (!ts.isVariableStatement(statement)) continue;
    for (const { name, initializer } of statement.declarationList.declarations) {
      if (
        name.getText(source) !== 'apps' ||
        !initializer ||
        !ts.isArrayLiteralExpression(initializer)
      )
        continue;
      const apps = initializer.elements.map(literalApp);
      if (!apps.length || new Set(apps.map((a) => a.id)).size !== apps.length)
        throw Error('Expected unique launcher IDs in ' + launcher);
      return apps;
    }
  }
  throw Error('Cannot find the apps array in ' + launcher);
}

export function publicComponents() {
  const source = ts.createSourceFile(uiEntry, read(uiEntry), ts.ScriptTarget.Latest);
  const rows = [];
  for (const statement of source.statements) {
    if (!ts.isExportDeclaration(statement) || statement.isTypeOnly) continue;
    const clause = statement.exportClause;
    if (!clause || !statement.moduleSpecifier)
      throw Error('List UI exports explicitly with their source in ' + uiEntry);
    const file = posix.join(posix.dirname(uiEntry), statement.moduleSpecifier.text);
    const items = ts.isNamespaceExport(clause) ? [clause] : clause.elements;
    for (const item of items) {
      const name = item.name.text;
      if (item.isTypeOnly || !/^[A-Z]/.test(name)) continue;
      const direct = file + '/' + name.toLowerCase() + '.svelte';
      const target = file.endsWith('.svelte')
        ? file
        : existsSync(direct)
          ? direct
          : file + '/index.ts';
      rows.push({ name, file: target });
    }
  }
  return rows;
}

// Only count actual template elements. Imports, comments and code samples
// must not qualify a component for the showcase.
export function componentTags(body, filename) {
  const tags = [];
  function visit(node) {
    if (!node || typeof node !== 'object') return;
    if (node.type === 'Component') {
      const { name, start, attributes } = node;
      const props = attributes.length ? body.slice(attributes[0].start, attributes.at(-1).end) : '';
      tags.push({ name: name.split('.')[0], start, props });
    }
    for (const child of Object.values(node)) visit(child);
  }
  visit(parse(body, { filename, modern: true }).fragment);
  return tags;
}

function checkFile(path) {
  if (!existsSync(path)) throw Error('Missing catalog target: ' + path);
}

export function validateApp(app) {
  for (const file of [
    app.guide,
    app.spec,
    app.module + '/Program.svelte',
    posix.dirname(app.module) + '/package.json',
  ])
    checkFile(file);
  const manifest = JSON.parse(read('apps/desktop/toolbox/package.json'));
  const moduleName = JSON.parse(read(posix.dirname(app.module) + '/package.json')).name;
  if (manifest.dependencies?.[moduleName] !== 'workspace:*')
    throw Error('Register ' + moduleName + ' in apps/desktop/toolbox/package.json');
  if (!specHosts(app.spec, read(app.spec))?.includes('toolbox'))
    throw Error('Register ' + app.spec + ' for Toolbox in tooling/affected-tests.mjs');
}

const link = (title, path) => '[' + title + '](' + posix.relative('docs', path) + ')';

// The design system owns the usage notes. Link the section instead of copying it.
function designSections() {
  const sections = new Map();
  let heading;
  for (const line of read('DESIGN_SYSTEM.md').split('\n')) {
    if (/^#{2,3} /.test(line)) heading = line.replace(/^#+ /, '').trim();
    if (!heading) continue;
    for (const [, name] of line.matchAll(/`([A-Z]\w+)`/g)) {
      if (!sections.has(name)) sections.set(name, heading);
    }
  }
  return sections;
}

export function catalog() {
  const apps = launcherApps();
  const sections = designSections();
  const examples = globSync('apps/showcase/src/**/*.svelte')
    .sort()
    .map((p) => [p.replaceAll('\\', '/'), componentTags(read(p), p)]);
  const controls = publicComponents().sort((a, b) =>
    a.name < b.name ? -1 : a.name > b.name ? 1 : 0,
  );
  const pages = [
    '# Toolbox app and component catalog',
    '',
    '[Documentation](README.md) · [Choose a control](../DESIGN_SYSTEM.md) · [Search behavior](search.md) · [UI development](ui-development.md) · [Slint catalog](../packages/ui/native/README.md)',
    '',
    'Generated from the launcher, public UI exports and showcase. Run `pnpm catalog --write` from the repository root after changing those sources. Run `pnpm catalog` to check without writing.',
    '',
    '## Tauri apps',
    '',
    'Open a route in the [Toolbox dev server](http://127.0.0.1:1420) after starting `pnpm dev`. The app name links to its guide. For Slint, look for a `native/` sibling in the module. Find active work in [briefs](briefs/) by ID.',
    '',
    '<!-- prettier-ignore -->',
    '| App guide | Toolbox route | Svelte source | Primary test |',
    '| --- | --- | --- | --- |',
  ];
  for (const app of apps) {
    validateApp(app);
    pages.push(
      '| ' +
        [
          link(app.title, app.guide),
          '[`#' + app.id + '`](http://127.0.0.1:1420/#' + app.id + ')',
          link('Module', app.module),
          link(posix.basename(app.spec), app.spec),
        ].join(' | ') +
        ' |',
    );
  }
  pages.push(
    '',
    '## Shared screens',
    '',
    'Open these from the Toolbox window. Use the screen ID with `pnpm task:start` or `pnpm context`.',
    '',
    '<!-- prettier-ignore -->',
    '| Screen ID and guide | Svelte source | Primary test |',
    '| --- | --- | --- |',
  );
  for (const { id, guide, source, spec } of sharedScreens) {
    for (const target of [guide.split('#')[0], source, spec]) checkFile(target);
    pages.push(
      '| ' +
        [
          link(id, guide),
          link(posix.basename(source), source),
          link(posix.basename(spec), spec),
        ].join(' | ') +
        ' |',
    );
  }
  pages.push(
    '',
    '## Tauri components',
    '',
    'Import through `@osu-toolbox/ui`. Open `pnpm showcase` for live examples. The component name links to its implementation and the example links to a rendered use. Run `pnpm ui:find <name>` for props and consumers.',
    '',
    '<!-- prettier-ignore -->',
    '| Component | Usage notes | Showcase example |',
    '| --- | --- | --- |',
  );
  for (const { name, file } of controls) {
    checkFile(file);
    const example = examples.find(([, tags]) => tags.some((tag) => tag.name === name));
    if (!example) throw Error('Missing showcase example for ' + name);
    const heading = sections.get(name);
    if (!heading) throw Error('Document ' + name + ' under a heading in DESIGN_SYSTEM.md');
    const notes = link(
      heading,
      'DESIGN_SYSTEM.md#' +
        heading
          .toLowerCase()
          .replace(/[^\w -]/g, '')
          .replaceAll(' ', '-'),
    );
    pages.push(
      '| ' +
        link(name, file) +
        ' | ' +
        notes +
        ' | ' +
        link(posix.basename(example[0]), example[0]) +
        ' |',
    );
  }
  return pages.join('\n') + '\n';
}

export function checkCatalog(write = false) {
  const text = catalog();
  if (write) writeFileSync(destination, text);
  else if (!existsSync(destination) || read(destination).replaceAll('\r\n', '\n') !== text)
    throw Error('Catalog changed. Review the sources, then run pnpm catalog --write.');
}

if (main(import.meta.url)) {
  const { values } = parseArgs({ options: { write: { type: 'boolean' } } });
  checkCatalog(values.write);
  console.log((values.write ? 'Updated ' : 'Checked ') + destination);
}
