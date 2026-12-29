import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync, readdirSync, lstatSync } from 'node:fs';
import { tmpdir, cpus, totalmem, release } from 'node:os';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { main, workDir, git, read } from './work-files.mjs';

const suites = ['replay', 'cards', 'database', 'atlas', 'skins', 'windows', 'grid', 'auto'];
const cargo = (...args) => execFileSync('cargo', args, { encoding: 'utf8', stdio: 'pipe' });
export function median(samples) {
  const a = [...samples].sort((x, y) => x - y);
  if (!a.length || !a.every(Number.isFinite)) throw Error('Missing or invalid samples');
  return (a[Math.floor((a.length - 1) / 2)] + a[Math.floor(a.length / 2)]) / 2;
}

export function replayMetrics(text) {
  const samples = {};
  for (const [, count, ms, unit, total, allUnit] of text.matchAll(
    /(\d+) frames in ([\d.]+)(ns|µs|ms|s), \d+ sliders included in ([\d.]+)(ns|µs|ms|s)/gu,
  )) {
    const factor = { ns: 1e-6, µs: 0.001, ms: 1, s: 1000 };
    (samples[count + '-decode-ms'] ??= []).push(Number(ms) * factor[unit]);
    (samples[count + '-with-map-ms'] ??= []).push(Number(total) * factor[allUnit]);
  }
  if (Object.keys(samples).length !== 4 || Object.values(samples).some((a) => a.length !== 3))
    throw Error('Unexpected replay measurement output');
  return samples;
}

function replay() {
  const run = spawnSync(
    'cargo',
    [
      'test',
      '--locked',
      '--release',
      '-p',
      'osu-replay',
      '--test',
      'replay',
      '--',
      '--ignored',
      '--nocapture',
      '--test-threads=1',
    ],
    { encoding: 'utf8' },
  );
  if (run.status !== 0) throw run.error ?? Error(run.stderr || run.stdout);
  return replayMetrics(run.stderr + '\n' + run.stdout);
}

function cards() {
  const samples = {};
  for (let i = 0; i < 3; i++) {
    const text = cargo(
      'run',
      '--quiet',
      '--release',
      '--locked',
      '-p',
      'score-engine',
      '--example',
      'card_benchmark',
    );
    for (const [prefix, first, rest, count] of [
      ['initial scan', 'initial-scan-ms', null, 1],
      ['first 256', 'cold-256-ms', 'warm-256-ms', 4],
      ['peer 256', 'peer-256-ms', 'peer-256-ms', 4],
      ['page 16', 'page-16-ms', 'page-16-ms', 5],
      ['search', 'cold-search-ms', 'warm-search-ms', 7],
      ['active bytes', 'library-bytes', 'catalog-bytes', 2],
      ['staging bytes', 'v1-staging-bytes', 'v2-staging-bytes', 2],
    ]) {
      const rows = text.split(/\r?\n/).filter((line) => line.startsWith(prefix + ' '));
      if (rows.length !== count) throw Error('Missing measurements for ' + prefix);
      rows.forEach((row, index) =>
        (samples[index ? rest : first] ??= []).push(
          Number(row.slice(prefix.length + 1).split(' ')[0]),
        ),
      );
    }
  }
  return samples;
}

function database() {
  const root = mkdtempSync(join(tmpdir(), 'toolbox-synthetic-'));
  const samples = { 'first-scan-ms': [], 'unchanged-scan-ms': [] };
  try {
    const installation = join(root, 'stable');
    const flags = ['run', '--quiet', '--locked', '--release', '-p', 'score-engine'];
    cargo(...flags, '--example', 'synthetic', '--', installation, '2000');
    for (let i = 0; i < 3; i++) {
      const command = (...args) =>
        cargo(...flags, '--bin', 'score-library', '--', join(root, 'data-' + i), ...args);
      command('add', 'stable', installation);
      for (const [key, values] of Object.entries(samples)) {
        const result = command('scan');
        const match = /Completed 1 .*skipped (true|false).*?(\d+) ms/.exec(result);
        if (!match || (match[1] === 'true') !== key.startsWith('unchanged'))
          throw Error('Unexpected incremental import result');
        values.push(Number(match[2]));
      }
    }
    return samples;
  } finally {
    rmSync(root, { force: true, recursive: true });
  }
}

export function compare(previous, current) {
  if (
    previous.suite !== current.suite ||
    JSON.stringify(previous.environment) !== JSON.stringify(current.environment)
  )
    throw Error('Different workload or environment. Record a matching baseline.');
  return Object.entries(current.samples).map(([key, values]) => {
    const old = median(previous.samples[key]),
      next = median(values);
    return (
      key +
      ' ' +
      old.toFixed(3) +
      ' → ' +
      next.toFixed(3) +
      (old ? ' (' + ((next / old - 1) * 100).toFixed(1) + '%)' : '')
    );
  });
}

