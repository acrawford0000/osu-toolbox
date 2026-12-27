import type { Pair } from './match';

export function numericId(input: string) {
  return /^[1-9]\d{0,9}$/.test(input) && Number(input) <= 4294967295 ? Number(input) : 0;
}

export function roomId(input: string, lazer: boolean) {
  const raw = input.trim();
  const ref = lazer
    ? /^(?:https:\/\/osu\.ppy\.sh\/multiplayer\/rooms\/|osu:\/\/room\/)(\d+)\/?$/i
    : /^(?:https:\/\/osu\.ppy\.sh\/(?:community\/matches|mp)\/|#mp_)(\d+)\/?$/i;
  return numericId(ref.exec(raw)?.[1] ?? raw);
}

export type History = { name: string; ended: boolean; seats: { name: string; slot: number }[] };
export type Roster = Pair<string[]>;
export function fromHistory(history: History, size: number): Roster | null {
  if (!history.seats.length || history.seats.some((p) => p.slot >= size * 2)) return null;
  const players: Roster = [Array<string>(size).fill(''), Array<string>(size).fill('')];
  for (const p of history.seats) players[p.slot < size ? 0 : 1][p.slot % size] = p.name;
  return players;
}

export type Referee = {
  roomId: number;
  session: number;
  name: string;
  locked: boolean;
  beatmapId: number | null;
  players: { userId: number; team: 'red' | 'blue' | null; status: string }[];
};

export type Action =
  | { type: 'timer' | 'start'; seconds: number }
  | { type: 'stopTimer' | 'stopCountdown' | 'abort' }
  | { type: 'beatmap'; beatmapId: number; rulesetId: number }
  | { type: 'lock'; locked: boolean }
  | { type: 'move'; userId: number; team: 'red' | 'blue' }
  | { type: 'invite' | 'addReferee'; userId: number };

export function lineup(room: Referee, names: Record<number, string>): Roster | null {
  const teams: Roster = [[], []];
  for (const p of room.players) {
    if (p.status.toLowerCase() === 'spectating') continue;
    if (!p.team) return null;
    teams[p.team === 'red' ? 0 : 1].push(names[p.userId] || '#' + p.userId);
  }
  return teams.every((t) => t.length > 0 && t.length <= 16) ? teams : null;
}
export function errorText(error: unknown) {
  return typeof error === 'string' ? error : 'Open the desktop app and try again.';
}
