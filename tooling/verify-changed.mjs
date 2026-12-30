import { execFileSync, spawnSync } from 'node:child_process';
import { pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';

export function changedFiles(base = 'HEAD', cwd = process.cwd()) {
  const git = (...args) =>
    execFileSync('git', args, { cwd, encoding: 'utf8', stdio: 'pipe', maxBuffer: 16 << 20 });
  const commit = git('rev-parse', '--verify', '--end-of-options', base + '^{commit}').trim();
  // Keep both sides of moves. Include staged paths even if working edits cancel them.
  const diff = (...args) => git('diff', '--name-only', '-z', '--no-renames', ...args, '--');
  return [
    ...new Set(
      [
        ...diff('--cached', commit).split('\0'),
        ...diff().split('\0'),
        ...git('ls-files', '-z', '--others', '--exclude-standard').split('\0'),
      ].filter(Boolean),
    ),
  ];
}

export function plan(files) {
  if (!files.length)
    throw new Error('No changes found. After committing use --base HEAD~1 or a branch point.');
  let agents = false,
    catalog = false,
    ui = false,
    rust = false,
    full = false;
  for (const path of files) {
    if (
      /^(?:\.agents\/|\.codex\/|(?:.*\/)?AGENTS(?:\.override)?\.md$|docs\/agent-setup\.md$|tooling\/(?:check-agents\.py|mcp_tools\.py|validate-svelte\.mjs)$)/.test(
        path,
      )
    ) {
      agents = true;
    } else if (path === 'DESIGN_SYSTEM.md') {
      ui = true; // The public component inventory has a contract test.
    } else if (/^docs\/[^/]+\.md$/.test(path)) {
      catalog = true;
    } else if (/^(?:docs\/.*|[^/]+)\.md$/.test(path)) {
      continue;
    } else if (/^crates\/(?:chart-engine|score-engine|toolbox-storage)\/src\//.test(path)) {
      full = true; // Changes to the data passed between native code and the webview.
    } else if (/^crates\/[^/]+\/(?:src|tests|examples|benches)\/.*\.rs$/.test(path)) {
      rust = true;
    } else if (
      /^(?:modules\/[^/]+|apps\/desktop\/[^/]+|apps\/showcase|packages\/ui)\/src\/.*\.(?:svelte|[cm]?[jt]sx?|css)$/.test(
        path,
      ) ||
      /^tests\/.*\.spec\.ts$/.test(path)
    ) {
      ui = true;
    } else {
      // IPC, host registration, manifests, build tooling and unknown inputs.
      full = true;
    }
  }
  const steps = agents ? ['python tooling/check-agents.py'] : [];
  if (full || (ui && rust)) return [...steps, 'pnpm verify'];
  if (catalog && !ui) steps.push('pnpm catalog');
  steps.push('pnpm format:check');
  if (ui) steps.push('pnpm check', 'pnpm build', 'pnpm test');
  if (rust) steps.push('pnpm check:rust');
  return steps;
}

function run() {
  const { values } = parseArgs({
    options: { base: { type: 'string' }, plan: { type: 'boolean' } },
  });
  const steps = plan(changedFiles(values.base));
  console.log(steps.join(' → '));
  if (values.plan) return;
  for (const step of steps) {
    const [command, ...args] = step.split(' ');
    // Reuse the active pnpm version without invoking a shell or interpolating paths.
    const result =
      command === 'pnpm'
        ? spawnSync(process.execPath, [process.env.npm_execpath, ...args], { stdio: 'inherit' })
        : spawnSync(command, args, { stdio: 'inherit' });
    if (result.error) throw result.error;
    if (result.status !== 0) {
      process.exitCode = result.status ?? 1;
      break;
    }
  }
}

if (process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url) {
  try {
    run();
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
