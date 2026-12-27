// tosu's regular feed contains paths, profiles and chat. Never retain the source packet.
// Only the fields selected here can cross the player link.
type Reading = {
  game?: { focused?: boolean; paused?: boolean };
  state?: { number?: number };
  client?: string;
  beatmap?: { checksum?: string; time?: { live?: number } };
  play?: {
    mode?: { number?: number };
    mods?: { number?: number; rate?: number };
    score?: number;
    pp?: { current?: number };
  };
};
type Point = [number, number];
type Sample = [number, number, number, number];
type Snapshot = {
  time: number;
  hash: string;
  client: 'stable' | 'lazer';
  mode: 0 | 1;
  mods: number;
  rate: number;
  score: number;
  pp: number | null;
};

function within(value: unknown, max: number, min = 0): value is number {
  return typeof value === 'number' && min <= value && value <= max;
}

function gameplay(data: Reading): Snapshot | null {
  if (data?.game?.focused !== true || data.game.paused !== false || data.state?.number !== 2)
    return null;
  const { client, beatmap, play } = data;
  const hash = beatmap?.checksum;
  const time = beatmap?.time?.live;
  const mode = play?.mode?.number;
  const mods = play?.mods?.number;
  const rate = play?.mods?.rate;
  const score = play?.score;
  const pp = play?.pp?.current;
  if (
    (client !== 'stable' && client !== 'lazer') ||
    (mode !== 0 && mode !== 1) ||
    typeof hash !== 'string' ||
    !/^[0-9a-fA-F]{32}$/.test(hash) ||
    !within(time, 86_400_000, -60_000) ||
    !Number.isInteger(mods) ||
    !within(mods, 0x7fffffff) ||
    !within(rate, 4, 0.1) ||
    !Number.isSafeInteger(score) ||
    !within(score, 1e12)
  )
    return null;
  return {
    time,
    hash: hash.toLowerCase(),
    client,
    mode,
    mods,
    rate,
    score,
    pp: within(pp, 1e6) ? pp : null,
  };
}

type Key = { isPressed?: boolean };
type Input = { keys?: { k1?: Key; k2?: Key; m1?: Key; m2?: Key } };
function mask(data: Input, taiko: boolean) {
  const { k1, k2, m1, m2 } = data?.keys ?? {};
  if ([k1, k2, m1, m2].some((key) => typeof key?.isPressed !== 'boolean')) return null;
  // Taiko's four independent drum actions must not synthesize mouse clicks.
  return (
    (k1?.isPressed ? (taiko ? 4 : 5) : 0) |
    (k2?.isPressed ? (taiko ? 8 : 10) : 0) |
    (m1?.isPressed ? 1 : 0) |
    (m2?.isPressed ? 2 : 0)
  );
}

const endpoint = 'ws://127.0.0.1:24050/websocket/v2';
const stale = 750;

