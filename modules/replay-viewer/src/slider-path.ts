import type { HitObject } from './model.ts';
import { clamp } from './playfield.ts';

// The decoded path retains turning points. Equal time intervals travel equal
// distances along the polyline, including across short, tightly curved sections.
const lengths = new WeakMap<HitObject, Float64Array>();
function pathDistances(o: HitObject) {
  let distance = lengths.get(o);
  if (!distance) {
    distance = new Float64Array(o.path.length);
    for (let i = 1; i < o.path.length; i++) {
      const [x, y] = o.path[i]!,
        [a, b] = o.path[i - 1]!;
      distance[i] = distance[i - 1]! + Math.hypot(x - a, y - b);
    }
    lengths.set(o, distance);
  }
  return distance;
}

export function pathLength(o: HitObject) {
  return pathDistances(o).at(-1) ?? 0;
}

export function at(o: HitObject, progress: number): [number, number] {
  if (o.path.length < 2) return [o.x, o.y];
  const distance = pathDistances(o);
  let low = 0,
    high = o.path.length - 1;
  const target = clamp(progress) * distance[high]!;
  while (high > low + 1) {
    const mid = (low + high) >>> 1;
    if (distance[mid]! <= target) low = mid;
    else high = mid;
  }
  const t = (target - distance[low]!) / (distance[high]! - distance[low]! || 1);
  const [x, y] = o.path[low]!,
    [x2, y2] = o.path[high]!;
  return [x + (x2 - x) * t, y + (y2 - y) * t];
}

// Stable timestamps both ends of each segment in whole milliseconds.
// Locate the first segment ending on or after this update, traversing
// odd spans backwards. Keep fractional path progress for rendering.
export function stablePosition(o: HitObject, time: number): [number, number] {
  const distances = pathDistances(o);
  const last = distances.length - 1;
  const length = distances[last];
  if (!length || o.end <= o.time || o.spans < 1) return [o.x, o.y];
  const spanTime = (o.end - o.time) / o.spans;
  const span = clamp(Math.ceil((time - o.time) / spanTime) - 1, 0, o.spans - 1);
  const reverse = span % 2 === 1;
  const vertex = (i: number) => (reverse ? last - i : i);
  const stamp = (i: number) => {
    const fraction = distances[vertex(i)]! / length;
    return Math.floor(o.time + (span + (reverse ? 1 - fraction : fraction)) * spanTime);
  };
  let lo = 0,
    hi = last;
  while (hi - lo > 1) {
    const mid = (lo + hi) >>> 1;
    if (stamp(mid) < time) lo = mid;
    else hi = mid;
  }
  const start = stamp(lo),
    end = stamp(hi);
  const t = start === end ? 1 : clamp((time - start) / (end - start));
  const [x, y] = o.path[vertex(lo)]!,
    [u, v] = o.path[vertex(hi)]!;
  return [x + t * (u - x), y + t * (v - y)];
}
