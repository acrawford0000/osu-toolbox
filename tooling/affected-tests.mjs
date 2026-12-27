import { globSync, readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';
import { hostNames, hostPath, hosts, prepareBuilds, runPnpm } from './browser-builds.mjs';
import { changedFiles } from './verify-changed.mjs';

// Browser specs may compute URLs or navigate through fixtures. Keep their preview
// hosts explicit. Any unclassified browser suite receives all preview servers.
const hosted = {
  'playstyle-analyzer': ['toolbox', 'playstyle-analyzer'],
  'tournament-client': ['toolbox', 'tournament-client'],
  'tournament-pool': ['toolbox', 'tournament-client'],
  'tournament-lobby': ['toolbox', 'tournament-client'],
  'tournament-spectate': ['toolbox', 'tournament-client'],
  'nearby-plays': ['toolbox', 'medal-browser'],
  'lyric-storyboard': ['toolbox', 'lyric-storyboard'],
  'beatmap-auditor': ['toolbox', 'beatmap-auditor'],
  'medal-browser': ['toolbox', 'medal-browser'],
  'api-settings': ['toolbox', 'score-explorer'],
  'beatmap-explorer': ['toolbox', 'beatmap-explorer'],
  'collection-manager': ['toolbox', 'collection-manager'],
  'replay-manager': ['toolbox', 'replay-manager'],
  'file-drops': ['toolbox', 'replay-viewer', 'skin-studio'],
  foundation: ['toolbox', 'showcase'],
  fullscreen: ['toolbox', 'replay-viewer', 'skin-studio'],
  'global-settings': ['toolbox', 'chart', 'score-explorer'],
  'mapset-verifier': ['toolbox'],
  'mapset-verifier-history': ['toolbox'],
  'osu-chart': ['toolbox', 'chart'],
  patterns: ['toolbox', 'score-explorer'],
  home: ['toolbox'],
  playback: ['toolbox', 'score-explorer'],
  'replay-preview': ['toolbox', 'replay-viewer'],
  'replay-session': ['toolbox', 'replay-viewer'],
  'replay-viewer': ['toolbox', 'replay-viewer'],
  'retry-compare': ['toolbox', 'score-explorer'],
  'score-downloader': ['toolbox', 'score-downloader'],
  'score-explorer': ['toolbox', 'score-explorer'],
  'score-map': ['toolbox', 'score-explorer'],
  'screen-history': ['toolbox', 'chart', 'score-explorer'],
  'skin-studio-save': ['toolbox', 'skin-studio'],
  'skin-studio-workspace': ['skin-studio'],
  'skin-studio': ['toolbox', 'skin-studio'],
  themes: ['showcase'],
};

// These specs use source code or inline browser bundles, without Vite previews.
const inline = new Set([
  'atlas-pan',
  'history-chart',
  'hud-skins',
  'legacy-skins',
  'mania-rendering',
  'playback-hud',
  'replay-alignment',
  'replay-catch',
  'replay-gpu',
  'replay-renderer',
  'replay-standard',
  'skin-sounds',
  'stable-mods',
  'studio-artwork',
  'studio-audio',
  'studio-catalog',
  'studio-layout-presets',
  'studio-layout',
  'studio-lazer-song',
  'studio-mod-menu',
  'studio-skin-cache',
  'studio-skin-projection',
  'studio-song',
  'studio-storage',
  'studio-workspace-geometry',
  'taiko-motion',
  'tournament-sender',
  'tournament-stable',
]);

const slashes = (file) => file.replaceAll('\\', '/');

export function browserSpecs(root = '.') {
  return globSync('tests/**/*.{spec,test}.{ts,tsx,js,jsx,cts,mts,cjs,mjs}', { cwd: root })
    .map(slashes)
    .sort();
}

export function specHosts(path, source) {
  const name = /^tests\/([^/]+)\.spec\.ts$/.exec(path)?.[1];
  const declared =
    name && (Object.hasOwn(hosted, name) ? hosted[name] : inline.has(name) ? [] : null);
  if (!declared) return null;
  if (
    hostNames.some(
      (host) => new RegExp('\\b' + hosts[host] + '\\b').test(source) && !declared.includes(host),
    )
  ) {
    return null;
  }
  return declared;
}

function workspace() {
  return globSync('{apps/showcase,apps/desktop/*,modules/*,packages/*}/package.json').map(
    (path) => {
      const metadata = JSON.parse(readFileSync(path, 'utf8'));
      return {
        name: metadata.name,
        directory: slashes(path).slice(0, -'/package.json'.length),
        requires: Object.assign(
          {},
          metadata.dependencies,
          metadata.devDependencies,
          metadata.optionalDependencies,
          metadata.peerDependencies,
        ),
      };
    },
  );
}

function consumers(owner, packages) {
  const names = new Set([owner.name]);
  let previous;
  do {
    previous = names.size;
    for (const pkg of packages)
      if (Object.keys(pkg.requires).some((dep) => names.has(dep))) names.add(pkg.name);
  } while (previous !== names.size);
  return hostNames.filter((host) => names.has('@osu-toolbox/' + host));
}

export function affectedPlan(files, specs, packages, read = (path) => readFileSync(path, 'utf8')) {
  const selection = new Set();
  const affected = new Set();
  const full = (reason) => ({ specs, hosts: hostNames, reason });
  const needs = new Map(specs.map((spec) => [spec, specHosts(spec, read(spec))]));
  for (const path of files) {
    if (/^(?:docs\/.*|[^/]+)\.md$/.test(path) && path !== 'DESIGN_SYSTEM.md') continue;
    if (needs.has(path)) {
      if (!needs.get(path)) return full('Unclassified browser spec: ' + path);
      selection.add(path);
      continue;
    }
    const snapshot = /^(tests\/[^/]+\.spec\.ts)-snapshots\//.exec(path)?.[1];
    if (needs.has(snapshot)) {
      if (!needs.get(snapshot)) return full('Unclassified browser spec: ' + snapshot);
      selection.add(snapshot);
      continue;
    }
    if (path.startsWith('packages/ui/')) return full('Shared UI can affect every app.');
    const owner = packages.find((pkg) => path.startsWith(pkg.directory + '/src/'));
    if (!owner) return full('Unclassified change: ' + path);
    const hostConsumers = consumers(owner, packages);
    if (
      !hostConsumers.length ||
      needs.size === 0 ||
      [...needs.values()].some((value) => value === null)
    )
      return full('Incomplete browser dependency information.');
    for (const host of hostConsumers) affected.add(host);
  }
  if (affected.size) {
    // Inline renderer and query suites can import code without launching a host.
    for (const [spec, servers] of needs)
      if (!servers.length || servers.some((host) => affected.has(host))) selection.add(spec);
    if (!selection.size) return full('No coverage was found for the affected hosts.');
  }
  const selected = specs.filter((spec) => selection.has(spec));
  const servers = new Set([
    ...affected,
    ...selected.flatMap((spec) => needs.get(spec) ?? hostNames),
  ]);
  return { specs: selected, hosts: hostNames.filter((host) => servers.has(host)) };
}

function exactSpec(pattern) {
  // Playwright matches a regular expression against an absolute file path.
  return (
    '[/\\\\]' +
    pattern
      .split('/')
      .map((part) => RegExp.escape(part))
      .join('[/\\\\]') +
    '$'
  );
}

const usage =
  'pnpm test:affected [--base HEAD~1 | --spec tests/osu-chart.spec.ts] [--plan] [--reuse]';

function main() {
  const { values } = parseArgs({
    options: {
      base: { type: 'string' },
      spec: { type: 'string', multiple: true },
      plan: { type: 'boolean' },
      reuse: { type: 'boolean' },
      help: { type: 'boolean' },
    },
  });
  if (values.help) return console.log(usage);
  if (values.spec && values.base) throw new Error('Use --spec or --base.');
  const specs = browserSpecs();
  if (!specs.length) throw new Error('No Playwright specs found.');
  const files = values.spec?.map(slashes) ?? changedFiles(values.base);
  if (values.spec && files.some((file) => !specs.includes(file)))
    throw new Error('Supply an existing spec path under tests/.');
  if (!files.length) {
    console.log('No changes to test. Use --base after committing or --spec for a particular test.');
    return;
  }
  const plan = values.spec
    ? {
        specs: files,
        hosts: hostNames.filter((host) =>
          files.some((file) =>
            (specHosts(file, readFileSync(file, 'utf8')) ?? hostNames).includes(host),
          ),
        ),
      }
    : affectedPlan(files, specs, workspace());
  console.log('Playwright specs: ' + plan.specs.length + (plan.reason ? ' | ' + plan.reason : ''));
  console.log('Preview hosts: ' + (plan.hosts.join(', ') || 'none'));
  if (values.plan) return console.log(plan.specs.join('\n'));
  if (!plan.specs.length || !prepareBuilds(plan.hosts, values.reuse)) return;
  const env = { ...process.env, OSU_TOOLBOX_PREVIEW_HOSTS: plan.hosts.join(',') };
  for (const name of [
    'STUDIO_SAVE_TOOLBOX_URL',
    'STUDIO_SAVE_URL',
    'STUDIO_WORKSPACE_TEST_URL',
    'BEATMAP_CAPTURE',
    'REPLAY_CAPTURE',
    'SCORE_MAP_CAPTURE',
    'STUDIO_CAPTURE',
  ])
    delete env[name]; // Keep affected runs on their own localhost fixtures and artifact paths.
  runPnpm(
    [
      'exec',
      'playwright',
      'test',
      '--config',
      'tooling/playwright-affected.config.ts',
      ...plan.specs.map(exactSpec),
    ],
    env,
  );
}

if (process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url) {
  try {
    main();
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
