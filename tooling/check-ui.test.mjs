import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test } from 'node:test';

// Exercise the same entry point as CI, including discovery, diagnostics and exit status.
function check(t, files) {
  const cwd = mkdtempSync(join(tmpdir(), 'osu-toolbox-ui-'));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  for (const [path, source] of Object.entries(files)) {
    const file = join(cwd, path);
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, source);
  }
  const result = spawnSync(process.execPath, [join(import.meta.dirname, 'check-ui.mjs')], {
    cwd,
    encoding: 'utf8',
  });
  if (result.error) throw result.error;
  return result;
}

function rejectAll(t, cases) {
  const files = Object.fromEntries(Object.entries(cases).map(([path, [source]]) => [path, source]));
  const result = check(t, files);
  assert.equal(result.status, 1, result.stderr || result.stdout);
  const diagnostics = result.stderr.split(/\r?\n/);
  for (const [path, [, expected]] of Object.entries(cases)) {
    assert.ok(
      diagnostics.some((line) => line.startsWith(`${path}:${expected}`)),
      `Missing ${path}:${expected}\n${result.stderr}`,
    );
  }
}

test('accepts public UI imports, domain components, semantic markup and bindings', (t) => {
  const result = check(t, {
    'apps/desktop/toolbox/src/main.ts': `
      import '@osu-toolbox/ui/styles.css';
      import { applyTheme } from '@osu-toolbox/ui';
      // import 'bits-ui';
      const example = '<button class="primary">';
    `,
    'modules/search/src/Lookup.svelte': `
      <script lang="ts">
        import { Button, Field } from '@osu-toolbox/ui';
        import BeatmapList from './BeatmapList.svelte';
        let query = $state('');
      </script>
      <!-- <style>p { color: red }</style> -->
      <section aria-labelledby="title">
        <h2 id="title">Search</h2>
        <Field label="Beatmap" bind:value={query} />
        <label for="length">Characters</label>
        <output id="length">{query.length}</output>
        {#snippet empty()}
          <p role="status">No matches</p>
        {/snippet}
        <BeatmapList {query} {empty} />
        <Button onclick={() => query = ''}>Clear</Button>
      </section>
    `,
    'packages/data/package.json':
      '{"dependencies":{"@osu-toolbox/ui":"workspace:*","svelte":"catalog:"}}',
    'packages/ui/src/Button.svelte': '<button class="primary">OK</button>',
    'packages/ui/package.json': '{"dependencies":{"bits-ui":"1"}}',
    'packages/ui/components.json': '{}',
    'packages/ui/src/styles.css': 'button {}',
    'apps/showcase/dist/assets/index.css': '',
    'modules/search/node_modules/example/Select.svelte': '<select></select>',
  });
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /passed/);
});

test('rejects raw controls and lookalikes, even inside snippets and nested blocks', (t) => {
  const cases = {};
  for (const tag of ['button', 'input', 'table', 'select', 'textarea', 'dialog', 'svg']) {
    const markup = tag === 'input' ? '<input />' : `<${tag}></${tag}>`;
    cases[`apps/desktop/toolbox/src/${tag}.svelte`] = [
      `{#snippet view()}\n{#if shown}\n${markup}\n{/if}\n{/snippet}`,
      '3: Use @osu-toolbox/ui',
    ];
  }
  rejectAll(t, {
    ...cases,
    'modules/new/Role.svelte': ['<div role="switch"></div>', '1: Use @osu-toolbox/ui'],
    'packages/widgets/Fake.svelte': ["<div role={'button'}></div>", '1: Use @osu-toolbox/ui'],
    'apps/new/Dynamic.svelte': ["<svelte:element this={'dialog'} />", '1: Use @osu-toolbox/ui'],
    'apps/new/index.html': ['<!doctype html>\n<button>Go</button>', '2: Use @osu-toolbox/ui'],
    'modules/new/Raw.tsx': ['const filter = <input />', '1: Use @osu-toolbox/ui'],
    'modules/new/create.ts': ["document.createElement('input')", '1: Use @osu-toolbox/ui'],
  });
});

