import catalog from './catalog.json' with { type: 'json' };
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
  const matches = pair(before.issues, after.issues, [
    (i, old) => JSON.stringify([key(old ? before : after, i), i.level, i.evidence]),
    (i, old) => JSON.stringify([key(old ? before : after, i), i.evidence]),
    (i, old) => key(old ? before : after, i),
    (i, old) => {
      const object = i.message.match(/\bObject #?(\d+)\b/i)?.[1];
      if (i.time === null && !object && !i.file) return null;
      return JSON.stringify([
        i.check,
        i.file ?? null,
        (old ? before : after).maps[i.map ?? -1]?.file,
        object ?? i.time,
      ]);
    },
  ]);
  const resolved: Issue[] = [],
    added: Issue[] = [],
    unverified: Issue[] = [],
    changed: Issue[] = [],
    improved: Issue[] = [],
    worse: Issue[] = [];
  const originals = new Map<Issue, Issue>();
  let unchanged = 0;
  for (const [was, item] of matches) {
    if (!item && was) {
      if (safe(was, before, after, prior, now)) resolved.push(was);
      else unverified.push(was);
    } else if (item) {
      if (!safe(item, after, before, now, prior)) unverified.push(item);
      else if (!was) added.push(item);
      else if (
        was.level === item.level &&
        key(before, was) === key(after, item) &&
        JSON.stringify(was.evidence) === JSON.stringify(item.evidence)
      )
        unchanged++;
      else {
        originals.set(item, was);
        if (was.level === item.level) changed.push(item);
        else (levels.indexOf(was.level) < levels.indexOf(item.level) ? improved : worse).push(item);
      }
    }
  }
  return {
    resolved,
    added,
    unverified,
    improved,
    worse,
    changed,
    unchanged,
    originals,
    comparableSet,
  };
}

// Reserve exact occurrences before pairing edits. Each pass consumes a multiset
// once, including simultaneous notes, duplicate lines and reordered findings.
function pair<T>(before: T[], after: T[], keys: ((item: T, old: boolean) => string | null)[]) {
  const used = new Set<number>();
  const matched = new Map<number, number>();
  for (const identity of keys) {
    const buckets = new Map<string, number[]>();
    for (let i = before.length - 1; i >= 0; i--) {
      if (used.has(i)) continue;
      const k = identity(before[i]!, true);
      if (k === null) continue;
      const ids = buckets.get(k) ?? [];
      ids.push(i);
      buckets.set(k, ids);
    }
    after.forEach((item, i) => {
      if (matched.has(i)) return;
      const k = identity(item, false);
      if (k === null) return;
      const index = buckets.get(k)?.pop();
      if (index !== undefined) {
        used.add(index);
        matched.set(i, index);
      }
    });
  }
  const pairs: [T | undefined, T | undefined][] = after.map((item, i) => [
    before[matched.get(i) ?? -1],
    item,
  ]);
  before.forEach((item, i) => {
    if (!used.has(i)) pairs.push([item, undefined]);
  });
  return pairs;
}

function preciseTime(ms: number) {
  return Number.isInteger(ms) ? stamp(ms) : stamp(ms) + ' (' + ms + ' ms)';
}

function objectType(flags: number) {
  const names: Record<number, string> = { 1: 'Circle', 2: 'Slider', 8: 'Spinner', 128: 'Hold' };
  const type = names[flags & 139] ?? 'Unknown object';
  return (
    type +
    (flags & 4 ? ' · new combo' : '') +
    (flags > 255 ? ' · unknown flags' : '') +
    ' (' +
    flags +
    ')'
  );
}

function hitSound(flags: number) {
  const names = ['Normal', 'Whistle', 'Finish', 'Clap'].filter((_, i) => flags & (1 << i));
  if (flags === 0) names.push('Normal');
  if (flags > 15) names.push('Unknown sound flags');
  return names.join(' + ') + ' (' + flags + ')';
}

export function recordChanges(old: Difficulty, current: Difficulty) {
  if (
    !old.records ||
    !current.records ||
    old.incomplete ||
    current.incomplete ||
    old.mode !== current.mode
  )
    return null;
  const rows: { kind: string; before: string; after: string }[] = [];
  for (const name of ['hits', 'points'] as const) {
    const hit = name === 'hits';
    type Row = (number | boolean)[];
    const pairs = pair<Row>(old.records[name], current.records[name], [
      (row) => JSON.stringify(row),
      (row) => JSON.stringify(hit ? [row[0], row[2], row[3]] : [row[0], row[2]]),
      (row) => (hit ? JSON.stringify([row[0], row[4]]) : null),
      (row) =>
        hit
          ? JSON.stringify([row[2], row[3], row[4], row[5], row[6], row[7]])
          : JSON.stringify(row.slice(1)),
    ]);
    function describeRow(r: Row | undefined) {
      if (!r) return '—';
      const start = preciseTime(Number(r[0]));
      if (hit)
        return [
          start,
          objectType(Number(r[4])),
          '(' + r[2] + ', ' + r[3] + ')',
          hitSound(Number(r[5])),
          r[1] !== r[0] ? 'end ' + preciseTime(Number(r[1])) : '',
          r[6] || r[7] ? r[6] + ' spans · ' + r[7] + ' px' : '',
        ]
          .filter(Boolean)
          .join(' · ');
      return [
        start,
        r[2] ? 'Red' : 'Green',
        'beat ' + r[1],
        'meter ' + r[3],
        'bank ' + r[4] + ' #' + r[5],
        r[6] + '%',
        'effects ' + r[7],
      ].join(' · ');
    }
    for (const [a, b] of pairs) {
      if (a && b && a.every((n, i) => n === b[i])) continue;
      rows.push({
        kind: (!a ? 'Added' : !b ? 'Removed' : 'Changed') + (hit ? ' object' : ' timing point'),
        before: describeRow(a),
        after: describeRow(b),
      });
    }
  }
  return rows;
}
export function choose(r: Report) {
  const sorted = r.issues
    .map((i, index) => ({ ...i, index }))
    .sort((a, b) => levels.indexOf(a.level) - levels.indexOf(b.level));
  return sorted[0]?.index ?? -1;
}
