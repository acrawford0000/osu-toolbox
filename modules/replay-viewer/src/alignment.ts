import { lastEnd } from './clock.ts';
import type { Beatmap, Viewer } from './model.ts';

export type Alignment = {
  duration: number;
  a: number[];
  b: number[];
  suggestion: number;
  confidence: 'same audio' | 'matched' | 'uncertain' | 'unavailable';
};

// B chart time = transport time + shift. Compare short-term changes rather
// than absolute loudness, which varies across encodes of the same song.
export function estimateOffset(a: number[], b: number[], duration: number) {
  const n = Math.min(a.length, b.length);
  const step = duration / n;
  const limit = Math.min(Math.floor(n * 0.38), Math.floor(30000 / step));
  if (n < 100 || !Number.isFinite(step) || step <= 0) return null;
  function whiten(values: number[]) {
    const out = new Float32Array(n);
    let average = 0;
    for (let i = 0; i < n; i++) {
      const v = Math.sqrt(values[i] ?? 0);
      average += (v - average) * 0.12;
      out[i] = v - average;
    }
    return out;
  }
  const x = whiten(a),
    y = whiten(b);
  function score(k: number, stride: number, lo = 0, hi = n) {
    let ab = 0,
      aa = 0,
      bb = 0;
    for (let i = Math.max(-k, lo); i < Math.min(n - k, hi); i += stride) {
      const u = x[i]!,
        v = y[i + k]!;
      ab += u * v;
      aa += u * u;
      bb += v * v;
    }
    return Math.min(aa, bb) > 0.001 ? ab / Math.sqrt(aa * bb) : 0;
  }
  // Bounded by 60k bins. Sample all lags sparsely and verify the best
  // few at full resolution. Exclude adjacent bins from the runner-up.
  const stride = Math.max(1, Math.ceil(n / 1100));
  const ranked = [];
  for (let k = -limit; k <= limit; k++) ranked.push({ k, value: score(k, stride) });
  ranked.sort((l, r) => r.value - l.value);
  const fine = ranked
    .slice(0, 16)
    .map(({ k }) => ({ k, value: score(k, 1) }))
    .sort((l, r) => r.value - l.value);
  const best = fine[0]!;
  const rival = fine.find(({ k }) => Math.abs(k - best.k) * step > 100);
  if (best.value < 0.25 || best.value - (rival?.value ?? 0) < 0.045) return null;
  const third = Math.floor(n / 3);
  const votes = [0, 1, 2].filter((i) => score(best.k, 1, i * third, (i + 1) * third) > 0.18).length;
  return votes >= 2 ? Math.round(step * best.k) : null;
}

export async function alignment(
  viewer: Viewer,
  hashes: [string, string],
  maps: [Beatmap, Beatmap],
  same: boolean,
  valid: () => boolean,
): Promise<Alignment> {
  const duration = Math.min(3_600_000, Math.max(10000, ...maps.map((m) => lastEnd(m) + 3000)));
  const base = (maps[0].offset ?? 0) - (maps[1].offset ?? 0);
  try {
    // The native decoder holds one compressed stream and a single PCM packet.
    const a = await viewer.waveform(hashes[0], duration, maps[0].offset ?? 0, true);
    if (!valid()) throw Error();
    const b =
      same && !base ? a : await viewer.waveform(hashes[1], duration, maps[1].offset ?? 0, true);
    if (!valid() || !a.length || a.length !== b.length) throw Error();
    const offset = same ? base : estimateOffset(a, b, duration);
    return {
      duration,
      a,
      b,
      suggestion: offset ?? base,
      confidence: same ? 'same audio' : offset === null ? 'uncertain' : 'matched',
    };
  } catch {
    return { duration, a: [], b: [], suggestion: base, confidence: 'unavailable' };
  }
}
