import type { Result, Difficulty } from './desktop';
import { levels } from './report';

export const snapshotKey = 'mapset-verifier.snapshots.v1';
export const limit = 12;
const maxUnits = 2_000_000; // UTF-16 code units across all sets
export type Snapshot = { id: string; date: number; data: Result };
export type Archive = { items: Snapshot[]; damaged: boolean; unavailable: boolean };

const string = (x: unknown) => typeof x === 'string';
const count = (x: number) => Number.isSafeInteger(x) && x >= 0;
function validMap(m: Difficulty) {
  if (
    !m ||
    ![m.file, m.name, m.revision, m.creator].every(string) ||
    !m.file ||
    ![m.objects, m.timing, m.mode, m.tier, m.inferred].every(count) ||
    m.mode > 3 ||
    m.tier > 6 ||
    ![m.cs, m.ar, m.od, m.hp, m.duration].every(Number.isFinite) ||
    typeof m.incomplete !== 'boolean'
  )
    return false;
  const rows = m.records;
  if (rows === undefined) return true;
  return (
    !!rows &&
    Array.isArray(rows.hits) &&
    rows.hits.length === m.objects &&
    (rows.details === undefined ||
      (Array.isArray(rows.details) &&
        rows.details.length === rows.hits.length &&
        rows.details.every((detail, i) => {
          const slider = !!((rows.hits[i]?.[4] ?? 0) & 2);
          if (detail === null) return !slider;
          if (
            !Array.isArray(detail) ||
            detail.length !== 4 ||
            !detail.every((field) => string(field) && field.length <= 16384)
          )
            return false;
          const [path, sample, sounds, banks] = detail;
          return (
            (slider ? /^[LBPC](?:\||$)/.test(path) : !path && !sounds && !banks) &&
            (!sample || /^(?:-?\d+:){4}[^:]*$/.test(sample)) &&
            (sounds === 'inherit' || /^[\d|]*$/.test(sounds)) &&
            /^[\d:|]*$/.test(banks)
          );
        }))) &&
    Array.isArray(rows.points) &&
    rows.points.length === m.timing &&
    rows.hits.every(
      (row) =>
        Array.isArray(row) &&
        row.length === 8 &&
        row.every(Number.isFinite) &&
        [row[4], row[5], row[6]].every((n) => count(n) && n <= 0xffffffff),
    ) &&
    rows.points.every(
      (row) =>
        Array.isArray(row) &&
        row.length === 8 &&
        row.every((n, i) => (i === 2 ? typeof n === 'boolean' : Number.isFinite(n))),
    )
  );
}

// Decode only as a comparison baseline. Native grants, run IDs, artwork and media are never restored.
function decode(entry: Snapshot): Snapshot | null {
  try {
    const {
      id,
      date,
      data: { selection: s, report: r },
    } = entry;
    if (
      !string(id) ||
      !id ||
      !count(date) ||
      date > 8.64e15 ||
      ![s.id, s.title, s.installation, r.artist, r.title].every(string) ||
      !s.id ||
      !s.installation ||
      !['stable', 'lazer'].includes(s.client) ||
      !Array.isArray(r.maps) ||
      !r.maps.length ||
      r.maps.length > 512 ||
      !r.maps.every(validMap) ||
      new Set(r.maps.map((m) => m.file)).size !== r.maps.length ||
      !Array.isArray(r.warnings) ||
      !r.warnings.every(string)
    )
      return null;
    const scope = (m: number | null) => m === null || (count(m) && m < r.maps.length);
    const seen = new Set<string>();
    if (
      !Array.isArray(r.states) ||
      !r.states.every((row) => {
        if (
          !Array.isArray(row) ||
          row.length !== 3 ||
          !string(row[0]) ||
          !scope(row[1]) ||
          !(row[2] === null || string(row[2]))
        )
          return false;
        const key = JSON.stringify(row.slice(0, 2));
        if (seen.has(key)) return false;
        seen.add(key);
        return true;
      }) ||
      !Array.isArray(r.issues) ||
      !r.issues.every(
        (i) =>
          scope(i.map) &&
          string(i.check) &&
          string(i.message) &&
          (i.file == null || string(i.file)) &&
          levels.includes(i.level) &&
          (i.time === null || Number.isFinite(i.time)) &&
          Array.isArray(i.evidence) &&
          i.evidence.every((row) => Array.isArray(row) && row.every(string)),
      )
    )
      return null;
    return { id, date, data: { selection: s, report: { ...r, files: [] }, run: 0, artwork: null } };
  } catch {
    return null;
  }
}

export function readArchive(): Archive {
  const items: Snapshot[] = [];
  let raw;
  try {
    raw = localStorage.getItem(snapshotKey);
  } catch {
    return { items, unavailable: true, damaged: false };
  }
  if (raw === null) return { items, unavailable: false, damaged: false };
  try {
    const entries = raw.length <= maxUnits && JSON.parse(raw);
    if (Array.isArray(entries) && entries.length <= limit) {
      for (const entry of entries) {
        const item = decode(entry);
        if (item && !items.some((x) => x.id === item.id)) items.push(item);
      }
      return { items, unavailable: false, damaged: items.length !== entries.length };
    }
  } catch {
    /* Keep the original until explicit repair. */
  }
  return { items, unavailable: false, damaged: true };
}

export function changeArchive(action: Result | 'repair' | 'clear' | { remove: string }) {
  const current = readArchive();
  if (current.unavailable)
    throw new Error('Local storage is unavailable. Allow storage and retry.');
  if (current.damaged && action !== 'repair' && action !== 'clear')
    throw new Error('Repair saved snapshots before making changes.');
  const items = current.items;
  if (action === 'clear') items.length = 0;
  else if (typeof action !== 'string') {
    if ('remove' in action) {
      const index = items.findIndex((item) => item.id === action.remove);
      if (index >= 0) items.splice(index, 1);
    } else {
      if (items.length >= limit)
        throw new Error('Snapshot limit reached. Delete a saved snapshot in Settings and retry.');
      const entry = decode({ id: crypto.randomUUID(), date: Date.now(), data: action });
      if (!entry) throw new Error('This report cannot be saved safely.');
      items.unshift(entry);
    }
  }
  const raw = JSON.stringify(
    items.map(({ id, date, data: { selection, report } }) => {
      const { id: set, title, client, installation } = selection;
      const { artist, title: name, maps, issues, states, warnings } = report;
      return {
        id,
        date,
        data: {
          selection: { id: set, title, client, installation },
          report: { artist, title: name, maps, issues, states, warnings },
        },
      };
    }),
  );
  if (raw.length > maxUnits)
    throw new Error(
      'Snapshot storage would exceed 2 million characters. Existing saves are unchanged.',
    );
  try {
    if (items.length) localStorage.setItem(snapshotKey, raw);
    else localStorage.removeItem(snapshotKey);
  } catch {
    throw new Error('Could not update local storage. Check available space and retry.');
  }
  return { items, unavailable: false, damaged: false };
}
