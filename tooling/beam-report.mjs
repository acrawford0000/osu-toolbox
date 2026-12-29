// Summarize whole trial windows. Never join inter-trial gaps.
import { readFileSync, readdirSync, writeFileSync, existsSync } from 'node:fs';
import { join } from 'node:path';
import { main } from './work-files.mjs';
import { gridStats, unlimitedStats } from './grid-metrics.mjs';

const read = (path) => JSON.parse(readFileSync(path, 'utf8'));
const sort = (a, b) => a - b;
const round = (n) => Math.round(1000 * n) / 1000;
function median(nums) {
  const values = nums.toSorted(sort);
  const i = Math.floor(values.length / 2);
  return round(values.length % 2 ? values[i] : (values[i - 1] + values[i]) / 2);
}

export function summarize(runs, count) {
  const rows = runs.map((run) => {
    const { commits, start, end, frames } = run;
    const stats = unlimitedStats(run, count);
    if (
      commits?.length !== run.counters.displayed ||
      !commits.every(
        (p, i) =>
          Number.isFinite(p[2]) &&
          p[2] >= -1 &&
          p[0] >= start &&
          p[0] <= end &&
          (!i || p[1] >= commits[i - 1][1]),
      ) ||
      frames.some((f) => f.length !== commits.length)
    )
      throw Error('Missing or inconsistent presentation samples');
    const canvas = frames.map((f) => gridStats(f, start, end));
    const posted = gridStats(
      commits.map((c) => c[0]),
      start,
      end,
    );
    const commitAge = commits.map((p) => p[2]).sort(sort);
    const delta = run.completed.slice(1).map((p, i) => p - run.completed[i]);
    return {
      sets: stats['completed-per-s'],
      unique: stats['distinct-times-per-s'],
      gap95: stats['complete-p95-ms'],
      gap99: stats['complete-p99-ms'],
      worst: stats['complete-worst-ms'],
      age50: stats['age-p50-ms'],
      age95: stats['age-p95-ms'],
      commit99: posted.p99,
      commitWorst: posted.worst,
      commitOver10Pct: posted.over10Pct,
      commitRate: stats['displayed-per-s'],
      commitAge50: median(commitAge),
      commitAge95: commitAge[Math.ceil(0.95 * commitAge.length) - 1],
      canvas99: Math.max(...canvas.map((c) => c.p99)),
      canvasWorst: Math.max(...canvas.map((c) => c.worst)),
      canvasOver10Pct: Math.max(...canvas.map((c) => c.over10Pct)),
      over144Pct: (100 * delta.filter((d) => d > 1000 / 144).length) / delta.length,
      over360Pct: (100 * stats['over-360-budget']) / delta.length,
      over480Pct: (100 * stats['over-480-budget']) / delta.length,
      callbacks: gridStats(run.callbacks, start, end).rate,
    };
  });
  return {
    trials: rows.length,
    completed: runs.reduce((s, r) => s + r.completed.length, 0),
    presented: runs.reduce((s, r) => s + r.commits.length, 0),
    discarded: runs.reduce((s, r) => s + r.counters.dropped, 0),
    ...Object.fromEntries(
      Object.keys(rows[0]).map((k) => [
        k,
        k === 'worst' || k === 'canvasWorst' || k === 'commitWorst'
          ? round(Math.max(...rows.map((r) => r[k])))
          : median(rows.map((r) => r[k])),
      ]),
    ),
  };
}

// Relative chart skew of the two newest visible canvas sets. Check only the
// common observed interval, after both windows have published at least once.
export function skew(main, grid) {
  const values = [];
  grid.runs.forEach((r, i) => {
    const other = main.runs[i];
    if (r.trial !== other.trial || r.target !== other.target) throw Error('Unpaired seeks');
    let j = -1;
    for (const [when, time] of r.commits) {
      const t = when + grid.timeOrigin - main.timeOrigin;
      if (t > other.end) break;
      while (j + 1 < other.commits.length && other.commits[j + 1][0] <= t) j++;
      if (j >= 0) values.push(Math.abs(time - other.commits[j][1]));
    }
  });
  if (!values.length) throw Error('No overlapping commits');
  values.sort(sort);
  return {
    n: values.length,
    p50: median(values),
    p95: round(values[Math.ceil(0.95 * values.length) - 1]),
    max: round(values.at(-1)),
  };
}

