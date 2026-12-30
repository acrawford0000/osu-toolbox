import { globSync, lstatSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

process.chdir(join(import.meta.dirname, '..'));
const readJson = (file) => JSON.parse(readFileSync(file, 'utf8'));
const json = (value) => JSON.stringify(value, null, 2) + '\n';
const stat = (path) => lstatSync(path, { throwIfNoEntry: false });

function create(slug) {
  if (
    process.argv.length !== 3 ||
    !/^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/.test(slug) ||
    slug.length > 48 ||
    /^(con|prn|aux|nul|com\d|lpt\d)$/.test(slug)
  ) {
    throw new Error(
      'Usage: node tooling/new-program.mjs <kebab-slug> (1–48 characters, start with a letter)',
    );
  }
  if (
    [
      'dist',
      'target',
      'gen',
      'coverage',
      'test-results',
      'playwright-report',
      'blob-report',
      'music',
      'global-settings',
      'tools',
      'api',
    ].includes(slug)
  ) {
    throw new Error(`${slug} is reserved for shared screens or generated output.`);
  }
  const app = `apps/desktop/${slug}`;
  const feature = `modules/${slug}`;
  for (const parent of ['modules', 'apps', 'apps/desktop']) {
    if (stat(parent)?.isSymbolicLink())
      throw new Error(`Cannot scaffold through a link at ${parent}.`);
  }
  for (const path of [app, feature]) {
    if (stat(path)) throw new Error(`${path} already exists.`);
  }

  const name = slug.replaceAll('-', ' ').replace(/\b[a-z]/g, (letter) => letter.toUpperCase());
  const appName = `@osu-toolbox/${slug}`;
  const moduleName = `@osu-toolbox/module-${slug}`;
  for (const file of globSync('{apps,apps/desktop,modules,packages}/*/package.json')) {
    const { name } = readJson(file);
    if (name === appName || name === moduleName) throw new Error(`Package ${name} already exists.`);
  }
  const version = '0.1.0';
  const manifest = { version, private: true, type: 'module' };
  const dependencies = { '@osu-toolbox/ui': 'workspace:*', svelte: 'catalog:' };

  // Keep host-only logic, IPC registrations and permissions out of the new program.
  const files = {
    [`${feature}/package.json`]: json({
      name: moduleName,
      ...manifest,
      exports: './src/Program.svelte',
      dependencies: { ...dependencies, '@osu-toolbox/api-bridge': 'workspace:*' },
    }),
    [`${feature}/src/Program.svelte`]: `<script lang="ts">
  import { tick } from 'svelte';
  import { AppShell, PageHeader, RailGroup, RailItem, Welcome } from '@osu-toolbox/ui';
  import GlobalSettings from '@osu-toolbox/api-bridge/global';

  let {
    visible = true,
    backToToolbox,
  }: {
    visible?: boolean;
    backToToolbox?: string;
  } = $props();
  let settings = $state(false);

  async function navigate(showSettings: boolean) {
    settings = showSettings;
    await tick();
    if (!visible) return;
    document.getElementById('main')?.focus();
    window.scrollTo(0, 0);
  }
</script>

{#snippet rail()}
  <RailGroup label="Workspace">
    <RailItem icon="LayoutGrid" current={!settings} onclick={() => navigate(false)}>
      Overview
    </RailItem>
  </RailGroup>
{/snippet}

{#if visible}
  <AppShell
    name="${name}"
    {rail}
    {backToToolbox}
    settings={{ current: settings, onclick: () => navigate(true) }}
  >
    {#if settings}
      <PageHeader title="Settings" />
      <GlobalSettings />
    {:else}
      <PageHeader title="${name}" />
      <Welcome title="Getting started" description="This program has no tools yet." />
    {/if}
  </AppShell>
{/if}
`,
  };

  // Claim the module directory only after checking all destinations.
  mkdirSync('modules', { recursive: true });
  mkdirSync(feature);
  for (const [file, contents] of Object.entries(files)) {
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, contents, { flag: 'wx' });
  }
  console.log(`Created ${feature}. Follow docs/new-program.md for Toolbox integration.
Add ${moduleName} as a workspace:* dependency of @osu-toolbox/toolbox and run pnpm install.
Register #${slug} in apps/desktop/toolbox/src/catalog.ts and mount the module in App.svelte
with visible={hash === '#${slug}'} backToToolbox="#tools".
Add docs/${slug}.md and tests/${slug}.spec.ts. Register the spec for Toolbox in tooling/affected-tests.mjs.
Run pnpm catalog --write and reuse the shared pnpm dev session for this checkout.`);
}

try {
  create(process.argv[2]);
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
