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
import type { Hit, HitDetail, Point, Difficulty, Issue, Result, Report } from './desktop';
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
function pair<T>(
  before: T[],
  after: T[],
  keys: ((item: T, old: boolean) => string | null)[],
  uniqueEdits = false,
) {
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
    // If multiple unmatched chord members share a key, their order cannot tell us
    // which one changed. Only exact occurrences may consume duplicates freely.
    if (uniqueEdits && identity !== keys[0]) {
      const seen = new Set<string>();
      after.forEach((item, i) => {
        if (matched.has(i)) return;
        const key = identity(item, false);
        if (key === null) return;
        if (seen.has(key) || buckets.get(key)?.length !== 1) buckets.delete(key);
        seen.add(key);
      });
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

export type RecordChange = {
  kind: string;
  before: string;
  after: string;
  time?: number;
  section?: string;
};

function indexedHits(hits: Hit[], details?: HitDetail[]) {
  const times = new Set<number>();
  const chords = new Set<number>();
  const shapes = new Set<string>();
  const repeated = new Set<string>();
  const notes = hits.map((hit, index) => {
    const fields = details?.[index];
    let detail = fields;
    if (fields?.[0]) {
      const [path, sample, sounds, banks] = fields;
      // Preserve every segment marker and repeated node, ignoring numeric spelling.
      const curve = path
        .split('|')
        .map((node) => (node.includes(':') ? node.split(':').map(Number).join(':') : node))
        .join('|');
      detail = [curve, sample, sounds, banks];
    }
    const shape = JSON.stringify([hit.slice(2), detail]);
    if (times.has(hit[0])) chords.add(hit[0]);
    if (shapes.has(shape)) repeated.add(shape);
    times.add(hit[0]);
    shapes.add(shape);
    return { hit, index, detail, shape };
  });
  return notes.map((note) => ({
    ...note,
    chord: chords.has(note.hit[0]),
    repeated: repeated.has(note.shape),
  }));
}

type Note = ReturnType<typeof indexedHits>[number];

function pathDifference(path: string, other: string) {
  const nodes = path.split('|');
  const previous = other.split('|');
  const index = nodes.findIndex((node, i) => node !== previous[i]);
  if (index < 0) return 'path ends after ' + (nodes.length - 1) + ' nodes';
  return (
    (index ? 'path node ' + index : 'curve') +
    ' · ' +
    nodes[index] +
    ' (' +
    (nodes.length - 1) +
    ' nodes)'
  );
}

function describeHit(note?: Note, other?: Note) {
  if (!note) return '—';
  const {
    hit: [start, end, x, y, kind, sound, spans, length],
    detail,
    index,
  } = note;
  const [path = '', sample = '', sounds = '', banks = ''] = detail ?? [];
  const [oldPath = '', oldSample = '', oldSounds = '', oldBanks = ''] = other?.detail ?? [];
  const [normal, addition, custom, volume, file] = sample.split(':');
  return [
    preciseTime(start),
    '#' + (index + 1),
    objectType(kind),
    '(' + x + ', ' + y + ')',
    hitSound(sound),
    end !== start ? 'end ' + preciseTime(end) : '',
    spans || length ? spans + ' spans · ' + length + ' px' : '',
    path !== oldPath && path ? pathDifference(path, oldPath) : '',
    sample !== oldSample
      ? sample
        ? 'sample ' +
          (file || 'default') +
          ' · banks ' +
          normal +
          '/' +
          addition +
          ' · index ' +
          custom +
          ' · volume ' +
          (volume === '0' ? 'auto' : volume + '%')
        : 'default sample'
      : '',
    sounds !== oldSounds ? 'edge sounds ' + (sounds || 'default') : '',
    banks !== oldBanks ? 'edge banks ' + (banks || 'default') : '',
  ]
    .filter(Boolean)
    .join(' · ');
}

function objectChanges(
  before: NonNullable<Difficulty['records']>,
  after: NonNullable<Difficulty['records']>,
) {
  const detailed = !!before.details && !!after.details;
  const pairs = pair(
    indexedHits(before.hits, detailed ? before.details : undefined),
    indexedHits(after.hits, detailed ? after.details : undefined),
    [
      (n) => JSON.stringify([n.hit, n.detail]),
      (n) => JSON.stringify([n.hit[0], n.hit[2], n.hit[3]]),
      (n) => (n.chord || n.repeated ? null : n.shape),
      (n) => (n.chord ? null : JSON.stringify([n.hit[0], n.hit[4]])),
    ],
    true,
  );
  const rows: RecordChange[] = [];
  // A gap in either sequence, even an exact match hidden from the table, ends a run.
  let run: { old: Note; current: Note; delta: number }[] = [];
  function finish() {
    if (run.length >= 3) {
      const first = run[0]!,
        last = run[run.length - 1]!;
      const offset = Number(first.delta.toFixed(6));
      const section =
        'Section shift ' +
        (offset > 0 ? '+' : '') +
        offset +
        ' ms · ' +
        run.length +
        ' objects · ' +
        preciseTime(first.old.hit[0]) +
        '–' +
        preciseTime(last.old.hit[0]) +
        ' → ' +
        preciseTime(first.current.hit[0]) +
        '–' +
        preciseTime(last.current.hit[0]);
      for (let i = rows.length - run.length; i < rows.length; i++) rows[i]!.section = section;
    }
    run = [];
  }
  for (const [a, b] of pairs) {
    const delta = a && b ? b.hit[0] - a.hit[0] : 0;
    const last = run.at(-1);
    if (
      detailed &&
      a &&
      b &&
      !a.chord &&
      !b.chord &&
      a.shape === b.shape &&
      Math.abs(delta) >= 0.000001 &&
      Math.abs(b.hit[1] - a.hit[1] - delta) < 0.000001
    ) {
      if (
        last &&
        (a.index !== last.old.index + 1 ||
          b.index !== last.current.index + 1 ||
          Math.abs(delta - run[0]!.delta) >= 0.000001 ||
          a.hit[0] - last.old.hit[0] > 2000)
      )
        finish();
      run.push({ old: a, current: b, delta });
    } else finish();
    if (a && b && !delta && a.hit[1] === b.hit[1] && a.shape === b.shape) continue;
    rows.push({
      kind: !a ? 'Added object' : !b ? 'Removed object' : 'Changed object',
      before: describeHit(a, b),
      after: describeHit(b, a),
      time: b?.hit[0],
    });
  }
  finish();
  return rows;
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
  const rows = objectChanges(old.records, current.records);
  const pairs = pair(old.records.points, current.records.points, [
    (row) => JSON.stringify(row),
    (row) => JSON.stringify([row[0], row[2]]),
    (row) => JSON.stringify(row.slice(1)),
  ]);
  function describePoint(r?: Point) {
    if (!r) return '—';
    return [
      preciseTime(r[0]),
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
      kind: (!a ? 'Added' : !b ? 'Removed' : 'Changed') + ' timing point',
      before: describePoint(a),
      after: describePoint(b),
      time: b?.[0],
    });
  }
  return rows;
}
export function choose(r: Report) {
  const sorted = r.issues
    .map((i, index) => ({ ...i, index }))
    .sort((a, b) => levels.indexOf(a.level) - levels.indexOf(b.level));
  return sorted[0]?.index ?? -1;
}
