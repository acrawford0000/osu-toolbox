import type { Beatmap, HitObject, Replay } from './model.ts';
import { taikoVelocity } from './drum.ts';

export const clamp = (v: number, lo = 0, hi = 1) => Math.max(lo, Math.min(hi, v));

export function tail(o: HitObject): [number, number] {
  return o.spans % 2 && o.path.length ? o.path[o.path.length - 1]! : [o.x, o.y];
}

// Stack offsets belong to the objects, never the recorded cursor. Look backwards
// from each stack, accounting for circles tucked under the end of a slider.
function stacks(map: Beatmap, preempt: number) {
  const { objects } = map;
  const depth = new Int32Array(objects.length);
  const within = Math.trunc(preempt) * clamp(map.stackLeniency ?? 0.7);
  const near = (o: HitObject, x: number, y: number) => (o.x - x) ** 2 + (o.y - y) ** 2 < 9;
  for (let i = objects.length - 1; i > 0; i--) {
    const slider = objects[i]!.kind === 'slider';
    if (depth[i] || objects[i]!.kind === 'spinner') continue;
    let top = i;
    // Bound work for malformed charts containing thousands of simultaneous notes.
    for (let j = i - 1; j >= 0 && j >= i - 128; j--) {
      const a = objects[top]!,
        b = objects[j]!;
      if (b.kind === 'spinner') continue;
      if (Math.trunc(a.time) - Math.trunc(slider ? b.time : b.end) > within) break;
      if (b.kind === 'slider') {
        const [x, y] = tail(b);
        if (!slider && near(a, x, y)) {
          const delta = depth[top]! - depth[j]! + 1;
          for (let k = j + 1; k <= i; k++) {
            if (near(objects[k]!, x, y)) depth[k] = depth[k]! - delta;
          }
          break;
        }
        if (slider ? !near(a, x, y) : !near(a, b.x, b.y)) continue;
      } else if (!near(a, b.x, b.y)) continue;
      depth[j] = depth[top]! + 1;
      top = j;
    }
  }
  return depth;
}

// Two attempts may alternate between different ARs on every draw.
const stackCache = new WeakMap<Beatmap, Map<number, Int32Array>>();
// osu!mania's legacy converter chooses a stage from OD, CS and the share
// of long objects. See ppy/osu ManiaBeatmapConverter.getColumnCount.
// A .5 tie in the client's Math.Round goes to the even integer.
const nearest = (n: number) => (n % 2 === 0.5 ? Math.floor(n) : Math.round(n));
const convertedKeys = new WeakMap<Beatmap, number>();
function convertedColumns(map: Beatmap) {
  const cached = convertedKeys.get(map);
  if (cached) return cached;
  let long = 0;
  for (const o of map.objects) if (o.kind === 'slider' || o.kind === 'spinner') long++;
  const fraction = long / map.objects.length;
  const od = nearest(map.od);
  let columns = clamp(od + 1, 4, 7);
  if (map.objects.length) {
    if (fraction < 0.2) columns = 7;
    else if (fraction < 0.3 || nearest(map.cs) >= 5) columns = od > 5 ? 7 : 6;
    else if (fraction > 0.6) columns = od > 4 ? 5 : 4;
  }
  convertedKeys.set(map, columns);
  return columns;
}
const keyMods = [26, 28, 27, 15, 16, 17, 18, 19, 24];

/** Geometry shared by hit estimation and drawing. The playback clock is already in map time. */
export function playfield(map: Beatmap, replay: Replay) {
  const { mode, mods } = replay;
  const getMod = (name: string) => replay.lazer?.mods?.find((m) => m.acronym === name);
  const hard = !!(mods & 16 || getMod('HR'));
  const easy = !!(mods & 2 || getMod('EZ'));
  const da = getMod('DA')?.settings;
  const difficulty = (name: string, base: number, multiplier = 1.4) => {
    const value = da?.[name];
    if (typeof value === 'number' && Number.isFinite(value)) return clamp(value, 0, 11);
    // Lazer applies float mod ratios before constructing hit windows.
    if (hard && replay.version >= 30_000_000) {
      if ((mode === 1 || mode === 3) && name !== 'overall_difficulty') return base;
      return clamp(Math.fround(Math.fround(base) * Math.fround(multiplier)), 0, 10);
    }
    return clamp(base * (hard ? multiplier : easy ? 0.5 : 1), 0, 10);
  };
  const cs = difficulty('circle_size', map.cs, 1.3);
  const ar = difficulty('approach_rate', map.ar);
  // Mania EZ/HR scale hit windows directly. DA still replaces the base OD.
  const od =
    mode === 3 && typeof da?.overall_difficulty !== 'number'
      ? clamp(map.od, 0, 10)
      : difficulty('overall_difficulty', map.od);
  // LegacyRulesetExtensions.CalculateScaleFromCircleSize compensates for
  // historical gamefield rounding in standard only. Edge hits depend on it.
  const radius = (54.4 - 4.48 * cs) * (mode === 0 ? 1.00041 : 1);
  const approach = 1200 + (5 - ar) * (ar > 5 ? 150 : 120);
  const preempt = mode === 0 && replay.version >= 30_000_000 ? Math.trunc(approach) : approach;
  const mirror = getMod('MR');
  const reflection = mirror?.settings?.reflection;
  const mirrorMode =
    typeof reflection === 'string' || typeof reflection === 'number'
      ? String(reflection).toLowerCase()
      : 'horizontal';
  const mirrored = !!(mods & 0x40000000 || mirror);
  const flipX = mirrored && (mode !== 0 || !['1', 'vertical'].includes(mirrorMode));
  const flipY =
    mode === 0 && (hard || (mirrored && ['1', '2', 'vertical', 'both'].includes(mirrorMode)));
  const keys = mode === 3 && map.mode !== 3 ? keyMods.findIndex((bit) => mods & (1 << bit)) + 1 : 0;
  const columns =
    mode === 3 && map.mode !== 3
      ? (keys || convertedColumns(map)) * (mods & (1 << 25) ? 2 : 1)
      : clamp(nearest(map.cs), 1, 18);
  let depth: Int32Array | undefined;
  if (mode === 0) {
    let cached = stackCache.get(map);
    if (!cached) stackCache.set(map, (cached = new Map()));
    depth = cached.get(preempt);
    if (!depth) {
      depth = stacks(map, preempt);
      if (cached.size >= 2) cached.delete(cached.keys().next().value!);
      cached.set(preempt, depth);
    }
  }
  const offset = (index?: number) =>
    index === undefined ? 0 : (depth?.[index] ?? 0) * radius * 0.1;
  return {
    radius,
    preempt,
    od,
    columns,
    flipX,
    flipY,
    x: (n: number, i?: number) => (flipX ? 512 - n : n) - offset(i),
    y: (n: number, i?: number) => (flipY ? 384 - n : n) - offset(i),
    lane: (x: number) => {
      const lane = clamp(Math.floor((x * columns) / 512), 0, columns - 1);
      return flipX ? columns - 1 - lane : lane;
    },
    hidden: !!(mods & 8 || getMod('HD')),
    flashlight: !!(mods & 1024 || getMod('FL')),
    scrollRate:
      mode === 1
        ? (hard ? 1.4 : easy ? 0.8 : 1) *
          (typeof da?.scroll_speed === 'number' && Number.isFinite(da.scroll_speed)
            ? clamp(da.scroll_speed, 0.25, 4)
            : 1)
        : 1,
    hardDrums: mode === 1 && hard,
    constantDrums: mode === 1 && !!getMod('CS'),
  };
}