async function run() {
  const {
    positionals: [action, suite],
    values,
  } = parseArgs({
    allowPositionals: true,
    options: {
      windows: { type: 'string' },
      csv: { type: 'boolean' },
      synthetic: { type: 'boolean' },
      webview2: { type: 'boolean' },
      unlimited: { type: 'boolean' },
    },
  });
  if (values.unlimited && action !== 'grid') throw Error('Use --unlimited with grid');
  if (values.webview2 && action !== 'grid') throw Error('Use --webview2 with grid');
  if ((values.csv || values.synthetic) && !['grid', 'auto'].includes(action))
    throw Error('Use --csv or --synthetic with grid or auto');
  const dir = workDir('benchmarks');
  if (action === 'compare') {
    const history = readdirSync(dir)
      .filter((n) => /^\d+-[a-z]+\.json$/.test(n) && lstatSync(join(dir, n)).isFile())
      .sort()
      .reverse()
      .map((n) => JSON.parse(read(join(dir, n))));
    const latest = history.find((h) => !suite || h.suite === suite);
    const prior =
      latest &&
      history.find(
        (h) =>
          h !== latest &&
          h.suite === latest.suite &&
          JSON.stringify(h.environment) === JSON.stringify(latest.environment),
      );
    if (!prior) throw Error('Need two comparable local runs of the same suite.');
    console.log(latest.suite, prior.commit, prior.date, '→', latest.commit, latest.date);
    console.log(compare(prior, latest).join('\n'));
    return;
  }
  if (!suites.includes(action) || suite)
    throw Error('Choose ' + suites.join(', ') + ', or compare [suite]');
  const count = Number(values.windows ?? 4);
  if (
    !Number.isInteger(count) ||
    count < 1 ||
    count > 10 ||
    (values.windows && action !== 'windows')
  )
    throw Error('Use windows --windows 1 to 10');
  const environment = {
    version: 1,
    os: process.platform,
    release: release(),
    arch: process.arch,
    cpu: cpus()[0]?.model,
    cores: cpus().length,
    ram: totalmem(),
    node: process.version,
  };
  const commit =
    git('rev-parse', '--short', 'HEAD') + (git('status', '--porcelain') ? '-dirty' : '');
  let samples, csv, executableSha256;
  if (action === 'grid') {
    const { gridMetrics } = await import('./grid-metrics.mjs');
    ({ samples, csv, executableSha256 } = await gridMetrics(
      environment,
      values.synthetic,
      values.webview2,
      undefined,
      values.unlimited,
    ));
  } else if (action === 'auto') {
    const { autoMetrics } = await import('./auto-metrics.mjs');
    ({ samples, csv } = await autoMetrics(environment, values.synthetic));
  } else if (action === 'replay' || action === 'database' || action === 'cards') {
    environment.rust = execFileSync('rustc', ['--version'], { encoding: 'utf8' }).trim();
    samples = action === 'replay' ? replay() : action === 'cards' ? cards() : database();
  } else {
    const { browserMetrics } = await import('./browser-metrics.mjs');
    samples = await browserMetrics(action, action === 'windows' ? count : 1, environment);
  }
  const result = {
    suite: action,
    commit,
    executableSha256,
    date: new Date().toISOString(),
    environment,
    samples,
  };
  if (action === 'grid' || action === 'auto') {
    console.log(
      values.unlimited
        ? 'Median of 3 · target ms | completed/s | ms/completion | distinct times/s | ms/distinct time | age p95 ms | complete p95 ms | p99 ms | worst ms | rAFs in worst gap | displayed/s | canvas p99 ms | canvas gaps >10 ms (%) | dropped | rAF/s | rAF p99 ms'
        : 'Median of 3 · target ms | updates/s | p95 ms | worst ms | gaps >33 ms',
    );
    for (const scene of action === 'auto' ? ['auto'] : ['solo', 'grid']) {
      for (const target of environment.targets) {
        const key = scene + '-' + target;
        const columns = values.unlimited
          ? [
              'completed-per-s',
              'ms-per-completion',
              'distinct-times-per-s',
              'ms-per-distinct-time',
              'age-p95-ms',
              'complete-p95-ms',
              'complete-p99-ms',
              'complete-worst-ms',
              'raf-during-worst-gap',
              'displayed-per-s',
              'p99-ms',
              'canvas-over-10-pct',
              'dropped',
              'raf-per-s',
              'raf-p99-ms',
            ]
          : ['updates-per-s', 'p95-ms', 'worst-ms', 'gaps-over-33ms'];
        console.log(
          key,
          columns.map((metric) => median(samples[key + '-' + metric]).toFixed(1)).join(' | '),
        );
      }
    }
  } else {
    for (const [key, values] of Object.entries(samples))
      console.log(key, median(values).toFixed(3), 'median, n=' + values.length);
  }
  const file = join(dir, Date.now() + '-' + action + '.json');
  writeFileSync(file, JSON.stringify(result, null, 2), { flag: 'wx', mode: 0o600 });
  if (values.csv) {
    const table = file.replace(/\.json$/, '.csv');
    writeFileSync(table, csv, { flag: 'wx', mode: 0o600 });
    console.log(table);
  }
  console.log(commit, file);
}
if (main(import.meta.url)) await run();
