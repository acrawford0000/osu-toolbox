export const key = 'osu-toolbox.tournament-client.v1';
export const formats = ['1', '3', '5', '7', '9', '11', '13', '15'];
export const layouts = ['Horizontal', 'Stacked', 'Score strip'];
export type Side = 0 | 1;
export type Pair<T> = [T, T];
export type Round = { title: string; scores: Pair<string> };
export type Match = {
  names: Pair<string>;
  best: string;
  started: boolean;
  swapped: boolean;
  paused: boolean;
  layout: string;
  rounds: Round[];
  draft: Round;
};
export function blank(title = ''): Round {
  return { title, scores: ['', ''] };
}
export function fresh(layout = 'Horizontal'): Match {
  return {
    names: ['', ''],
    best: '5',
    started: false,
    swapped: false,
    paused: false,
    layout,
    rounds: [],
    draft: blank(),
  };
}
export function validNames(names: Pair<string>) {
  return (
    names.every((n) => n.trim() && n.length <= 40) &&
    names[0].trim().toLowerCase() !== names[1].trim().toLowerCase()
  );
}
export function score(s: string) {
  return /^\d{1,12}$/.test(s);
}
export function winner(r: Round): Side | null {
  const [a, b] = [Number(r.scores[0]), Number(r.scores[1])] as const;
  return a === b ? null : a > b ? 0 : 1;
}
export function series(m: Match) {
  const points: Pair<number> = [0, 0];
  const target = (Number(m.best) + 1) / 2;
  let champion: Side | null = null;
  let map = 1;
  const rows = m.rounds.map((r, index) => {
    if (champion !== null) throw Error('A later result follows a deciding map.');
    const side = winner(r);
    const row = { ...r, side, map, index };
    if (side !== null) {
      points[side]++;
      if (points[side] === target) champion = side;
      else map++;
    }
    return row;
  });
  return { points, target, champion: champion as Side | null, map, rows };
}
// Export only confirmed results, in chronological order. Never serialize
// the match itself: it contains the current private draft and UI settings.
export function resultReport(m: Match, result: ReturnType<typeof series>, order: Pair<Side>) {
  return {
    bestOf: Number(m.best),
    pointsToWin: result.target,
    teams: order.map((id) => ({ name: m.names[id], points: result.points[id] })),
    winner: result.champion === null ? null : m.names[result.champion],
    results: result.rows.map(({ map, title, scores, side }) => ({
      map,
      title,
      scores: order.map((id) => Number(scores[id])),
      winner: side === null ? null : m.names[side],
    })),
  };
}

export function snapshot(m: Match) {
  if (!m.started) return null;
  const { points, target, champion, map, rows } = series(m);
  const last = rows.at(-1);
  const order: Pair<Side> = m.swapped ? [1, 0] : [0, 1];
  return {
    teams: order.map((id) => ({
      id,
      name: m.names[id],
      points: points[id],
      total: last ? Number(last.scores[id]).toLocaleString('en-US') : '',
    })),
    lastResult: last ? { map: last.map, title: last.title, winner: last.side } : null,
    layout: m.layout,
    best: m.best,
    target,
    phase: champion !== null ? m.names[champion] + ' wins' : m.paused ? 'Intermission' : 'Live',
    next: champion !== null ? 'Final' : (last?.side === null ? 'Replay map ' : 'Map ') + map,
    detail: last
      ? ['Map ' + last.map, last.title, last.side === null ? 'Tie' : m.names[last.side] + ' won']
          .filter(Boolean)
          .join(' · ')
      : '',
  };
}
export type Board = NonNullable<ReturnType<typeof snapshot>>;
function pair(v: unknown): v is Pair<string> {
  return (
    Array.isArray(v) && v.length === 2 && v.every((n) => typeof n === 'string' && n.length <= 128)
  );
}
function isRound(r: Round, done: boolean) {
  return (
    r &&
    typeof r.title === 'string' &&
    r.title.length <= 128 &&
    pair(r.scores) &&
    (!done || r.scores.every(score))
  );
}
export function restore(raw: string): Match {
  const m: Match = JSON.parse(raw);
  if (
    !m ||
    !pair(m.names) ||
    !formats.includes(m.best) ||
    !layouts.includes(m.layout) ||
    ![m.started, m.swapped, m.paused].every((v) => typeof v === 'boolean') ||
    !Array.isArray(m.rounds) ||
    !m.rounds.every((r) => isRound(r, true)) ||
    !isRound(m.draft, false) ||
    (m.started ? !validNames(m.names) : m.rounds.length || m.paused) ||
    (series(m).champion !== null && m.paused)
  )
    throw Error('Invalid match');
  return m;
}
