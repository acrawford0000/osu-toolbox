// Adapted from osu-score-explorer src/lib/model.ts (GPL-3.0). See THIRD_PARTY_NOTICES.md.
export const modes = ['osu!', 'osu!taiko', 'osu!catch', 'osu!mania'] as const;
type Client = 'stable' | 'lazer';

/** Wire format of osu_scores::Score. The dialog never returns a filesystem path. */
export interface Score {
  id: string;
  player: string;
  date: string;
  mode: 0 | 1 | 2 | 3;
  title: string;
  artist: string;
  titleRomanized: string | null;
  artistRomanized: string | null;
  difficulty: string;
  mapper: string;
  mods: number;
  modsDisplay: string;
  n300: number;
  n100: number;
  n50: number;
  nGeki: number;
  nKatu: number;
  misses: number;
  combo: number;
  maxCombo: number | null;
  rawScore: number;
  accuracy: number | null;
  fc: boolean;
  ss: boolean;
  stars: number | null;
  pp: number | null;
  fcPp: number | null;
  source: Client;
  sources: Client[];
  gameplayLazer: boolean;
  calculator: 'rosu' | 'lazer';
}

const flags =
  'NF EZ TD HD HR SD DT RX HT NC FL AT SO AP PF 4K 5K 6K 7K 8K FI RD CN TP 9K CO 1K 3K 2K V2 MR ??'.split(
    ' ',
  );
export function mods(s: Score) {
  if (s.modsDisplay.trim()) return s.modsDisplay;
  // Nightcore includes Double Time. Perfect includes Sudden Death.
  return (
    flags
      .filter(
        (_, i) => s.mods & (1 << i) && !(i === 6 && s.mods & 512) && !(i === 5 && s.mods & 16384),
      )
      .join('') || 'NM'
  );
}

export function judgments(s: Score) {
  const counts: [string, number][] =
    s.mode === 3
      ? [
          ['MAX', s.nGeki],
          ['300', s.n300],
          ['200', s.nKatu],
          ['100', s.n100],
          ['50', s.n50],
        ]
      : s.mode === 2
        ? [
            ['Fruits', s.n300],
            ['Droplets', s.n100],
            ['Tiny droplets', s.n50],
            ['Tiny droplet misses', s.nKatu],
          ]
        : s.mode === 1
          ? [
              ['300', s.n300],
              ['100', s.n100],
            ]
          : [
              ['300', s.n300],
              ['100', s.n100],
              ['50', s.n50],
            ];
  counts.push(['Misses', s.misses]);
  return counts;
}

export const presets = [
  { value: '', label: 'All plays' },
  { value: 'miss', label: '1× miss' },
  { value: 'combo', label: 'Combo chokes' },
  { value: 'near', label: 'SS chokes' },
  { value: 'fc', label: 'Full combos' },
  { value: 'ss', label: 'SS plays' },
];
function qualifies(s: Score, preset: string) {
  switch (preset) {
    case 'miss':
      return s.misses === 1;
    case 'combo':
      return !s.misses && !s.fc && s.maxCombo !== null && s.combo < s.maxCombo;
    case 'near': {
      const imperfect =
        s.misses +
        (s.mode === 2
          ? s.nKatu
          : s.n100 + (s.mode === 1 ? 0 : s.n50) + (s.mode === 3 ? s.nKatu : 0));
      return !s.ss && imperfect === 1;
    }
    case 'fc':
      return s.fc;
    case 'ss':
      return s.ss;
    default:
      return true;
  }
}

export const defaults = { query: '', player: '', mode: '', client: '', result: '', order: 'date' };
export function indexScores(scores: Score[]) {
  return scores.map((score) => ({
    score,
    time: Date.parse(score.date),
    search: [
      score.artist,
      score.artistRomanized,
      score.title,
      score.titleRomanized,
      score.mapper,
      score.difficulty,
      score.player,
      mods(score),
    ]
      .join(' ')
      .normalize('NFKC')
      .toLowerCase(),
  }));
}
type Row = ReturnType<typeof indexScores>[number];

export function ordered(rows: Row[], key: string) {
  const value = (r: Row) =>
    key === 'pp' ? (r.score.pp ?? -1) : key === 'accuracy' ? (r.score.accuracy ?? -1) : r.time;
  return [...rows].sort((a, b) => value(b) - value(a) || b.time - a.time);
}

export function matching(rows: Row[], f: typeof defaults) {
  const words = f.query.normalize('NFKC').trim().toLowerCase().split(/\s+/);
  return rows.filter(
    ({ score: s, search }) =>
      (!f.mode || String(s.mode) === f.mode) &&
      (!f.player || s.player === f.player) &&
      (!f.client || s.sources.some((client) => client === f.client)) &&
      qualifies(s, f.result) &&
      words.every((word) => search.includes(word)),
  );
}

export function summary(rows: Row[]) {
  let known = 0,
    sum = 0,
    fc = 0,
    best: number | null = null,
    ppKnown = 0;
  for (const { score } of rows) {
    if (score.accuracy !== null) {
      known++;
      sum += score.accuracy;
    }
    if (score.fc) fc++;
    if (score.pp !== null) {
      ppKnown++;
      best = Math.max(best ?? 0, score.pp);
    }
  }
  return { count: rows.length, known, fc, ppKnown, best, average: known ? sum / known : null };
}
export function months(rows: Row[]) {
  const groups = new Map<string, Row[]>();
  for (const row of rows) {
    const month = Number.isFinite(row.time)
      ? new Date(row.time).toISOString().slice(0, 7)
      : 'Unknown';
    const group = groups.get(month);
    if (group) group.push(row);
    else groups.set(month, [row]);
  }
  return [...groups.keys()]
    .sort()
    .reverse()
    .map((month) => ({ month, ...summary(groups.get(month) ?? []) }));
}

export function percent(value: number | null) {
  return value === null ? '—' : value.toFixed(2) + '%';
}
export function points(value: number | null) {
  return value === null ? '—' : value.toFixed(1);
}
export function utc(time: number) {
  return Number.isFinite(time)
    ? new Date(time).toISOString().slice(0, 16).replace('T', ' ')
    : 'Unknown';
}