export function report(dir) {
  const groups = new Map();
  let identity, solo;
  for (const name of readdirSync(dir).sort()) {
    if (name !== 'solo' && !/^(540|455)-\d+-[AB]$/.test(name)) continue;
    const path = join(dir, name);
    const { environment: e, sha256 } = read(join(path, 'summary.json'));
    const key = name.slice(0, 3) + name.at(-1);
    const tag = JSON.stringify([
      sha256,
      e.fixture,
      e.backgroundDigest,
      !!e.artwork,
      e.skinDigests,
      e.browser,
      e.targets,
      e.solo.adapter,
      !!e.continuous,
    ]);
    if (identity && identity !== tag) throw Error('Mismatched builds, environments or fixtures');
    identity = tag;
    const [main, grid] = read(join(path, 'raw.json'));
    const expected = e.continuous ? 1 : 12;
    if (
      !e.matchedSizes ||
      main.count !== 1 ||
      main.workers !== 1 ||
      main.runs.length !== expected ||
      e.frameMode !== 'unlimited' ||
      main.runs.some(
        (r) =>
          r.renderers[0] !== 'WebGPU' ||
          r.commits.some((c) => c[3] !== !!e.mainLayer) ||
          (e.continuous && r.end - r.start < 30000),
      )
    )
      throw Error('Unexpected main workload');
    if (name === 'solo') {
      if (grid || e.beam) throw Error('Unexpected solo workload');
      solo = { main: summarize(main.runs, 1), mainLayer: !!e.mainLayer };
      continue;
    }
    const beam = name.endsWith('B');
    if (
      !!e.beam !== beam ||
      e.grid.adapter !== e.solo.adapter ||
      grid.count !== 4 ||
      grid.workers !== (beam ? 1 : 4) ||
      grid.runs.length !== expected ||
      grid.runs.some(
        (r) => r.renderers.some((t) => t !== 'WebGPU') || (e.continuous && r.end - r.start < 30000),
      ) ||
      grid.runs.some((r) => r.commits.some((c) => c[3] !== beam))
    )
      throw Error('Unexpected viewer workload');
    if (!groups.has(key))
      groups.set(key, {
        depth: e.beam,
        layers: !!e.layers,
        mainLayer: !!e.mainLayer,
        artwork: !!e.artwork,
        main: [],
        grid: [],
        skew: [],
      });
    const group = groups.get(key);
    if (group.depth !== e.beam || group.layers !== !!e.layers || group.mainLayer !== !!e.mainLayer)
      throw Error('Mixed queue depths or layer strategies');
    group.main.push(...main.runs);
    group.grid.push(...grid.runs);
    group.skew.push(skew(main, grid));
    if (existsSync(join(path, 'live.json'))) group.live = name;
  }
  if (!groups.size) throw Error('No linked trials');
  const results = {};
  for (const [key, { depth, layers, mainLayer, artwork, main, grid, skew, live }] of groups) {
    const windows = { main: summarize(main, 1), grid: summarize(grid, 4) };
    const targets = Object.fromEntries(
      [...new Set(grid.map((r) => r.target))].map((t) => [
        t,
        summarize(
          grid.filter((r) => r.target === t),
          4,
        ),
      ]),
    );
    results[key] = { depth, layers, mainLayer, artwork, ...windows, skew, targets };
    if (live && key.endsWith('B')) {
      const reference = groups.get(key.slice(0, 3) + 'A')?.live;
      if (reference) {
        const base = read(join(dir, reference, 'live.json'));
        const candidate = read(join(dir, live, 'live.json'));
        if (
          base.length !== 6 ||
          candidate.length !== 6 ||
          base.some(
            ({ time, beam, main }, i) =>
              beam !== false ||
              time !== candidate[i].time ||
              candidate[i].beam !== true ||
              main?.time !== time ||
              main.beam !== false ||
              candidate[i].main?.time !== time ||
              candidate[i].main.beam !== mainLayer,
          )
        )
          throw Error('Missing live comparison');
        const mismatches = [];
        for (const [i, { time }] of base.entries())
          for (const j of [0, 1, 2, 3, 'main']) {
            const file = i + '-' + time + '-' + j + '.png';
            if (
              !readFileSync(join(dir, reference, file)).equals(readFileSync(join(dir, live, file)))
            )
              mismatches.push(file);
          }
        const repeated = (run) => {
          const first = base[0].time;
          if (first !== base.at(-1).time) throw Error('Missing repeated seek');
          return [0, 1, 2, 3, 'main'].filter((tile) => {
            const image = (i) =>
              readFileSync(join(dir, run, i + '-' + first + '-' + tile + '.png'));
            return !image(0).equals(image(base.length - 1));
          });
        };
        results[key].live = {
          compared: base.length * 5,
          nonidenticalPngs: mismatches,
          changedOnReturn: { control: repeated(reference), candidate: repeated(live) },
        };
      }
    }
  }
  if (solo) results.solo = solo;
  return results;
}
if (main(import.meta.url)) {
  const dir = process.argv[2];
  const results = report(dir);
  writeFileSync(join(dir, 'comparison.json'), JSON.stringify(results, null, 2) + '\n');
  for (const [key, data] of Object.entries(results))
    console.log(key, JSON.stringify(data.grid ?? data.main), data.live ?? '');
}
