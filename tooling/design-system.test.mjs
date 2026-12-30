import assert from 'node:assert/strict';
import { globSync, readFileSync } from 'node:fs';
import test from 'node:test';
import { checkCatalog, publicComponents } from './catalog.mjs';

const read = (path) => readFileSync(path, 'utf8');

test('every public UI component has documentation and a showcase example', () => {
  checkCatalog();
  const components = publicComponents().map(({ name }) => name);
  assert.ok(components.includes('AppShell'));
  assert.equal(new Set(components).size, components.length);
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

test('Toolbox and showcase use the shared bootstrap and shell', () => {
  const manifests = ['apps/desktop/toolbox/package.json', 'apps/showcase/package.json'];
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
    const source = read(app + 'src/App.svelte');
    assert.match(source, /<AppShell[\s>]/, app + ' must render the shared AppShell');
    if (app.startsWith('apps/desktop/')) {
      const shell = source.match(/<AppShell\b[^>]*>/)?.[0] ?? '';
      assert.match(shell, /\brail\b/, app + ' must supply sidebar navigation');
      assert.match(shell, /\bsettings\b/, app + ' must use the shared Settings slot');
    }
  }
});