export type Playfield = ReturnType<typeof playfield>;

// Integrate velocity once. Looking up both ends at the current time keeps a hold
// continuous over BPM and inherited velocity changes, including after a seek.
function scroll(map: Beatmap) {
  const points = map.timing ?? [];
  const distance = new Float64Array(points.length);
  const speeds = new Float64Array(points.length);
  for (let i = 0; i < points.length; i++) {
    const point = points[i]!;
    speeds[i] = clamp((point.velocity * 500) / Math.max(1, point.beatLength), 0.1, 10);
    distance[i] = i
      ? distance[i - 1]! + (point.time - points[i - 1]!.time) * speeds[i - 1]!
      : point.time;
  }
  function convert(n: number, inverse = false) {
    let low = 0,
      high = points.length;
    while (low < high) {
      const mid = (low + high) >>> 1;
      if ((inverse ? distance[mid]! : points[mid]!.time) <= n) low = mid + 1;
      else high = mid;
    }
    if (!low) return n;
    const i = low - 1;
    return inverse
      ? points[i]!.time + (n - distance[i]!) / speeds[i]!
      : distance[i]! + (n - points[i]!.time) * speeds[i]!;
  }
  return convert;
}

function indexMap(map: Beatmap) {
  const { objects } = map;
  const size = 2 ** Math.ceil(Math.log2(Math.max(1, objects.length)));
  const latest = new Float64Array(size * 2);
  const number = new Uint32Array(objects.length);
  const combo = new Uint32Array(objects.length);
  let group = -1,
    count = 0;
  objects.forEach((o, i) => {
    if (!i || o.combo || objects[i - 1]!.kind === 'spinner') {
      group++;
      count = 0;
    }
    combo[i] = group;
    number[i] = ++count;
    latest[size + i] = o.end;
  });
  for (let i = size - 1; i > 0; i--) latest[i] = Math.max(latest[2 * i]!, latest[2 * i + 1]!);

  // An end-time tree skips complete sections, even when a single long slider
  // or hold started far before the visible window. Return in back-to-front order.
  // Taiko notes can overtake one another. The slowest note in a subtree
  // bounds its earliest possible entry, even across abrupt SV changes.
  let minimum: Float64Array | undefined;
  function visible(from: number, to: number, drumTime?: number, limit = 512) {
    if (drumTime !== undefined && !minimum) {
      minimum = new Float64Array(size * 2).fill(Infinity);
      for (let i = 0; i < objects.length; i++)
        minimum[size + i] = taikoVelocity(map, objects[i]!.time);
      for (let i = size - 1; i > 0; i--)
        minimum[i] = Math.min(minimum[i * 2]!, minimum[i * 2 + 1]!);
    }
    const indices: number[] = [];
    function visit(start: number, width: number, node: number) {
      if (
        indices.length >= limit ||
        start >= objects.length ||
        latest[node]! < from ||
        objects[start]!.time > (drumTime === undefined ? to : drumTime + to / minimum![node]!)
      )
        return;
      if (width === 1) indices.push(start);
      else {
        visit(start, width / 2, node * 2);
        visit(start + width / 2, width / 2, node * 2 + 1);
      }
    }
    visit(0, size, 1);
    return indices.reverse();
  }
  return { visible, number, combo, scroll: scroll(map) };
}

const maps = new WeakMap<Beatmap, ReturnType<typeof indexMap>>();
export function chart(map: Beatmap) {
  let data = maps.get(map);
  if (!data) {
    data = indexMap(map);
    maps.set(map, data);
  }
  return data;
}
