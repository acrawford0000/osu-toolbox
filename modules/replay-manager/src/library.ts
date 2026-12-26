import { matchWords, type IconName } from '@osu-toolbox/ui';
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
export const clients = [
  { value: '', label: 'Both clients' },
  { value: 'stable', label: 'stable' },
  { value: 'lazer', label: 'lazer' },
];
export const allModes = [
  { value: '', label: 'All modes' },
  ...modes.map((label, i) => ({ label, value: String(i) })),
];
export const defaults = {
  query: '',
  installation: '',
  origin: '',
  order: '',
  client: '',
  mode: '',
};
export type Section = (typeof sections)[number];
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
  return attempt.title || attempt.filename || 'Unknown beatmap';
}

export function accuracy(value: number | null) {
  return value === null ? 'Unknown' : value.toFixed(2) + '%';
}

export function results(rows: Recording[], filters: Filters, section: Section) {
  const { query, installation, origin, order, client, mode } = filters;
  const match = matchWords(query);
  const selected = rows.filter((row) => {
    if (section.value === 'favorites' && !row.favorite) return false;
    if (section.value === 'copies' && row.copies.length < 2) return false;
    if (section.value === 'missing' && row.mapAvailable !== false) return false;
    const a = row.attempt;
    if (mode && mode !== String(a.mode)) return false;
    if (
      (installation || origin || client) &&
      !row.copies.some(
        (c) =>
          (!client || c.source === client) &&
          (!origin || origin === c.origin) &&
          (!installation || c.installation === installation),
      )
    )
      return false;
    return (
      !query ||
      match(
        [
          a.title,
          a.artist,
          a.player,
          a.difficulty,
          a.date,
          a.modsDisplay,
          a.filename,
          a.hash,
          ...row.copies.map((c) => c.filename),
        ].join(' '),
      )
    );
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
