import { playfield } from '@osu-toolbox/module-replay-viewer/playfield';
import type { Frame, Loaded } from '@osu-toolbox/module-replay-viewer/desktop';
import type { Score } from '@osu-toolbox/score-queries';
import { groups, median, revision } from './analysis';

export type Area = { width: number; height: number; x: number; y: number; rotation: number };
export type Period = Area & {
  start: number;
  end: number | null;
  setup: string;
  client: 'stable' | 'lazer';
  profile: number | null;
  observed: number | null;
};
export function belongs(score: Score, p: Period) {
  const t = Date.parse(score.date);
  // Lazer also stores imported legacy plays. Storage alone cannot identify their input setup.
  return (
    score.source === p.client &&
    (p.client === 'lazer' ? score.gameplayLazer === true : !score.gameplayLazer) &&
    t >= p.start &&
    (p.end === null || t < p.end)
  );
}
export function compatible(a: Period, b: Period) {
  return (
    a.setup === b.setup &&
    a.client === b.client &&
    a.profile === b.profile &&
    a.x === b.x &&
    a.y === b.y &&
    a.rotation === b.rotation &&
    Math.abs(a.width / a.height / (b.width / b.height) - 1) < 0.005
  );
}
export function validate(list: Period[]) {
  return (
    Array.isArray(list) &&
    list.length <= 100 &&
    list.every(
      (p, i) =>
        p &&
        ['stable', 'lazer'].includes(p.client) &&
        typeof p.setup === 'string' &&
        p.setup.trim().length > 0 &&
        p.setup.length <= 80 &&
        [p.width, p.height, p.x, p.y, p.rotation, p.start].every(Number.isFinite) &&
        p.width >= 1 &&
        p.height >= 1 &&
        p.width <= 2000 &&
        p.height <= 2000 &&
        Math.abs(p.x) <= 2000 &&
        Math.abs(p.y) <= 2000 &&
        Math.abs(p.rotation) <= 360 &&
        p.start > 0 &&
        p.start <= Date.now() &&
        (p.end === null || (Number.isFinite(p.end) && p.end > p.start && p.end <= Date.now())) &&
        ((p.profile === null && p.observed === null) ||
          (Number.isInteger(p.profile) &&
            p.profile! > 0 &&
            p.profile! <= 32 &&
            p.observed === p.start)) &&
        !list.some(
          (q, j) =>
            j !== i &&
            q &&
            p.client === q.client &&
            p.start < (q.end ?? Infinity) &&
            q.start < (p.end ?? Infinity),
        ),
    )
  );
}
const supported = new Set([
  'NM',
  'NF',
  'EZ',
  'HD',
  'HR',
  'SD',
  'DT',
  'HT',
  'NC',
  'FL',
  'PF',
  'CL',
  'SO',
  'V2',
  'DC',
]);
const allowedBits = 1 | 2 | 8 | 16 | 32 | 64 | 256 | 512 | 1024 | 4096 | 16384 | 536870912;
type Jump = { along: number; side: number; time: number; direction: number };
export type Evidence = {
  score: Score;
  count: number;
  on: number;
  early: number;
  late: number;
  bias: number | null;
  side: number | null;
  over: number;
  under: number;
  directions: { bias: number | null; count: number }[];
};
export function measure(score: Score, { replay: r, beatmap: m }: Loaded): Evidence | null {
  if (
    !m ||
    m.mode !== 0 ||
    score.mode !== 0 ||
    r.mode !== 0 ||
    r.auto ||
    r.lazer?.passed === false ||
    !r.hash ||
    r.hash.toLowerCase() !== revision(score) ||
    !r.player ||
    r.player.trim().toLowerCase() !== score.player.trim().toLowerCase() ||
    Date.parse(r.date) !== Date.parse(score.date) ||
    !Number.isFinite(Date.parse(r.date)) ||
    r.mods !== score.mods ||
    (r.mods & ~allowedBits) !== 0 ||
    r.lazer?.mods?.some((mod) => !supported.has(mod.acronym)) ||
    !(r.rate >= 0.5 && r.rate <= 2)
  )
    return null;
  const field = playfield(m, r),
    radius = field.radius;
  if (!(radius > 0)) return null;
  const presses: Frame[] = [];
  let last = 0;
  for (const f of r.frames) {
    const state = (f[3] & 5 ? 1 : 0) | (f[3] & 10 ? 2 : 0);
    const down = state & ~last;
    if (down) presses.push(f);
    if (down === 3) presses.push(f);
    last = state;
  }
  const jumps: Jump[] = [];
  let pos = 0;
  const window = Math.min(50 * r.rate, 65);
  let previous: Frame | undefined;
  for (const [i, o] of m.objects.entries()) {
    const a = m.objects[i - 1],
      next = m.objects[i + 1];
    const from = previous;
    previous = undefined;
    if (
      o.kind !== 'circle' ||
      (a && o.time - a.end <= 2 * window) ||
      (next && next.time - o.time <= 2 * window)
    )
      continue;
    while (pos < presses.length && presses[pos]![0] < o.time - window) pos++;
    const f = presses[pos];
    if (!f || f[0] > o.time + window || (presses[pos + 1]?.[0] ?? Infinity) <= o.time + window)
      continue;
    const x = field.x(o.x, i),
      y = field.y(o.y, i);
    const ex = (f[1] - x) / radius,
      ey = (f[2] - y) / radius;
    if (Math.hypot(ex, ey) <= 1) previous = f;
    if (!a || !from || Math.hypot(ex, ey) > 1.5) continue;
    const gap = (o.time - a.time) / r.rate;
    if (gap < 115 || gap > 480) continue;
    // Use target centres, never fit a direction through the measured endpoint.
    const dx = x - field.x(a.x, i - 1),
      dy = y - field.y(a.y, i - 1),
      distance = Math.hypot(dx, dy);
    if (distance < 4 * radius) continue;
    jumps.push({
      along: (ex * dx + ey * dy) / distance,
      side: Math.abs(ex * dy - ey * dx) / distance,
      time: (f[0] - o.time) / r.rate,
      direction: Math.abs(dx) >= Math.abs(dy) ? (dx > 0 ? 0 : 1) : dy > 0 ? 2 : 3,
    });
  }
  if (!jumps.length) return null;
  const on = jumps.filter((j) => Math.abs(j.time) <= 16);
  return {
    score,
    count: jumps.length,
    on: on.length,
    early: jumps.filter((j) => j.time < -16).length,
    late: jumps.filter((j) => j.time > 16).length,
    bias: median(on.map((j) => j.along)),
    side: median(on.map((j) => j.side)),
    over: on.filter((j) => j.along > 0.2).length,
    under: on.filter((j) => j.along < -0.2).length,
    directions: [0, 1, 2, 3].map((direction) => {
      const errors = on.filter((j) => j.direction === direction).map((j) => j.along);
      return { bias: median(errors), count: errors.length };
    }),
  };
}
export function summarize(rows: Evidence[]) {
  const relevant = rows.filter((row) => row.on >= 6 && row.bias !== null);
  const byMap = [...groups(relevant, (r) => revision(r.score)).values()];
  const offsets = byMap.map((g) => median(g.map((r) => r.bias!))!);
  const bias = median(offsets);
  const days = [...groups(relevant, (r) => r.score.date.slice(0, 10)).values()];
  const sum = (key: 'early' | 'late' | 'on' | 'under' | 'over') =>
    rows.reduce((n, r) => n + r[key], 0);
  const sign = Math.sign(bias ?? 0);
  const enough =
    byMap.length >= 5 &&
    days.length >= 3 &&
    byMap.reduce((n, g) => n + Math.min(20, Math.max(...g.map((r) => r.on))), 0) >= 60;
  // A translation can look like overshoot on a one-way chart. A scale
  // tendency must survive reversal and agree across well-sampled directions.
  const directions = [0, 1, 2, 3].map((i) => {
    const support = byMap.map((g) => g.map((r) => r.directions[i]!).filter((d) => d.count >= 2));
    const medians = support.filter((g) => g.length).map((g) => median(g.map((d) => d.bias!))!);
    return medians.length >= 3 ? median(medians) : null;
  });
  const supported = directions.filter((d): d is number => d !== null);
  const consistent =
    enough &&
    Math.abs(bias!) >= 0.25 &&
    offsets.filter((v) => v * sign >= 0.2).length >= 0.8 * offsets.length &&
    days.every((g) => median(g.map((r) => r.bias!))! * sign >= 0.15) &&
    supported.length >= 3 &&
    supported.every((d) => d * sign >= 0.12) &&
    median(relevant.map((r) => r.side!))! < 0.4;
  return {
    bias,
    directions,
    maps: byMap.length,
    days: days.length,
    early: sum('early'),
    late: sum('late'),
    on: sum('on'),
    over: sum('over'),
    under: sum('under'),
    direction: consistent ? sign : 0,
    side: median(relevant.map((r) => r.side!)),
    enough,
  };
}
