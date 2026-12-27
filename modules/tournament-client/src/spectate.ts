import type { Beatmap, Replay, Skin } from '@osu-toolbox/module-replay-viewer/spectator';
import type { Pair } from './match';
import type { Slot } from './stage';

export type Renderer = typeof import('@osu-toolbox/module-replay-viewer/spectator');
export type Approved = { hash: string; map: Beatmap; skin: Skin; render: Renderer };
type Packet = Pick<Replay, 'hash' | 'mode' | 'mods' | 'rate' | 'score' | 'frames'> & {
  client: 'stable' | 'lazer';
  seq: number;
  pp: number | null;
};

function within(n: unknown, min: number, max: number): n is number {
  return typeof n === 'number' && n >= min && n <= max;
}

// The remote peer can supply numbers only. It cannot select a local path or start a lookup.
export function decode(data: unknown): Packet | null {
  if (typeof data !== 'string' || data.length > 8192) return null;
  try {
    const p = JSON.parse(data) as Packet;
    if (
      !p ||
      !Number.isSafeInteger(p.seq) ||
      p.seq < 1 ||
      typeof p.hash !== 'string' ||
      !/^[a-f0-9]{32}$/.test(p.hash) ||
      (p.mode !== 0 && p.mode !== 1) ||
      (p.client !== 'stable' && p.client !== 'lazer') ||
      !Number.isInteger(p.mods) ||
      !within(p.mods, 0, 0x7fffffff) ||
      !within(p.rate, 0.1, 4) ||
      !Number.isSafeInteger(p.score) ||
      !within(p.score, 0, 1e12) ||
      (p.pp !== null && !within(p.pp, 0, 1e6)) ||
      !Array.isArray(p.frames) ||
      !p.frames.length ||
      p.frames.length > 64
    )
      return null;
    let time = -60000;
    for (const frame of p.frames) {
      if (!Array.isArray(frame) || frame.length !== 4) return null;
      const [t, x, y, k] = frame;
      if (
        !within(t, time, 86400000) ||
        !within(x, 0, 512) ||
        !within(y, 0, 384) ||
        !Number.isInteger(k) ||
        !within(k, 0, 15)
      )
        return null;
      time = t;
    }
    return p;
  } catch {
    return null;
  }
}

export class Stream {
  private sequence = 0;
  private arrived = -Infinity;
  private latest = -Infinity;
  private play?: Replay;
  private ctx?: CanvasRenderingContext2D;
  private painted = -Infinity;
  private skin?: Skin;
  private windowStart = 0;
  private messages = 0;
  score = 0;
  pp?: number;
  get hash() {
    return this.play?.hash;
  }
  get mode() {
    return this.play?.mode;
  }
  get client() {
    return this.play?.version === 0 ? 'stable' : 'lazer';
  }
  get mods() {
    return this.play?.mods ?? 0;
  }
  get surface() {
    return this.ctx?.canvas;
  }

  clear() {
    this.play = undefined;
    this.ctx = undefined;
    this.skin = undefined;
    this.arrived = this.latest = this.painted = -Infinity;
  }
  receive(data: unknown, now: number) {
    if (now - this.windowStart >= 1000) {
      this.windowStart = now;
      this.messages = 0;
    }
    if (++this.messages > 180 || data === 'stop') {
      this.clear();
      return;
    }
    const p = decode(data);
    if (!p) {
      this.clear();
      return;
    }
    if (p.seq <= this.sequence) return;
    this.sequence = p.seq;
    const { hash, mode, rate, mods, score, client, frames } = p;
    const version = client === 'stable' ? 0 : 30_000_000;
    const last = frames[frames.length - 1]![0];
    const r = this.play;
    if (
      !r ||
      r.hash !== hash ||
      r.mods !== mods ||
      r.mode !== mode ||
      r.version !== version ||
      r.rate !== rate ||
      last < this.latest - 300 ||
      last > this.latest + 1500
    ) {
      this.clear();
      this.play = {
        hash,
        mode,
        mods,
        rate,
        version,
        score,
        frames: [],
        live: true,
        player: '',
        date: '',
        combo: 0,
        accuracy: null,
        misses: 0,
      };
    }
    if (last <= this.latest) return;
    // The renderer caches key transitions by replay identity. Each packet publishes a new snapshot.
    const buffer = this.play!.frames.slice();
    for (const f of frames) if (f[0] > this.latest) buffer.push(f);
    while (buffer.length > 256 || buffer[0]![0] < last - 2000) buffer.shift();
    this.play = { ...this.play!, score, frames: buffer };
    this.arrived = now;
    this.latest = last;
    this.score = score;
    this.pp = p.pp ?? undefined;
  }

  // Short playout delay interpolates between received samples, never beyond them.
  draw(now: number, approved?: Approved, width = 960) {
    if (now - this.arrived > 1000 && this.play) this.clear();
    const replay = this.play;
    if (!replay || !approved || replay.hash !== approved.hash || replay.mode !== approved.map.mode)
      return false;
    if (!this.ctx) {
      const canvas = document.createElement('canvas');
      canvas.width = width;
      canvas.height = (width * 9) / 16;
      this.ctx = canvas.getContext('2d') ?? undefined;
      if (!this.ctx) return false;
    }
    const time = Math.max(
      replay.frames[0]![0],
      this.painted,
      this.latest - Math.max(0, 120 - now + this.arrived) * replay.rate,
    );
    if (this.painted !== time || this.skin !== approved.skin) {
      approved.render.paint(this.ctx, {
        time,
        replay,
        map: approved.map,
        second: null,
        skin: approved.skin,
        colors: ['#ffcf65', '#85e8ff'],
        trails: true,
        showFlashlight: true,
        showHidden: true,
        cursorSize: 1.6,
      });
      this.painted = time;
      this.skin = approved.skin;
    }
    return true;
  }
}

export function combined(players: Pair<Slot[]>): Pair<number> | null {
  if (!players.flat().every((s) => s.play)) return null;
  const total = (team: Slot[]) => team.reduce((n, p) => n + p.play!.score, 0);
  return [total(players[0]), total(players[1])];
}
