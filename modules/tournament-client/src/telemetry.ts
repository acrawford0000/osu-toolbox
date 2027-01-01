import type { Pair } from './match';

type Player = { name: string; score?: number; pp?: number };
export type Telemetry = {
  totals: Pair<number> | null;
  players: Pair<Player[]>;
  chat: string[];
  song: string;
  revision?: string;
  stats: string;
  room: string;
  teams: Pair<string>;
  identified: boolean;
};

// Only project fields used by the desk. A tosu V2 frame also includes private
// profile information, local paths and other data unrelated to this match.
type Frame = {
  room?: { roomID?: number };
  beatmap?: {
    checksum?: string;
    artist?: string;
    title?: string;
    version?: string;
    stats?: { stars?: { total?: number }; bpm?: { common?: number } };
  };
  tourney?: {
    team?: { left?: string; right?: string };
    scoreVisible?: boolean;
    totalScore?: { left?: number; right?: number };
    clients?: {
      team?: string;
      user?: { name?: string };
      play?: { playerName?: string; score?: number; pp?: { current?: number } };
    }[];
    chat?: { name?: string; message?: string }[];
  };
};

function text(value: unknown, limit: number) {
  return typeof value === 'string' ? value.slice(0, limit).replace(/\s+/g, ' ').trim() : '';
}

function score(value: unknown): value is number {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0 && value < 1e12;
}

function project(frame: Frame): Telemetry | null {
  const tourney = frame?.tourney;
  if (!tourney) return null;
  const players: Telemetry['players'] = [[], []];
  if (Array.isArray(tourney.clients)) {
    for (const client of tourney.clients.slice(0, 32)) {
      if (client?.team !== 'left' && client?.team !== 'right') continue;
      const play = client.play;
      const name = text(client.user?.name, 40) || text(play?.playerName, 40);

      const player: Player = { name };
      if (score(play?.score)) player.score = play.score;
      const pp = play?.pp?.current;
      // lazer reports zero for unsupported live estimates.
      if (typeof pp === 'number' && pp >= 0.05 && pp < 1e6) player.pp = Math.round(pp * 10) / 10;
      players[client.team === 'left' ? 0 : 1].push(player);
    }
  }

  const chat: string[] = [];
  if (Array.isArray(tourney.chat)) {
    for (const line of tourney.chat.slice(-12)) {
      const message = text(line?.message, 240);
      if (message) chat.push([text(line.name, 40), message].filter(Boolean).join(': '));
    }
  }
  const teams: Pair<string> = [text(tourney.team?.left, 40), text(tourney.team?.right, 40)];
  const id = frame.room?.roomID;
  const identified = score(id) && id > 0;
  const room = identified
    ? 'Room ' + id
    : teams.length === 2 && teams.every(Boolean)
      ? 'Names ' + teams.join(' vs ')
      : '';
  const { left, right } = tourney.totalScore ?? {};
  const visible = tourney.scoreVisible === true;
  // The idle stable response contains two zero totals even with no tournament manager.
  if (!room && !chat.length && !players.flat().some((p) => p.name) && !visible) return null;
  const totals: Telemetry['totals'] = visible && score(left) && score(right) ? [left, right] : null;

  const map = frame.beatmap;
  const title = [text(map?.artist, 64), text(map?.title, 96)].filter(Boolean).join(' – ');
  const difficulty = text(map?.version, 64);
  const song = title && difficulty ? title + ' [' + difficulty + ']' : title;
  const stars = map?.stats?.stars?.total;
  const bpm = map?.stats?.bpm?.common;
  const stats = [
    typeof stars === 'number' && stars > 0 && stars < 100 ? stars.toFixed(2) + '★' : '',
    typeof bpm === 'number' && bpm > 0 && bpm < 10000 ? Math.round(bpm) + ' BPM' : '',
  ]
    .filter(Boolean)
    .join(' · ');
  const revision =
    identified && typeof map?.checksum === 'string' && /^[a-f0-9]{32}$/i.test(map.checksum)
      ? map.checksum.toLowerCase()
      : undefined;
  return { totals, players, chat, song, stats, room, teams, identified, revision };
}

export function listen(update: (frame: Telemetry | null, status: string, closed: boolean) => void) {
  let socket: WebSocket | undefined;
  let stopped = false;
  let pending: ReturnType<typeof setTimeout> | undefined;
  let latest: Telemetry | null = null;
  let expiry = setTimeout(() => finish('No response from tosu.'), 5000);

  function stop() {
    stopped = true;
    clearTimeout(expiry);
    clearTimeout(pending);
    latest = null;
    if (socket) {
      socket.onmessage = socket.onclose = socket.onerror = null;
      socket.close();
    }
  }

  function finish(status: string) {
    if (stopped) return;
    stop();
    update(null, status, true);
  }

  try {
    socket = new WebSocket('ws://127.0.0.1:24050/websocket/v2');
  } catch {
    queueMicrotask(() => finish('Could not connect to tosu.'));
    return stop;
  }
  socket.onerror = socket.onclose = () => finish('tosu disconnected.');
  socket.onmessage = ({ data }) => {
    if (typeof data !== 'string' || data.length > 2_000_000) {
      finish('Unsupported tosu message.');
      return;
    }
    try {
      const next = project(JSON.parse(data));
      // Report room boundaries before throttling, even a one-frame disconnect.
      if (latest && (!next || latest.room !== next.room)) {
        clearTimeout(pending);
        pending = undefined;
        update(null, 'Waiting for tournament data.', false);
      }
      latest = next;
    } catch {
      finish('Invalid tosu message.');
      return;
    }
    clearTimeout(expiry);
    expiry = setTimeout(() => finish('tosu stopped updating.'), 5000);
    // Coalesce updates without retaining the raw packet between draws.
    pending ??= setTimeout(() => {
      pending = undefined;
      update(latest, latest ? 'tosu connected.' : 'Waiting for tournament data.', false);
    }, 100);
  };
  return stop;
}
