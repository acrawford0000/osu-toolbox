import type { Replay } from './model.ts';
import type { Playfield } from './playfield.ts';
import { taikoWindows } from './drum.ts';

export type Grade = 0 | 1 | 2 | 3 | 4 | 5;
export type Windows = {
  perfect: number;
  great: number;
  good: number;
  ok: number;
  meh: number;
  miss: number;
};

// Apply the decoder's estimate only when grading. Keep input consumption,
// inspection errors and event ordering on the original exported clock.
export function inputOffset(replay: Replay, index: number) {
  const us = replay.inputOffsets?.[index];
  return replay.version >= 30_000_000 && typeof us === 'number' && Math.abs(us) < 500
    ? us / 1000
    : 0;
}

export function classic(replay: Replay) {
  return replay.version < 30_000_000 || !!replay.lazer?.mods?.some((m) => m.acronym === 'CL');
}

// ppy/osu#33882 first shipped on tachyon 2025.702 and lazer 2025.710.
// The replay format number spans both sets of windows. The earliest format
// predates the client_version field and used the original fractional ranges.
export function legacyLazerWindows(replay: Replay) {
  if (replay.version < 30_000_000) return false;
  const build = replay.lazer?.client_version;
  if (typeof build !== 'string') return replay.version === 30_000_000;
  const match = /^(\d{4})\.(\d{3,4})\.\d+(?:-([\w-]+))?$/.exec(build);
  if (!match) return false;
  const cutoff = match[3] === 'tachyon' ? 702 : 710;
  return Number(match[1]) * 10000 + Number(match[2]) < 20250000 + cutoff;
}

export function classicSlider(replay: Replay) {
  const cl = replay.lazer?.mods?.find((m) => m.acronym === 'CL');
  // Both stable scoring systems judge the complete slider at its tail.
  // ScoreV2 additionally caps that judgement using the head timing.
  return cl ? cl.settings?.no_slider_head_accuracy !== false : classic(replay);
}

// All deltas are map milliseconds. Mania compensates for rate, whereas
// osu! and taiko use the same map-time windows at different playback rates.
export function windows(field: Playfield, replay: Replay, rate = replay.rate): Windows {
  const { od } = field;
  const fractional = legacyLazerWindows(replay);
  if (replay.mode === 3) {
    // ManiaHitWindows divides speed by the difficulty multiplier.
    // Multiplying by its reciprocal loses a millisecond for EZ+HT at OD8.
    const scale = rate / (replay.mods & 16 ? 1.4 : replay.mods & 2 ? 1 / 1.4 : 1);
    const mania = (n: number) => (fractional ? n * scale : Math.floor(n * scale) + 0.5);
    const legacy = !fractional && classic(replay) && !(replay.mods & (1 << 29));
    // Preserve the client's interpolation order. At OD9, subtracting
    // 1.1 * 4 from 19.4 would round just below the 15 ms boundary.
    const perfect = legacy ? 16 : 19.4 + ((od - 5) / 5) * (od <= 5 ? -3 : 13.9 - 19.4);
    return {
      perfect: mania(perfect),
      great: mania(64 - 3 * od),
      good: mania(97 - 3 * od),
      ok: mania(127 - 3 * od),
      meh: mania(151 - 3 * od),
      miss: mania(188 - 3 * od),
    };
  }
  const base = (n: number) => (fractional ? n : Math.floor(n) - 0.5);
  if (replay.mode === 1) {
    const { great, ok } = taikoWindows(od, fractional);
    return {
      perfect: -1,
      great,
      good: -1,
      ok,
      meh: ok,
      // Stable includes its outer miss boundary but excludes OK/Great.
      miss:
        replay.version < 30000000
          ? Math.floor(od <= 5 ? 135 - 8 * od : 120 - 5 * od)
          : base(od <= 5 ? 135 - 8 * od : 120 - 5 * od),
    };
  }
  return {
    perfect: -1,
    great: base(80 - 6 * od),
    good: -1,
    ok: base(140 - 8 * od),
    meh: base(200 - 10 * od),
    miss: 400,
  };
}

export function grade(w: Windows, delta: number): Grade {
  const ms = Math.abs(delta);
  if (ms <= w.perfect) return 5;
  if (ms <= w.great) return 3;
  if (ms <= w.good) return 4;
  if (ms <= w.ok) return 2;
  return ms <= w.meh ? 1 : 0;
}

// Stable ScoreV1 judges the LN once using both absolute errors. ScoreV2
// and lazer instead have a separate judgement on each end of the hold.
export function holdGrade(w: Windows, head: number, release: number): Grade {
  const start = Math.abs(head),
    sum = start + Math.abs(release);
  for (const [result, limit] of [
    [5, Math.floor(w.perfect) * 1.2],
    [3, Math.floor(w.great) * 1.1],
    [4, Math.floor(w.good)],
    [2, Math.floor(w.ok)],
  ] as const) {
    if (start <= limit && sum <= 2 * limit) return result;
  }
  return 1;
}

export function points(mode: number, result: Grade, modern = false) {
  if (mode === 2) return result ? 1 : 0;
  if (mode === 1) return result === 3 ? 1 : result === 2 ? 0.5 : 0;
  if (mode === 3 && modern) return [0, 50, 100, 300, 200, 305][result]! / 305;
  return [0, 50, 100, 300, 200, 300][result]! / 300;
}