// One sender per paired channel. Start and stop affect consent, never replay sequence numbers.
export function playerSender(
  channel: Pick<RTCDataChannel, 'readyState' | 'bufferedAmount'> & { send(data: string): void },
  cursor: (stable: boolean) => Promise<Point | null>,
  status: (message: string, active: boolean) => void,
) {
  let sequence = 0;
  let end: (() => void) | undefined;

  function start() {
    if (end || channel.readyState !== 'open') return;
    const sockets: WebSocket[] = [];
    let expired: ReturnType<typeof setInterval>;
    let current: Snapshot | null = null;
    let since = 0;
    let sent = false;
    let sampling = false;
    let pending: Sample[] = [];
    let statusText = '';

    function report(message: string) {
      if (statusText === message) return;
      statusText = message;
      status(message, true);
    }

    function clear(message: string) {
      current = null;
      pending = [];
      if (sent && channel.readyState === 'open') channel.send('stop');
      sent = false;
      report(message);
    }

    function finish(message: string) {
      if (end !== stop) return;
      end = undefined;
      clearInterval(expired);
      for (const socket of sockets) {
        socket.onmessage = socket.onclose = socket.onerror = null;
        socket.close();
      }
      current = null;
      pending = [];
      if (channel.readyState === 'open') channel.send('stop');
      status(message, false);
    }
    function stop() {
      finish('Sharing stopped.');
    }
    end = stop;

    const waiting = 'Waiting for focused osu! or osu!taiko gameplay.';
    function confirm(next: Snapshot | null) {
      const previous = current;
      const now = performance.now();
      if (!next) {
        clear(waiting);
        return;
      }
      if (
        !previous ||
        now - since > stale ||
        next.hash !== previous.hash ||
        next.mode !== previous.mode ||
        next.mods !== previous.mods ||
        next.rate !== previous.rate ||
        next.client !== previous.client ||
        next.time < previous.time ||
        next.time - previous.time > 1500
      ) {
        clear('Waiting for fresh inputs.');
      } else if (next.time === previous.time) {
        clear(waiting);
        return;
      } else if (pending.length) {
        // Map precise events to the two confirmed game clocks. A late IPC result
        // belongs to the previous batch and can never enter the next play.
        const elapsed = Math.max(now - since, 0.001);
        const frames = pending.map(([at, x, y, keys]) => [
          Math.min(
            next.time,
            Math.round(previous.time + ((next.time - previous.time) * (at - since)) / elapsed),
          ),
          x,
          y,
          keys,
        ]);
        frames[frames.length - 1]![0] = next.time;
        if (channel.readyState !== 'open' || channel.bufferedAmount > 32_768) {
          finish('Operator link stalled. Check the connection and start sharing again.');
          return;
        }
        const { hash, mode, mods, rate, client, score, pp } = next;
        channel.send(
          JSON.stringify({ seq: ++sequence, hash, mode, mods, rate, client, score, pp, frames }),
        );
        sent = true;
        report(mode === 0 ? 'Sharing osu! gameplay.' : 'Sharing osu!taiko gameplay.');
      } else {
        clear('Waiting for fresh inputs.');
      }
      pending = [];
      current = next;
      since = now;
    }

    async function precise(keys: number | null) {
      const game = current;
      if (!game) return;
      const now = performance.now();
      if (keys === null || now - since > stale) {
        clear(waiting);
        return;
      }
      if (sampling) return;
      let point: Point | null = [256, 192];
      if (game.mode === 0) {
        sampling = true;
        try {
          point = await cursor(game.client === 'stable');
        } catch {
          if (game === current)
            finish('Pointer unavailable. Use a supported desktop and try again.');
          return;
        } finally {
          sampling = false;
        }
        if (game !== current) return;
        if (!Array.isArray(point) || !within(point[0], 512) || !within(point[1], 384)) {
          clear('Use fullscreen on the primary display and keep osu! focused.');
          return;
        }
      }
      if (pending.length === 64) pending.shift();
      pending.push([now, Math.round(point[0]), Math.round(point[1]), keys]);
    }

    function disconnected() {
      const host = globalThis.location?.hostname ?? 'tauri.localhost';
      finish(`Check that local tosu is running and allows ${host}. Then start sharing again.`);
    }

    function connect(url: string, consume: (packet: unknown) => void) {
      const socket = new WebSocket(url);
      sockets.push(socket);
      socket.onerror = socket.onclose = disconnected;
      socket.onmessage = ({ data }) => {
        try {
          if (typeof data !== 'string' || data.length > 2_000_000) throw new Error();
          consume(JSON.parse(data));
        } catch {
          disconnected();
        }
      };
    }

    report('Connecting to local tosu…');
    try {
      connect(endpoint, (packet) => confirm(gameplay(packet as Reading)));
      connect(
        endpoint + '/precise',
        (packet) => void precise(mask(packet as Input, current?.mode === 1)),
      );
      expired = setInterval(() => {
        if (current && performance.now() - since > stale) clear('Waiting for fresh tosu data.');
      }, 100);
    } catch {
      disconnected();
    }
  }

  return { start, stop: () => end?.() };
}
