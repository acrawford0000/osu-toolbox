import type { Pair } from './match';

// Only one complete line can reach the clipboard. Keep Bancho credentials and
// free-form chat out of the desk, even when an operator pastes a whole log.
const id = /^[1-9]\d{0,9}$/;
const username = /^[a-zA-Z0-9_ [\]-]{1,40}$/;

export function joinCommand(room: string) {
  return id.test(room) ? '/join #mp_' + room : '';
}

function beatmapID(input: string) {
  if (id.test(input)) return input;
  const match =
    /^https:\/\/osu\.ppy\.sh\/(?:b|beatmaps)\/(\d+)\/?(?:\?[^\s#]*)?$/i.exec(input) ??
    /^https:\/\/osu\.ppy\.sh\/beatmapsets\/\d+#(?:osu|taiko|fruits|mania)\/(\d+)\/?$/i.exec(input);
  const value = match?.[1] ?? '';
  return id.test(value) ? value : '';
}

export const actions = [
  { value: 'settings', label: 'Check room settings' },
  { value: 'ready', label: 'Check player readiness' },
  { value: 'addref', label: 'Add a referee' },
  { value: 'timer', label: 'Start a timer' },
  { value: 'aborttimer', label: 'Cancel countdown' },
  { value: 'start', label: 'Schedule match start' },
  { value: 'map', label: 'Change beatmap' },
  { value: 'move', label: 'Move to slot' },
  { value: 'team', label: 'Assign team' },
  { value: 'invite', label: 'Invite player' },
  { value: 'listrefs', label: 'List referees' },
  { value: 'lock', label: 'Lock slots' },
  { value: 'unlock', label: 'Unlock slots' },
];

export function roomCommand(action: string, target: string, option = '') {
  if (target.length > 512 || /[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/u.test(target)) return '';
  const value = target.trim();
  const player = username.test(value)
    ? value.replaceAll(' ', '_')
    : /^#[1-9]\d{0,9}$/.test(value)
      ? value
      : '';
  switch (action) {
    case 'ready':
      return '!mp settings';
    case 'settings':
    case 'aborttimer':
    case 'listrefs':
    case 'lock':
    case 'unlock':
      return '!mp ' + action;
    case 'timer':
    case 'start':
      return /^[1-9]\d{0,3}$/.test(value) && Number(value) <= 3600
        ? '!mp ' + action + ' ' + value
        : '';
    case 'map': {
      const map = beatmapID(value);
      return map && /^(?:[0-3])?$/.test(option)
        ? '!mp map ' + map + (option ? ' ' + option : '')
        : '';
    }
    case 'move':
      return player && /^(?:[1-9]|1[0-6])$/.test(option) ? '!mp move ' + player + ' ' + option : '';
    case 'team':
      return player && (option === 'blue' || option === 'red')
        ? '!mp team ' + player + ' ' + option
        : '';
    case 'addref':
    case 'invite':
      return player ? '!mp ' + action + ' ' + player : '';
    default:
      return '';
  }
}

type PlayerStatus = { slot: number; name: string; status: string };
type Preview =
  | {
      roster: Pair<string[]>;
      players: PlayerStatus[];
      verified: boolean;
      warning: string;
      beatmapId?: number;
    }
  | { error: string };

export function parseSettings(text: string, room: string, size: number): Preview {
  if (text.length > 16384 || !joinCommand(room) || !Number.isInteger(size) || size < 1 || size > 8)
    return { error: 'Choose a valid room and paste one settings reply up to 16 KiB.' };

  const roster: Pair<string[]> = [Array(size).fill(''), Array(size).fill('')];
  const players: PlayerStatus[] = [];
  const ids = new Set<string>();
  const names = new Set<string>();
  let count: number | undefined;
  let verified = false;
  let beatmapId: number | undefined;
  let mapLines = 0;
  let mismatch = false;
  for (const raw of text.split(/\r?\n/)) {
    if (raw.length > 1024) return { error: 'Paste one settings reply with one slot per line.' };
    const line = raw
      .trim()
      .replace(/^(?:\[?\d\d?:\d\d(?::\d\d)?\]?\s*)?(?:<BanchoBot>|BanchoBot:?)?\s*/i, '');
    if (/^Room name:/i.test(line)) {
      const link = /, History: https:\/\/osu\.ppy\.sh\/(?:community\/matches|mp)\/(\d+)\/?$/i.exec(
        line,
      );
      if (verified || link?.[1] !== room)
        return { error: 'Check the History link and paste one reply from the selected room.' };
      verified = true;
    }
    if (/^Beatmap:/i.test(line)) {
      ++mapLines;
      const value =
        /^Beatmap:\s+https:\/\/osu\.ppy\.sh\/(?:b|beatmaps)\/([1-9]\d{0,9})(?:\s|$)/i.exec(line);
      if (value && Number(value[1]) <= 0xffffffff) beatmapId = Number(value[1]);
    }
    if (/^Players:/i.test(line)) {
      const amount = /^Players:\s*(\d{1,2})$/i.exec(line);
      if (!amount || count !== undefined || Number(amount[1]) > 16)
        return { error: 'Paste one complete Players section.' };
      count = Number(amount[1]);
    }
    if (!/^Slot\b/i.test(line)) continue;
    const row =
      /^Slot +(\d{1,2}) +(Ready|Not Ready|No Map|Playing|Complete) +https:\/\/osu\.ppy\.sh\/(?:u|users)\/([1-9]\d{0,9}) +(.+)$/i.exec(
        line,
      );
    if (!row) return { error: 'Include each Slot line with its player profile link.' };
    const slot = Number(row[1]);
    if (slot < 1 || slot > size * 2)
      return { error: 'Choose enough slots per side for every player.' };
    const suffix = /^(.+?) +\[([^\]]*)\]$/.exec(row[4]!);
    const details =
      suffix &&
      /^(?:$|Host\b|Team (?:Blue|Red)\b|NoFail\b|Easy\b|Hidden\b|HardRock\b|SuddenDeath\b|DoubleTime\b|HalfTime\b|Nightcore\b|Flashlight\b|SpunOut\b|Perfect\b|FadeIn\b|Mirror\b)/i.test(
        suffix[2]!.trim(),
      )
        ? suffix
        : null;
    const name = (details?.[1] ?? row[4]!).trim();
    if (!username.test(name)) return { error: 'Check the player names in the Slot lines.' };
    const side = slot <= size ? 0 : 1;
    const index = (slot - 1) % size;
    const key = name.toLowerCase().replaceAll(' ', '_');
    if (roster[side][index] || ids.has(row[3]!) || names.has(key))
      return { error: 'Check for repeated slots or players.' };
    roster[side][index] = name;
    players.push({ slot, name, status: row[2]!.toLowerCase() });
    ids.add(row[3]!);
    names.add(key);
    const team = /\bTeam (Red|Blue)\b/i.exec(details?.[2] ?? '')?.[1]?.toLowerCase();
    if (team && team !== (side ? 'red' : 'blue')) mismatch = true;
  }
  if (!count || count !== ids.size)
    return { error: 'Include the Players count and every occupied Slot line.' };
  const warning = [
    !verified && 'Check the room ID manually. The History link is missing.',
    mismatch && 'Team colours differ from the slot order. Check the sides before replacing names.',
  ]
    .filter(Boolean)
    .join(' ');
  players.sort((a, b) => a.slot - b.slot);
  const snapshot = { roster, players, verified, warning };
  return verified && mapLines === 1 && beatmapId ? { ...snapshot, beatmapId } : snapshot;
}
