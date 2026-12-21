import { frameIndex, type Replay } from './model.ts';
import { keys, labels } from './review.ts';
import type { Scene } from './brush.ts';

type Presses = {
  total: [time: number, count: number][];
  byKey: number[][];
};

const cache = new WeakMap<Replay, Presses>();

function pressHistory(replay: Replay): Presses {
  const existing = cache.get(replay);
  if (existing) return existing;
  const total: Presses['total'] = [];
  const byKey: number[][] = [];
  let previous = 0;
  let count = 0;
  for (const [i, frame] of replay.frames.entries()) {
    const state = keys(frame, replay, i);
    let rising = state & ~previous;
    previous = state;
    if (!rising) continue;
    while (rising) {
      const index = 31 - Math.clz32(rising & -rising);
      (byKey[index] ??= []).push(frame[0]);
      count++;
      rising &= rising - 1;
    }
    total.push([frame[0], count]);
  }
  const result = { total, byKey };
  cache.set(replay, result);
  return result;
}

function countThrough(times: readonly number[], time: number) {
  let lo = 0;
  let hi = times.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (times[mid]! <= time) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}

/** Presses in the trailing real-world second at the replay's recorded rate. */
export function pressesPerSecond(replay: Replay, time: number) {
  const { total } = pressHistory(replay);
  function cumulative(at: number) {
    let low = 0;
    let high = total.length;
    while (low < high) {
      const middle = (low + high) >>> 1;
      if (total[middle]![0] <= at) low = middle + 1;
      else high = middle;
    }
    return total[low - 1]?.[1] ?? 0;
  }
  return cumulative(time) - cumulative(time - 1000 * replay.rate);
}

/** Actual recorded input counts, in the order of the physical or logical controls. */
export function skinInput(s: Pick<Scene, 'map' | 'replay' | 'time'>) {
  const { map, replay, time } = s;
  const { byKey } = pressHistory(replay);
  const state = keys(replay.frames[frameIndex(replay.frames, time)] ?? null, replay);
  const names = labels(replay, map);
  const order = replay.mode === 1 ? [1, 0, 2, 3] : names.map((_, index) => index);
  return order.map((index) => ({
    label: names[index]!,
    count: countThrough(byKey[index] ?? [], time),
    active: !!(state & (1 << index)),
  }));
}
