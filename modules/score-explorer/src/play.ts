import {
  comparisonModes,
  formatMetric,
  scoreDate,
  type Score,
  type Filters,
} from '@osu-toolbox/score-queries';
import type { IconName } from '@osu-toolbox/ui';

export const modes = [
  { value: '', label: 'All modes' },
  ...comparisonModes.map((label, i) => ({ label, value: String(i) })),
];
export const presets = [
  { value: 'oneMiss', label: '1× miss chokes', icon: 'Crosshair' },
  { value: 'ssChoke', label: 'SS chokes', icon: 'Star' },
  { value: 'fc', label: 'Full combos', icon: 'Trophy' },
  { value: 'ss', label: 'SS scores', icon: 'Sparkles' },
  { value: 'comboChoke', label: 'Combo chokes', icon: 'CircleDashed' },
] satisfies { value: string; label: string; icon: IconName }[];
export const sortOptions = [
  { label: 'Highest PP', value: 'pp' },
  { label: 'Played date', value: 'date' },
  { label: 'Accuracy', value: 'accuracy' },
  { label: 'Stars', value: 'stars' },
  { label: 'PP if FC', value: 'fcPp' },
  { label: 'FC gain', value: 'gain' },
];
export const pp = (v: number | null) => formatMetric(v, 1, '');
export const acc = (v: number | null) => formatMetric(v, 2, '%');
export const sources = (s: Score) => (s.sources?.length ? s.sources.join(' + ') : s.source);
export const combo = (s: Score) => s.combo + (s.maxCombo ? ' / ' + s.maxCombo : '') + '×';
const dateFormatter = new Intl.DateTimeFormat('en-GB', {
  day: '2-digit',
  month: 'short',
  year: 'numeric',
  timeZone: 'UTC',
});
export const day = (s: Score) =>
  scoreDate(s) === '—' ? '—' : dateFormatter.format(new Date(s.date));
export const choices = (values: string[]) => values.map((value) => ({ value, label: value }));
export function reason(error: unknown) {
  return typeof error === 'string'
    ? error
    : 'The operation could not be completed. Please try again.';
}

export type SavedSearch = { name: string; filters: Filters };
export const storage = {
  get(key: string) {
    try {
      return localStorage.getItem('osu-toolbox.explorer.v1.' + key);
    } catch {
      return null;
    }
  },
  set(key: string, value: string) {
    try {
      localStorage.setItem('osu-toolbox.explorer.v1.' + key, value);
      return true;
    } catch {
      return false;
    }
  },
  list<T>(key: string, valid: (value: T) => boolean): T[] {
    try {
      const raw = JSON.parse(this.get(key) ?? '[]');
      return Array.isArray(raw) ? raw.filter(valid) : [];
    } catch {
      return [];
    }
  },
};
