import { existsSync, lstatSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { git, read, workDir, main } from './work-files.mjs';
import { context, describeApp, review } from './discovery.mjs';
import { changedFiles } from './verify-changed.mjs';

const names = (dir) => (existsSync(dir) ? readdirSync(dir).sort() : []);
const clip = (text, len = 190) => text.replace(/\s+/g, ' ').trim().slice(0, len);
const valid = (s) => /^[a-zA-Z0-9_-]+$/.test(s ?? '');
export function inspect(symbol, scope = '', limit = 12, around = 0) {
  if (
    !/^[A-Za-z_$][\w$]*$/.test(symbol) ||
    !Number.isInteger(limit) ||
    limit < 1 ||
    limit > 60 ||
    !Number.isInteger(around) ||
    around < 0 ||
    around > 6
  )
    throw Error('Supply one symbol, limit 1–60 and context 0–6.');
  const literal = symbol.replaceAll('$', '\\$');
  const ref = new RegExp('(?<![\\w$])' + literal + '(?![\\w$])');
  const def = new RegExp(
    '(?:\\b(?:fn|class|function|struct|type|trait|interface|const|enum|let|mod)\\s+|^\\s*(?:(?:public|private|async|static)\\s+)*)' +
      literal +
      '(?![\\w$])',
  );
  const groups = { Definition: [], Call: [], Dependency: [], Reference: [] };
  for (const file of new Set(
    git('ls-files', '--cached', '--others', '--exclude-standard', '-z').split('\0'),
  )) {
    if (!file.startsWith(scope) || !/\.(?:[cm]?[jt]sx?|svelte|rs|py)$/.test(file)) continue;
    const stat = lstatSync(file, { throwIfNoEntry: false });
    if (!stat?.isFile() || stat.size > 2 ** 21) continue;
    const body = read(file);
    if (!body.includes(symbol)) continue;
    const lines = body.split(/\r?\n/);
    for (const [i, line] of lines.entries()) {
      if (!ref.test(line)) continue;
      const type = /^\s*(?:import|use|from|export\s*\{)/.test(line)
        ? 'Dependency'
        : def.test(line) && (!line.trim().startsWith(symbol) || /\)\s*(?::.*)?\s*\{/.test(line))
          ? 'Definition'
          : new RegExp(literal + '\\s*\\(').test(line)
            ? 'Call'
            : 'Reference';
      if (groups[type].length < limit)
        groups[type].push(
          file +
            ':' +
            (i + 1) +
            ' ' +
            lines
              .slice(Math.max(0, i - around), i + 1 + around)
              .map((l) => clip(l))
              .join('\n    '),
        );
    }
  }
  const results = [];
  for (let i = 0; i < limit; i++)
    for (const [type, rows] of Object.entries(groups))
      if (rows[i]) results.push(type + ' ' + rows[i]);
  if (!results.length) throw Error('No source matches in scope.');
  return results.slice(0, limit).join('\n');
}
function selectedNotes(file, include) {
  file = file.replaceAll('\\', '/');
  if (!/^\.toolbox-work\/handoffs\/[\w-]+\.md$/.test(file) || !lstatSync(file).isFile())
    throw Error('Use a locally generated handoff.');
  const labels = (include ?? 'Decision,Evidence').split(',');
  if (!labels.every((l) => ['Goal', 'Decision', 'Evidence', 'Next'].includes(l)))
    throw Error('Choose Goal,Decision,Evidence,Next');
  return read(file)
    .split('\n')
    .filter((l) => labels.some((key) => l.startsWith(key + ': ')))
    .slice(0, 8)
    .map((l) => clip(l, 350));
}
export function brief(role, options) {
  if (!valid(role) || !names('.codex/agents').includes(role + '.toml'))
    throw Error('Select an existing repo agent role.');
  if (!options.goal || !options.own?.length || !options.check?.length)
    throw Error('Provide --goal, --own and --check.');
  const path = '.codex/agents/' + role + '.toml';
  const config = read(path);
  const access = config.includes('sandbox_mode = "read-only"')
    ? 'Read-only review'
    : 'Stay within the assigned scope';
  return [
    'Role ' + role + ' · fresh context (fork_turns="none"). ' + access + '.',
    'Read AGENTS.md and ' +
      path +
      ' first. Do not delegate, run usage tracking, commit or revert others’ work.',
    'Goal: ' + options.goal,
    'Scope: ' + options.own.join(', '),
    ...([
      'component_reviewer',
      'ui_workflow',
      'ui_designer',
      'visual_design_reviewer',
      'svelte-file-editor',
    ].includes(role)
      ? [
          'Tauri UI: reuse the coordinator’s Vite session for this checkout (docs/ui-development.md). Coordinate any build or server restart.',
        ]
      : []),
    ...(options.handoff ? selectedNotes(options.handoff, options.include) : []),
    ...(options.decision ?? []).map((s) => 'Decision: ' + s),
    ...options.check.map((s) => 'Verify: ' + s),
    'Report evidence, risks and unverified paths to the main agent.',
  ].join('\n');
}
function guidance(app, topic) {
  if (app && !valid(app)) throw Error('Invalid workspace name');
  console.log(
    git('rev-parse', '--show-toplevel') +
      ' · ' +
      git('status', '--short', '--branch').split('\n')[0] +
      ' · ' +
      git('rev-parse', '--short', 'HEAD'),
  );
  const files = changedFiles();
  console.log(files.length + ' changed paths · ' + files.slice(0, 6).join(', '));
  const rules = [
    'AGENTS.md',
    ...['apps/desktop', 'modules', 'packages', 'crates'].flatMap((root) => [
      root + '/AGENTS.md',
      root + '/' + app + '/AGENTS.md',
    ]),
  ].filter(existsSync);
  for (const f of rules)
    console.log(
      f +
        ' · ' +
        read(f)
          .split('\n')
          .filter((l) => l.startsWith('## '))
          .map((l) => l.slice(3))
          .join(' / '),
    );
  console.log(
    '.codex/config.toml · ' +
      names('.codex/agents')
        .map((n) => n.replace('.toml', ''))
        .join(', '),
  );
  for (const root of ['.agents/skills', '.codex/skills'])
    console.log(root + ' · ' + (names(root).join(', ') || 'none'));
  if (app) {
    const doc = 'docs/briefs/' + app + '.md';
    if (existsSync(doc))
      console.log(
        doc +
          '\n' +
          read(doc)
            .split('\n')
            .filter((l) => /^\*\*(Stage|Next action)|^- \[ \]|^- \*\*Open/.test(l))
            .slice(0, 5)
            .map((l) => clip(l))
            .join('\n'),
      );
    context(app, topic);
  } else
    console.log(
      read('TODO.md')
        .split('\n')
        .filter((l) => l.startsWith('- [ ]'))
        .slice(0, 4)
        .map((l) => clip(l))
        .join('\n'),
    );
}
export function handoff(app, o) {
  if (app && !valid(app)) throw Error('Invalid app');
  const log = o.log?.replaceAll('\\', '/');
  const notes = [
    '# ' + (app || 'Toolbox') + ' handoff',
    git('log', '-1', '--format=%h %s'),
    review(o.base),
  ];
  if (app) {
    const map = describeApp(app);
    if (map) notes.push(map);
    else if (existsSync('docs/briefs/' + app + '.md'))
      notes.push('Working brief: docs/briefs/' + app + '.md');
  }
  for (const [key, title] of [
    ['goal', 'Goal'],
    ['decision', 'Decision'],
    ['check', 'Evidence'],
    ['next', 'Next'],
  ]) {
    for (const entry of [o[key] ?? []].flat()) notes.push(title + ': ' + entry);
  }
  if (log) {
    if (!/^\.toolbox-work\/logs\/[\w.-]+\.log$/.test(log) || !lstatSync(log).isFile())
      throw Error('Supply a local verification log.');
    notes.push(
      'Saved log (historical only): ' + log,
      ...read(log)
        .split(/\r?\n/)
        .filter((l) => /^\s*(?:\d+ (?:passed|failed)|ℹ pass |error:|FAILED)/.test(l))
        .slice(-5)
        .map((l) => clip(l)),
    );
  }
  if (!o.check && !log) notes.push('Verification evidence not supplied.');
  if (!o.next) notes.push('Next: confirm open work in the brief and inspect the current diff.');
  return notes.join('\n') + '\n';
}
if (main(import.meta.url)) {
  const str = { type: 'string' },
    many = { ...str, multiple: true };
  const {
    positionals: [action, arg, ...extra],
    values: o,
  } = parseArgs({
    allowPositionals: true,
    options: {
      help: { type: 'boolean' },
      handoff: str,
      include: str,
      topic: str,
      scope: str,
      limit: str,
      around: str,
      base: str,
      log: str,
      goal: str,
      own: many,
      check: many,
      decision: many,
      next: many,
    },
  });
  if (o.help)
    console.log(
      'task:start [app] [--topic text]\ninspect symbol [--scope prefix] [--limit 12] [--around 0]\nagent:brief role --goal text --own path --check text [--handoff file --include Decision,Evidence]\ntask:handoff [app] [--base ref] [--goal text] [--decision text] [--check text] [--next text] [--log path]',
    );
  else if (extra.length) throw Error('Unexpected positional arguments');
  else if (action === 'start') guidance(arg, o.topic);
  else if (action === 'inspect')
    console.log(inspect(arg, o.scope, Number(o.limit ?? 12), Number(o.around ?? 0)));
  else if (action === 'brief') console.log(brief(arg, o));
  else if (action === 'handoff') {
    const text = handoff(arg, o);
    const file = join(workDir('handoffs'), (arg || 'toolbox') + '-' + Date.now() + '.md');
    writeFileSync(file, text, { flag: 'wx', mode: 0o600 });
    console.log(text + file);
  } else throw Error('Unknown task action');
}