test('rejects local styling, directives, component overrides and second shadcn configs', (t) => {
  rejectAll(t, {
    'modules/new/Local.svelte': ['<p>Test</p>\n<style>p { color: blue }</style>', '2: Keep styles'],
    'apps/new/Class.svelte': ['<Button class={classes} />', '1: Use a shared variant'],
    'apps/new/Inline.svelte': ['<div style="color:red"></div>', '1: Use a shared variant'],
    'apps/new/Active.svelte': ['<p class:active>Map</p>', '1: Keep styles'],
    'apps/new/Property.svelte': ['<p style:color={color}>Map</p>', '1: Keep styles'],
    'apps/new/Spread.svelte': ["<Button {...{ class: 'small' }} />", '1: Use a shared variant'],
    'apps/new/Theme.svelte': ['<Page --tone="red" />', '1: Use a shared variant'],
    'apps/new/index.html': [
      '<link rel="stylesheet" href="/extra.css">',
      '1: Import @osu-toolbox/ui',
    ],
    'apps/new/Override.tsx': ['const view = <Button className="p-3" />', '1: Use a shared variant'],
    'modules/new/legacy.js': ["el.classList.add('big')", '1: Keep class mutations'],
    'modules/new/colors.svelte.ts': ["el.style.color = 'red'", '1: Keep DOM styling'],
    'modules/new/tokens.ts': [
      "node.style.setProperty('--size', '30px')",
      '1: Keep style mutations',
    ],
    'modules/new/markup.ts': ["node.setAttribute('role', 'button')", '1: Use @osu-toolbox/ui'],
    'modules/new/custom.css': ['', ' Keep styles'],
    'packages/data/overrides.scss': ['', ' Keep styles'],
    'apps/desktop/toolbox/components.json': ['{}', ' Keep styles'],
    'components.json': ['{}', ' Keep styles'],
  });
});

test('rejects deep imports, third-party UI dependencies, aliases and CSS imports', (t) => {
  rejectAll(t, {
    'apps/new/Import.svelte': [
      "<script>\nimport { Button } from 'bits-ui';</script>",
      '2: Keep bits-ui',
    ],
    'apps/new/Module.svelte': [
      "<script module>export * from '@lucide/svelte';</script>",
      '1: Keep @lucide/svelte',
    ],
    'modules/new/index.ts': [
      "export * from '@osu-toolbox/ui/src/Button.svelte'",
      '1: Use the public',
    ],
    'packages/data/icons.ts': [
      "import type { Icon } from '../ui/src/index.ts'",
      '1: Use the public',
    ],
    'apps/new/direct.ts': ["import x from '../../packages/ui/src/utils'", '1: Use the public'],
    'apps/new/deep.ts': ["import x from '$lib/components/ui/button'", '1: Use the public'],
    'apps/new/raw.ts': ["import 'third-party/main.css?raw'", '1: Keep third-party'],
    'apps/new/type.ts': ["type Button = import('bits-ui').Button", '1: Keep bits-ui'],
    'apps/new/legacy.cts': ["import icons = require('@lucide/svelte')", '1: Keep @lucide/svelte'],
    'modules/new/Lazy.svelte': ["{#await import('bits-ui')}Loading{/await}", '1: Keep bits-ui'],
    'modules/new/lazy.mjs': ["const lib = import('lucide-svelte/icons')", '1: Keep lucide-svelte'],
    'packages/data/dom.cjs': ["require('clsx')", '1: Keep clsx'],
    'apps/new/package.json': ['{"dependencies":{"@lucide/svelte":"1"}}', '1: Keep @lucide/svelte'],
    'modules/new/package.json': [
      '{"devDependencies":{"shadcn-svelte":"1"}}',
      '1: Keep shadcn-svelte',
    ],
    'packages/data/package.json': [
      '{"optionalDependencies":{"icons":"npm:@lucide/svelte@1"}}',
      '1: Keep @lucide/svelte',
    ],
    'packages/widgets/package.json': [
      '{"peerDependencies":{"tailwindcss":"4"}}',
      '1: Keep tailwindcss',
    ],
  });
});

test('fails closed on unparseable Svelte or JSON and still checks other files', (t) => {
  rejectAll(t, {
    'apps/new/Broken.svelte': ['{#if shown}', '1:'],
    'modules/new/package.json': ['{', '1:'],
    'packages/data/More.svelte': ['<button>Go</button>', '1: Use @osu-toolbox/ui'],
  });
});
