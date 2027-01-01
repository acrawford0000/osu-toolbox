import {
  matchesPlayed,
  parsePlayedSearch,
  modSelection,
  matchesRecordingMods,
} from '@osu-toolbox/score-queries';
import { matchWords, songTitle, type IconName } from '@osu-toolbox/ui';
import type { Copy, Recording } from './desktop';

export const sections = [
  { value: 'all', label: 'All recordings', icon: 'Layers' },
  { value: 'favorites', label: 'Favorites', icon: 'Star' },
  { value: 'copies', label: 'Multiple copies', icon: 'Copy' },
  { value: 'missing', label: 'Needs beatmap', icon: 'CircleQuestionMark' },
] as const satisfies readonly { value: string; label: string; icon: IconName }[];

export const sources = [
  { value: '', label: 'History & exports' },
  { value: 'history', label: 'Score history' },
  { value: 'exports', label: 'Exports' },
];
export const orders = [
  { value: '', label: 'Newest first' },
  { value: 'oldest', label: 'Oldest first' },
  { value: 'accuracy', label: 'Best accuracy' },
  { value: 'combo', label: 'Highest combo' },
];
export const modes = ['osu!', 'osu!taiko', 'osu!catch', 'osu!mania'];
export const allModes = [
  { value: '', label: 'All modes' },
  ...modes.map((label, i) => ({ label, value: String(i) })),
];
export const defaults = {
  query: '',
  mod: '',
  modMatch: 'contains' as 'contains' | 'exact',
  anyFun: false,
  installation: '',
  origin: '',
  order: '',
  client: '',
  mode: '',
};
export type Section =
  (typeof sections)[number] | { value: `list-${string}`; label: string; id: string };

export function listSection({ id, name }: { id: string; name: string }): Section {
  return { value: `list-${id}`, label: name, id };
}
export type Filters = typeof defaults;

export function sourceLabel(copy: Copy) {
  const client = copy.installation.toLowerCase().startsWith(copy.source.toLowerCase())
    ? []
    : [copy.source];
  return [...client, copy.installation, copy.origin === 'history' ? 'History' : 'Export'].join(
    ' · ',
  );
}

export function title({ attempt }: Recording) {
  return songTitle(attempt) || attempt.filename || 'Unknown beatmap';
}

export function accuracy(value: number | null) {
  return value === null ? 'Unknown' : value.toFixed(2) + '%';
}

export function results(
  rows: Recording[],
  filters: Filters,
  section: Section,
  members?: ReadonlySet<string>,
) {
  const { order, mode } = filters;
  const find = matchingCopy(filters);
  const selected = rows.filter((row) => {
    if (members && !members.has(row.key)) return false;
    if (section.value === 'favorites' && !row.favorite) return false;
    if (section.value === 'copies' && row.copies.length < 2) return false;
    if (section.value === 'missing' && row.mapAvailable !== false) return false;
    const a = row.attempt;
    if (mode && mode !== String(a.mode)) return false;
    return !!find(row);
  });
  return selected.sort((a, b) => {
    const left = a.attempt;
    const right = b.attempt;
    if (order === 'accuracy') {
      const difference = (right.accuracy ?? -1) - (left.accuracy ?? -1);
      if (difference) return difference;
    }
    if (order === 'combo' && right.combo !== left.combo) return right.combo - left.combo;
    if (!left.date !== !right.date) return left.date ? -1 : 1;
    const byDate = left.date.localeCompare(right.date);
    return (order === 'oldest' ? byDate : -byDate) || a.key.localeCompare(b.key);
  });
}

// Match all location constraints and any filename terms on the same occurrence.
export function matchingCopy({
  query,
  installation,
  origin,
  client,
  mod,
  modMatch,
  anyFun,
}: Filters) {
  const { query: words, comparisons } = parsePlayedSearch(query);
  const match = matchWords(words);
  const mods = modSelection(mod, modMatch, anyFun);
  return ({ attempt: a, copies }: Recording) => {
    if (!matchesRecordingMods(a.modsDisplay, mods, a.mode) || !matchesPlayed(a, comparisons))
      return undefined;
    const metadata = words
      ? [
          a.title === a.filename ? '' : a.title,
          a.titleRomanized,
          a.titleReading?.replace(/\s+/g, ''),
          a.artist,
          a.player,
          a.difficulty,
          a.date,
          a.modsDisplay,
          a.hash,
        ].join(' ')
      : '';
    return copies.find(
      (c) =>
        (!client || c.source === client) &&
        (!origin || c.origin === origin) &&
        (!installation || c.installation === installation) &&
        (!words || match(metadata + ' ' + (c.filename ?? ''))),
    );
  };
}

// The native scan already compares complete bytes and emits each path once.
export function appendBatch(found: Map<string, Recording>, rows: Recording[]) {
  for (const row of rows) {
    const previous = found.get(row.key);
    if (!previous) {
      found.set(row.key, { ...row, copies: [...row.copies] });
      continue;
    }
    previous.copies.push(...row.copies);

    if (previous.mapAvailable === null && row.mapAvailable !== null) {
      previous.mapAvailable = row.mapAvailable;
      previous.mapInstallation = row.mapInstallation;
    }
  }
}
