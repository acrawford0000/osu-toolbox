import assert from 'node:assert/strict';
import { globSync, readFileSync } from 'node:fs';
import test from 'node:test';
import ts from 'typescript';

const read = (path) => readFileSync(path, 'utf8');

test('every public UI component has documentation and a showcase example', () => {
  const entry = 'packages/ui/src/index.ts';
  const source = ts.createSourceFile(entry, read(entry), ts.ScriptTarget.Latest);
  const examples = globSync('apps/showcase/src/**/*.svelte').map(read).join('\n');
  const docs = read('DESIGN_SYSTEM.md');
  const components = [];
  for (const statement of source.statements) {
    if (!ts.isExportDeclaration(statement) || statement.isTypeOnly) continue;
    const clause = statement.exportClause;
    assert.ok(clause, 'List UI exports explicitly to keep the inventory reviewable.');
    if (ts.isNamespaceExport(clause)) components.push(clause.name.text);
    else
      for (const item of clause.elements) {
        if (!item.isTypeOnly && /^[A-Z]/.test(item.name.text)) components.push(item.name.text);
      }
  }
  assert.ok(components.includes('AppShell'));
  for (const name of components) {
    assert.ok(docs.includes('`' + name + '`'), 'Document ' + name + ' in DESIGN_SYSTEM.md');
    assert.match(
      examples,
      new RegExp('<' + name + '[.\\s/>]'),
      'Show ' + name + ' in apps/showcase',
    );
  }
});

test('color literals and named Tailwind palettes stay out of component styling', () => {
  for (const file of globSync('packages/ui/src/**/*.{svelte,ts,css}')) {
    if (file.endsWith('tokens.css')) continue;
    assert.doesNotMatch(
      read(file),
      /#(?:[a-f\d]{3,4}|[a-f\d]{6}|[a-f\d]{8})\b|\b(?:rgb|hsl|oklch)a?\(\s*[.\d]|\b(?:bg|text|fill|stroke|outline|border|ring|shadow|from|to|via)-(?:black|white|(?:slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose)-\d+)\b/i,
      file + ' must use a semantic color from tokens.css',
    );
  }
});

test('each desktop app and showcase mounts the shared shell and uses workspace UI', () => {
  const manifests = globSync(['apps/desktop/*/package.json', 'apps/showcase/package.json']);
  assert.ok(manifests.length >= 2);
  for (const manifest of manifests) {
    const app = manifest.slice(0, -'package.json'.length).replaceAll('\\', '/');
    assert.equal(
      JSON.parse(read(manifest)).dependencies?.['@osu-toolbox/ui'],
      'workspace:*',
      manifest,
    );
    assert.match(
      read(app + 'src/main.ts'),
      /\bmountApp\(App\)/,
      app + ' must use the shared theme bootstrap',
    );
    const entry = read(app + 'src/App.svelte');
    // A standalone host may delegate the entire view to its matching shared module.
    const feature = app.split('/')[2];
    const mounted = entry.match(/import (\w+) from ['"]@osu-toolbox\/module-([\w-]+)['"]/);
    const delegated =
      mounted && mounted[2] === feature && new RegExp('<' + mounted[1] + '[\\s/>]').test(entry);
    const source = delegated ? read('modules/' + feature + '/src/Program.svelte') : entry;
    assert.match(source, /<AppShell[\s>]/, app + ' must render the shared AppShell');
    if (app.startsWith('apps/desktop/')) {
      const shell = source.match(/<AppShell\b[^>]*>/)?.[0] ?? '';
      assert.match(shell, /\brail\b/, app + ' must supply sidebar navigation');
      assert.match(shell, /\bsettings\b/, app + ' must use the shared Settings slot');
    }
  }
});
