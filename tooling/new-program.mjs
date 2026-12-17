import { globSync, lstatSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

process.chdir(join(import.meta.dirname, '..'));
const toolbox = 'apps/desktop/toolbox';
const readJson = (file) => JSON.parse(readFileSync(file, 'utf8'));
const json = (value) => JSON.stringify(value, null, 2) + '\n';
const stat = (path) => lstatSync(path, { throwIfNoEntry: false });

function checkWorkspace(appName, moduleName, crate, identifier) {
  const ports = new Set();
  for (const file of globSync('{apps,apps/desktop,modules,packages}/*/package.json')) {
    const { name, scripts } = readJson(file);
    if (name === appName || name === moduleName) throw new Error(`Package ${name} already exists.`);
    const port = scripts?.dev?.match(/--port(?:\s+|=)(\d+)/);
    if (port) ports.add(Number(port[1]));
  }
  for (const file of globSync('apps/desktop/*/src-tauri/tauri.conf.json')) {
    const config = readJson(file);
    if (config.identifier === identifier) throw new Error(`App ID ${identifier} already exists.`);
    if (config.build?.devUrl) ports.add(Number(new URL(config.build.devUrl).port));
  }
  for (const file of globSync([
    'crates/*/Cargo.toml',
    'packages/*/Cargo.toml',
    'apps/desktop/*/src-tauri/Cargo.toml',
  ])) {
    const name = readFileSync(file, 'utf8').match(/^\s*name\s*=\s*['"]([^'"]+)['"]/m)?.[1];
    if (name === crate) throw new Error(`Crate ${crate} already exists.`);
  }
  let port = 1422;
  while (ports.has(port)) port++;
  if (port > 65535) throw new Error('No development port available.');
  return port;
}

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
  if (['dist', 'target', 'gen', 'coverage', 'test-results', 'playwright-report'].includes(slug)) {
    throw new Error(`${slug} is reserved for generated output.`);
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

  const base = readJson(`${toolbox}/src-tauri/tauri.conf.json`);
  const cli = readJson(`${toolbox}/package.json`).devDependencies['@tauri-apps/cli'];
  if (!cli || !base.identifier || !base.app.security.csp) {
    throw new Error('Missing the Toolbox CLI version, app identifier or content security policy.');
  }
  const name = slug.replaceAll('-', ' ').replace(/\b[a-z]/g, (letter) => letter.toUpperCase());
  const productName = `osu! ${name}`;
  const appName = `@osu-toolbox/${slug}`;
  const moduleName = `@osu-toolbox/module-${slug}`;
  const crate = `osu-toolbox-${slug}`;
  const identifier = `${base.identifier}.${slug}`;
  const port = checkWorkspace(appName, moduleName, crate, identifier);
  const version = '0.1.0';
  const manifest = { version, private: true, type: 'module' };
  const dependencies = { '@osu-toolbox/ui': 'workspace:*', svelte: 'catalog:' };
  const { width, height, minWidth, minHeight } = base.app.windows[0];
  const icons = ['32x32.png', '128x128.png', '128x128@2x.png', 'icon.icns', 'icon.ico'];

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
    [`${app}/package.json`]: json({
      name: appName,
      ...manifest,
      scripts: {
        dev: `vite --host 127.0.0.1 --port ${port} --strictPort`,
        build: 'vite build',
        tauri: 'tauri',
      },
      dependencies: {
        ...dependencies,
        [moduleName]: 'workspace:*',
        '@osu-toolbox/api-bridge': 'workspace:*',
      },
      devDependencies: { vite: 'catalog:', '@tauri-apps/cli': cli },
    }),
    [`${app}/src/App.svelte`]: `<script lang="ts">
  import UpdateHost from '@osu-toolbox/api-bridge/update-host';
  import Program from '${moduleName}';
</script>

<UpdateHost><Program /></UpdateHost>
`,
    [`${app}/vite.config.ts`]: "export { default } from '../../../tooling/vite.ts';\n",
    [`${app}/src/main.ts`]: `import { mountApp } from '@osu-toolbox/ui';
import App from './App.svelte';

mountApp(App);
`,
    [`${app}/index.html`]: `<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <title>${productName}</title>
  </head>
  <body>
    <div id="app"></div>
    <script type="module" src="/src/main.ts"></script>
  </body>
</html>
`,
    [`${app}/src-tauri/tauri.conf.json`]: json({
      $schema: base.$schema,
      productName,
      identifier,
      build: {
        beforeDevCommand: 'pnpm dev',
        beforeBuildCommand: 'pnpm build',
        devUrl: `http://127.0.0.1:${port}`,
        frontendDist: '../dist',
      },
      app: {
        windows: [{ title: productName, width, height, minWidth, minHeight }],
        security: {
          capabilities: [
            {
              identifier: 'update-notifications',
              windows: ['main'],
              permissions: ['core:event:allow-listen', 'core:event:allow-unlisten'],
            },
          ],
          csp: base.app.security.csp,
        },
      },
      // Leave automatic installation disabled until this product is registered and signed.
      plugins: { updater: { pubkey: '', endpoints: [], requireSignedVersion: true } },
      bundle: { active: true, icon: icons.map((file) => `icons/${file}`) },
    }),
    [`${app}/src-tauri/Cargo.toml`]: `[package]
name = "${crate}"
version = "${version}"
edition.workspace = true
rust-version.workspace = true
publish.workspace = true

[package.metadata.toolbox]
layer = "desktop"

[build-dependencies]
tauri-build.workspace = true

[dependencies]
tauri.workspace = true
api-bridge.workspace = true
serde_json = "1"
score-bridge.workspace = true
tauri-plugin-dialog.workspace = true

[lints]
workspace = true
`,
    [`${app}/src-tauri/build.rs`]: `//! Generate Tauri's platform resources.
fn main() {
    tauri_build::build();
}
`,
    [`${app}/src-tauri/src/main.rs`]: `//! Desktop entry point for ${name}.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> tauri::Result<()> {
    api_bridge::updates::configure(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .manage(score_bridge::managed::Managed::default())
        .invoke_handler(api_bridge::with_connection![
            score_bridge::managed::score_sources,
            score_bridge::managed::score_add_source,
            score_bridge::managed::score_detect_sources,
            score_bridge::managed::score_add_detected,
            score_bridge::managed::score_remove_source,
        ])
        .run(tauri::generate_context!())
}
`,
  };
  for (const icon of [...icons, 'icon.png']) {
    files[`${app}/src-tauri/icons/${icon}`] = readFileSync(`${toolbox}/src-tauri/icons/${icon}`);
  }

  // Validate and read all inputs before claiming either destination. Never overwrite files.
  mkdirSync('modules', { recursive: true });
  mkdirSync(feature);
  mkdirSync(app);
  for (const [file, contents] of Object.entries(files)) {
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, contents, { flag: 'wx' });
  }
  console.log(`Created ${feature} and ${app} on port ${port}.
  pnpm install
  cargo check -p ${crate}
  pnpm --filter ${appName} tauri dev

Review the identifier, icons and permissions before release. Run pnpm verify.
When Toolbox integration is approved, add ${moduleName} as a workspace:* dependency
of @osu-toolbox/toolbox. Add #${slug} to the launcher titles and link a ToolCard to it.
Keep the program mounted alongside the launcher and pass
visible={hash === '#${slug}'} backToToolbox="#tools". Its AppShell provides the sidebar
and Back to Toolbox. Register the release ID and updater feed before shipping. See docs/new-program.md.`);
}

try {
  create(process.argv[2]);
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
