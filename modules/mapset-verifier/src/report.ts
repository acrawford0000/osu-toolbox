import catalog from './catalog.json';
export type ReviewState = {
  view: 'Findings' | 'Timeline' | 'Matrix';
  id: number;
  scope: number;
  check: string;
  search: string;
  level: string;
  untimed: boolean;
};
import type { Difficulty, Issue, Result, Report } from './desktop';
export const modes = ['osu!standard', 'osu!taiko', 'osu!catch', 'osu!mania'];
export const tiers = ['Unclassified', 'Easy', 'Normal', 'Hard', 'Insane', 'Expert', 'Ultra'];
export const levels = ['Error', 'Problem', 'Warning', 'Minor', 'Info'];
export function levelLabel(level: string) {
  return level === 'Minor' ? 'Negligible' : level;
}
export function mode(m: Difficulty) {
  return modes[m.mode] + (m.mode === 3 ? ' ' + m.cs + 'K' : '');
}
export const targets: Record<string, string> = {
  CheckConcurrentLines: 'Concurrent timing points',
  CheckHitSoundConsistency: 'Inconsistent hit sounds between difficulties',
  CheckKiaiUnsnap: 'Kiai timing',
  CheckBeforeLine: 'Slider timing',
  CheckBitrate: 'Audio bitrate',
  CheckUnsnaps: 'Off-grid objects',
  CheckSeven: 'Maximum chord size',
  CheckInconsistentLines: 'Timing across difficulties',
  CheckLowestDiff: 'Lowest difficulty',
  CheckPreview: 'Preview time',
  CheckWrongSnapping: 'Snap consistency',
  CheckScoreOverflow: 'Stable score limit',
  CheckLastNoteHidingBarline: 'Final note hides a barline',
  CheckBarlineUnaffectedBySv: 'Barline before a speed change',
};
export function label(id: string) {
  const s = id.replace(/^Check/, '').replace(/([a-z])([A-Z])/g, '$1 $2');
  return targets[id] ?? s.charAt(0) + s.slice(1).toLowerCase();
}
export const rules = catalog.map((row) => ({
  id: row[0]!,
  category: row[1]!,
  scope: row[2]!,
  modes: row[3]!,
  criteria: row[4]!.split('|').filter(Boolean),
  canBeNegligible: row[5] === 'Minor',
}));
export type Rule = (typeof rules)[number];
const byId = new Map(rules.map((rule) => [rule.id, rule]));
export function rule(id: string) {
  return byId.get(id);
}
export function applies(r: Rule, d: Difficulty | undefined) {
  if (r.scope === 'General') return !d;
  return (
    !!d &&
    (r.modes === 'All' ||
      r.modes.split(',').includes(['Standard', 'Taiko', 'Catch', 'Mania'][d.mode] ?? ''))
  );
}
export function stamp(t: number | null) {
  if (t === null) return 'No time';
  const n = Math.trunc(Math.abs(t));
  return (
    (t < 0 ? '−' : '') +
    String(Math.floor(n / 60000)).padStart(2, '0') +
    ':' +
    String(Math.floor(n / 1000) % 60).padStart(2, '0') +
    ':' +
    String(n % 1000).padStart(3, '0')
  );
}
export function describe(report: Report, i: Issue) {
  return [
    report.maps[i.map ?? -1]?.name ?? 'General',
    i.time === null ? '' : stamp(i.time),
    levelLabel(i.level),
    label(i.check),
    i.message,
  ]
    .filter(Boolean)
    .join(' · ');
}
export function key(report: Report, i: Issue) {
  return JSON.stringify([
    i.check,
    i.file ?? null,
    report.maps[i.map ?? -1]?.file ?? null,
    i.time,
    i.message,
  ]);
}
export const cellKey = (check: string, map: number | null) => check + '@' + (map ?? -1);
export function states(report: Report) {
  return new Map(report.states.map(([id, m, s]) => [cellKey(id, m), s]));
}
export function comparable(a: Result, b: Result) {
  return (
    a.selection.installation === b.selection.installation &&
    a.selection.client === b.selection.client &&
    a.selection.id === b.selection.id
  );
}
export function delta(previous: Result, current: Result) {
  const before = previous.report,
    after = current.report;
  const prior = states(before),
    now = states(after);
  const comparableSet =
    comparable(previous, current) &&
    !before.warnings.length &&
    !after.warnings.length &&
    before.maps.length === after.maps.length &&
    before.maps.every((m) =>
      after.maps.some(
        (d) =>
          d.file === m.file &&
          m.tier === d.tier &&
          m.mode === d.mode &&
          !m.incomplete &&
          !d.incomplete,
      ),
    );
  const safe = (
    row: Issue,
    src: Report,
    dst: Report,
    from: ReturnType<typeof states>,
    to: ReturnType<typeof states>,
  ) => {
    const m =
      row.map === null ? null : dst.maps.findIndex((x) => x.file === src.maps[row.map!]?.file);
    return (
      comparableSet &&
      m !== -1 &&
      from.get(cellKey(row.check, row.map)) === null &&
      to.get(cellKey(row.check, m)) === null
    );
  };
  const remaining = new Map<string, Issue[]>();
  for (const item of before.issues) {
    const id = key(before, item);
    const bucket = remaining.get(id) ?? [];
    bucket.push(item);
    remaining.set(id, bucket);
  }
  const resolved: Issue[] = [],
    added: Issue[] = [],
    unverified: Issue[] = [],
    changed: Issue[] = [],
    improved: Issue[] = [],
    worse: Issue[] = [];
  let unchanged = 0;
  for (const item of after.issues) {
    const was = remaining.get(key(after, item))?.pop();
    if (!safe(item, after, before, now, prior)) unverified.push(item);
    else if (!was) added.push(item);
    else if (was.level === item.level) {
      if (JSON.stringify(was.evidence) === JSON.stringify(item.evidence)) unchanged++;
      else changed.push(item);
    } else (levels.indexOf(was.level) < levels.indexOf(item.level) ? improved : worse).push(item);
  }
  for (const group of remaining.values())
    for (const item of group) {
      if (safe(item, before, after, prior, now)) resolved.push(item);
      else
        unverified.push({
          ...item,
          map:
            item.map === null
              ? null
              : after.maps.findIndex((x) => x.file === before.maps[item.map!]?.file),
        });
    }
  return { resolved, added, unverified, improved, worse, changed, unchanged };
}
export function choose(r: Report) {
  const sorted = r.issues
    .map((i, index) => ({ ...i, index }))
    .sort((a, b) => levels.indexOf(a.level) - levels.indexOf(b.level));
  return sorted[0]?.index ?? -1;
}
