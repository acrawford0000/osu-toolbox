import {
  comparisonKey,
  importedPlayerKey,
  scoreMods,
  tagLabel,
  type PatternEntry,
  type Score,
} from '@osu-toolbox/score-queries';

export type Scope = { player: string; mode: string; sample: string };
export function median(values: number[]) {
  if (!values.length) return null;
  const sorted = values.slice().sort((a, b) => a - b),
    mid = sorted.length >> 1;
  return (sorted[mid]! + sorted[(sorted.length - 1) >> 1]!) / 2;
}
export const revision = (s: Score) => s.mapHash.toLowerCase();
const exact = (s: Score) => /^[\da-f]{32}$/.test(revision(s));
export function sample(scores: Score[], scope: Scope) {
  const rows = scores.filter(
    (s) => s.mode === Number(scope.mode) && importedPlayerKey(s) === scope.player,
  );
  rows.sort((a, b) => b.date.localeCompare(a.date) || a.id.localeCompare(b.id));
  if (scope.sample === 'recent') return rows.slice(0, 200);
  if (scope.sample !== 'best') return rows;
  const best = new Map<string, Score>();
  for (const s of rows) {
    if (!exact(s) || s.pp === null || !Number.isFinite(s.pp)) continue;
    const previous = best.get(revision(s));
    if (!previous || previous.pp! < s.pp) best.set(revision(s), s);
  }
  return [...best.values()].sort((a, b) => b.pp! - a.pp!).slice(0, 200);
}
function misses(s: Score) {
  const n =
    s.n300 +
    s.n100 +
    s.misses +
    (s.mode === 1 ? 0 : s.n50) +
    (s.mode >= 2 ? (s.nKatu ?? 0) : 0) +
    (s.mode === 3 ? (s.nGeki ?? 0) : 0);
  return n > 0 ? (1000 * s.misses) / n : null;
}
export function groups<T>(items: T[], key: (item: T) => string) {
  const result = new Map<string, T[]>();
  for (const item of items) {
    const k = key(item);
    if (!result.has(k)) result.set(k, []);
    result.get(k)!.push(item);
  }
  return result;
}
const valid = (n: number | null): n is number => n !== null && Number.isFinite(n);
function matched(scores: Score[]) {
  // Each revision contributes once to the reference for its exact mod configuration.
  const comparisons = new Map<Score, number>();
  const eligible = scores.filter(
    (s) =>
      exact(s) &&
      valid(s.accuracy) &&
      valid(s.stars) &&
      s.stars > 0 &&
      !(s.mods & (128 | 2048 | 8192 | 8388608)) &&
      !/RX|AP|AT|CN|AS|\?/.test(scoreMods(s)),
  );
  for (const bucket of groups(
    eligible,
    (s) => Math.floor(s.stars! * 2) + ':' + comparisonKey({ ...s, mapHash: '', id: 'group' }),
  ).values()) {
    const maps = groups(bucket, revision);
    if (maps.size < 6) continue;
    const baseline = median(
      [...maps.values()].map((rows) => median(rows.map((s) => s.accuracy!))!),
    )!;
    for (const row of bucket) comparisons.set(row, row.accuracy! - baseline);
  }
  return comparisons;
}
export function analyze(scores: Score[], tags: PatternEntry[], scope: Scope) {
  const plays = sample(scores, scope),
    labels = new Map<string, PatternEntry>();
  for (const t of tags) {
    const key = t.revision.toLowerCase();
    if (t.mode === Number(scope.mode) && t.tags.length && labels.get(key)?.source !== 'community')
      labels.set(key, t);
  }
  const tagged = new Map<string, Score[]>();
  for (const s of plays) {
    const tags = exact(s) ? labels.get(revision(s))?.tags : undefined;
    for (const key of new Set(tags ?? ['unknown'])) {
      if (!tagged.has(key)) tagged.set(key, []);
      tagged.get(key)!.push(s);
    }
  }
  const comparisons = matched(plays);
  const skills = [...tagged]
    .map(([key, rows]) => {
      const maps = groups(rows.filter(exact), revision);
      const mapMedian = (fn: (s: Score) => number | null) =>
        [...maps.values()].map((group) => median(group.map(fn).filter(valid))).filter(valid);
      const deltas = mapMedian((s) => comparisons.get(s) ?? null),
        delta = median(deltas);
      const consistent =
        delta !== null &&
        deltas.filter((n) => Math.sign(n) === Math.sign(delta)).length >= deltas.length * 0.65;
      const community = [...maps.keys()].filter(
        (k) => labels.get(k)?.source === 'community',
      ).length;
      const finding =
        key === 'unknown'
          ? 'Untagged'
          : deltas.length < 5
            ? 'Limited'
            : !consistent || Math.abs(delta!) < 0.5
              ? 'Mixed'
              : delta! > 0
                ? 'Strength'
                : 'Practice';
      const confidence =
        deltas.length < 5 ? 'Sparse' : deltas.length >= 12 && community >= 6 ? 'Moderate' : 'Low';
      return {
        key,
        label: key === 'unknown' ? 'Untagged' : tagLabel(key),
        rows,
        maps: maps.size,
        community,
        delta,
        matched: deltas.length,
        confidence,
        finding,
        accuracy: median(mapMedian((s) => s.accuracy)),
        missRate: median(mapMedian(misses)),
      };
    })
    .sort(
      (a, b) =>
        Number(a.key === 'unknown') - Number(b.key === 'unknown') ||
        b.matched - a.matched ||
        b.maps - a.maps ||
        a.label.localeCompare(b.label),
    );
  const dates = plays.map((s) => s.date.slice(0, 10)).sort();
  return {
    plays,
    skills,
    labels,
    maps: new Set(plays.filter(exact).map(revision)).size,
    unknown: tagged.get('unknown')?.length ?? 0,
    dates: [dates[0], dates.at(-1)],
  };
}
export type Report = ReturnType<typeof analyze>;
export type Skill = Report['skills'][number];
