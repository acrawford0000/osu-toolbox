import { at } from './brush.ts';
import { frameIndex, sample, type Beatmap, type HitObject, type Replay } from './model.ts';
import { clamp, playfield, type Playfield } from './playfield.ts';

export type CatchObject = {
  time: number;
  x: number;
  kind: 'fruit' | 'droplet' | 'tiny' | 'banana';
  index: number;
  sound: number;
  hyperDash: boolean;
  angle: number;
};

const width = 512;
const maxObjects = 400_000;
const allowance = 0.8;

/** Full scoring width. The catcher art can be wider and is independent of the skin. */
export function catchWidth(field: Playfield) {
  // Standard's CS radius has the same linear CS scale, with a radius of 32 at CS5.
  return 106.75 * (field.radius / 32) * allowance;
}

export function caught(object: CatchObject, replay: Replay, field: Playfield) {
  return plateContact(object, replay, field)?.onPlate ?? false;
}

function plateContact(object: CatchObject, replay: Replay, field: Playfield) {
  const frame = sample(replay, object.time);
  if (!frame) return null;
  // Preserve the original estimate when the motion clock is unavailable.
  const index = frameIndex(replay.frames, object.time);
  const next = replay.frames[index + 1];
  const stable = replay.version < 30_000_000;
  const estimated = stable
    ? (sample(replay, object.time + 0.5) ?? frame)
    : replay.frames[index]?.[0] !== object.time && next && next[0] - object.time <= 1
      ? next
      : frame;
  const position = stable ? undefined : motionX(replay, object.time, index);
  const x = clamp(position ?? estimated[1], 0, width);
  const half = catchWidth(field) / 2;
  const left = object.x - half;
  const right = object.x + half;
  const onPlate = x >= left && x <= right;
  return { onPlate, x, stable, left, right, frame, fallbackX: clamp(estimated[1], 0, width) };
}

const catchResults = {
  fruit: ['miss', 'great'],
  droplet: ['large_tick_miss', 'large_tick_hit'],
  tiny: ['small_tick_miss', 'small_tick_hit'],
  banana: ['banana_miss', 'large_bonus'],
} as const;

export type CatchResult = (typeof catchResults)[CatchObject['kind']][number];

export function avoidsFruit(replay: Replay) {
  return !!replay.lazer?.mods?.some((mod) => mod.acronym === 'RF');
}

// Use the midpoint of the first half-ms after crossing as an estimate
// of the judgement update. Only apply it where motion constrained the
// exported clock. Replay controls and rendering retain the raw timeline.
function motionX(replay: Replay, time: number, index: number) {
  const { frames, catchOffsets: offsets } = replay;
  if (!offsets || offsets.length !== frames.length || (!offsets[index] && !offsets[index + 1]))
    return;
  const atTime = (i: number) => frames[i]![0] + offsets[i]! / 1000;
  const target = time + 0.25;
  let low = 0,
    high = frames.length;
  while (low < high) {
    const mid = (low + high) >>> 1;
    if (atTime(mid) <= target) low = mid + 1;
    else high = mid;
  }
  if (!low || low === frames.length) return;
  const left = frames[low - 1]![1],
    right = frames[low]![1];
  return left + (right - left) * ((target - atTime(low - 1)) / (atTime(low) - atTime(low - 1)));
}

/** Reconstruct the object's result from recorded X without changing it to fit a saved count. */
export function judgeCatch(
  object: CatchObject,
  replay: Replay,
  field: Playfield,
): { result: CatchResult; uncertain: boolean } | null {
  const contact = plateContact(object, replay, field);
  if (!contact) return null;
  const { onPlate, x, stable, left, right, frame, fallbackX } = contact;
  const success = avoidsFruit(replay) ? !onPlate : onPlate;
  const result = catchResults[object.kind][success ? 1 : 0];

  // Lazer's LegacyScoreEncoder rounds sample times to the nearest ms. If
  // the exported timing precision alone can put the catcher on either side
  // of the boundary, preserve the estimate and expose that uncertainty.
  if (stable) return { result, uncertain: onPlate !== (frame[1] >= left && frame[1] <= right) };
  const earliest = object.time - 0.5;
  const latest = object.time + 0.5;
  const before = clamp(sample(replay, earliest)?.[1] ?? x, 0, width);
  const after = clamp(sample(replay, latest)?.[1] ?? x, 0, width);
  let min = Math.min(before, x, after, frame[1], fallbackX);
  let max = Math.max(before, x, after, frame[1], fallbackX);
  const start = frameIndex(replay.frames, earliest);
  const end = frameIndex(replay.frames, latest);
  if (end - start > 8) return { result, uncertain: true };
  for (let i = start + 1; i <= end; i++) {
    const position = clamp(replay.frames[i]![1], 0, width);
    min = Math.min(min, position);
    max = Math.max(max, position);
  }
  const uncertain = onPlate ? min < left || max > right : min <= right && max >= left;
  return { result, uncertain };
}

// osu! uses LegacyRandom (FastRandom), seeded once per beatmap. See
// ppy/osu osu.Game/Utils/LegacyRandom.cs and licenses/osu-MIT.txt.
class PositionRandom {
  private x = 1337;
  private y = 842502087;
  private z = 3579807591;
  private w = 273326509;
  private bits = 0;
  private bitsLeft = 0;

  private next() {
    const t = this.x ^ (this.x << 11);
    this.x = this.y;
    this.y = this.z;
    this.z = this.w;
    this.w ^= (this.w >>> 19) ^ t ^ (t >>> 8);
    return this.w;
  }
  fraction() {
    return (this.next() & 0x7fffffff) / 0x80000000;
  }
  direction() {
    if (!this.bitsLeft) {
      this.bits = this.next();
      this.bitsLeft = 32;
    }
    const direction = this.bits & 1 ? 1 : -1;
    this.bits >>>= 1;
    this.bitsLeft--;
    return direction;
  }
}

type Add = (time: number, x: number, kind: CatchObject['kind'], sound?: number) => boolean;

function juiceStream(o: HitObject, random: PositionRandom, add: Add) {
  if (!add(o.time, o.x, 'fruit', o.sound)) return false;
  const duration = o.end - o.time;
  const spans = Math.max(1, o.spans);
  const span = duration / spans;
  // A zero-length slider still has a head, repeats, and a tail.
  let time = o.time;
  let progress = 0;

  // JuiceStream uses truncated event times for tiny-droplet spacing, but the
  // untruncated previous event as the start time. LegacyLastTick affects tiny
  // droplets without becoming a tangible droplet itself.
  function advance(next: number, position: number, kind?: 'fruit' | 'droplet') {
    const gap = Math.trunc(next) - Math.trunc(time);
    if (gap > 80) {
      let step = gap;
      while (step > 100) step /= 2;
      for (let delta = step; delta < gap; delta += step) {
        const x = at(o, progress + ((position - progress) * delta) / gap)[0];
        const offset = Math.trunc(-20 + random.fraction() * 40);
        if (!add(time + delta, x + offset, 'tiny')) return false;
      }
    }
    time = next;
    progress = position;
    if (!kind) return true;
    if (kind === 'droplet') random.fraction(); // Stable advanced the RNG for an unused rotation.
    return add(next, at(o, position)[0], kind, kind === 'fruit' ? o.sound : 0);
  }

  for (let i = 0; i < spans; ++i) {
    const reverse = i % 2 === 1;
    const start = o.time + i * span;
    for (let j = 0; j < o.ticks.length; ++j) {
      const position = o.ticks[reverse ? o.ticks.length - j - 1 : j]!;
      const elapsed = (reverse ? 1 - position : position) * span;
      if (!advance(start + elapsed, position, 'droplet')) return false;
    }
    if (i + 1 === spans && span > 0) {
      const last = Math.max(o.time + duration / 2, start + span - 36);
      const u = (last - start) / span;
      if (!advance(last, reverse ? 1 - u : u)) return false;
    }
    if (!advance(start + span, reverse ? 0 : 1, 'fruit')) return false;
  }
  return true;
}

function shower(o: HitObject, random: PositionRandom, add: Add) {
  const duration = o.end - o.time;
  if (duration <= 0) return true;
  let step = Math.fround(duration);
  while (step > 100) step /= 2;
  const end = Math.trunc(o.end);
  for (let time = Math.fround(Math.trunc(o.time)); time <= end;) {
    if (!add(time, Math.fround(random.fraction() * width), 'banana')) return false;
    // The stable client used the next three values for type, angle and color.
    random.fraction();
    random.fraction();
    random.fraction();
    const next = Math.fround(time + step);
    if (next <= time) break;
    time = next;
  }
  return true;
}

function generate(map: Beatmap, field: Playfield, hard: boolean, rotten: boolean) {
  const result: CatchObject[] = [];
  const random = new PositionRandom();
  // Cosmetic rotation must never advance the stream used for scoring positions.
  const rotation = new PositionRandom();
  let previousX = 0;
  let previousTime = 0;
  for (const [index, o] of map.objects.entries()) {
    const add: Add = (time, x, kind, sound = 0) => {
      if (result.length >= maxObjects) return false;
      const angle = (rotation.fraction() * 2 - 1) * (kind === 'fruit' ? Math.PI / 9 : Math.PI);
      result.push({
        time,
        x: clamp(field.x(x), 0, width),
        kind,
        index,
        sound,
        hyperDash: false,
        angle,
      });
      return true;
    };
    if (o.kind === 'slider') {
      // Hard Rock references the last control point. Use the decoded path
      // endpoint when the map truncates the curve before its last control point.
      previousX = o.path.at(-1)?.[0] ?? o.x;
      previousTime = o.time;
      if (!juiceStream(o, random, add)) return null;
    } else if (o.kind === 'spinner' || o.kind === 'hold') {
      if (!shower(o, random, add)) return null;
    } else {
      let x = o.x;
      if (hard) {
        const gap = Math.trunc(o.time - previousTime);
        const delta = x - previousX;
        if (previousX !== 0 && gap <= 1000 && delta === 0) {
          const direction = random.direction();
          const distance = Math.min(20, Math.trunc(random.fraction() * Math.max(0, gap / 4)));
          const candidate = x + direction * distance;
          x = candidate >= 0 && candidate <= width ? candidate : x - direction * distance;
        } else {
          const candidate = x + delta;
          if (
            previousX !== 0 &&
            gap <= 1000 &&
            Math.abs(delta) < Math.trunc(gap / 3) &&
            candidate > 0 &&
            candidate < width
          )
            x = candidate;
          previousX = x;
          previousTime = o.time;
        }
      }
      if (!add(o.time, x, 'fruit', o.sound)) return null;
    }
  }
  // Nested objects and subsequent top-level objects can overlap.
  result.sort((a, b) => a.time - b.time);
  if (rotten) return result;
  const half = catchWidth(field) / (2 * allowance);
  let direction = 0;
  let excess = half;
  let current: CatchObject | undefined;
  for (const next of result) {
    if (next.kind !== 'fruit' && next.kind !== 'droplet') continue;
    if (current) {
      const nextDirection = next.x > current.x ? 1 : -1;
      const gap = Math.trunc(next.time) - Math.trunc(current.time) - 1000 / 240;
      const distance = Math.abs(next.x - current.x);
      const margin = gap - distance + (direction === nextDirection ? excess : half);
      current.hyperDash = margin < 0;
      direction = nextDirection;
      excess = current.hyperDash ? half : clamp(margin, 0, half);
    }
    current = next;
  }
  return result;
}

const cached = new WeakMap<Beatmap, Map<string, readonly CatchObject[] | null>>();

export function catchObjects(map: Beatmap, replay: Replay): readonly CatchObject[] | null {
  if (replay.mode !== 2 || (map.mode !== 0 && map.mode !== 2)) return null;
  const field = playfield(map, replay);
  const hard = !!(
    replay.mods & 16 ||
    replay.lazer?.mods?.some(
      (mod) =>
        mod.acronym === 'HR' || (mod.acronym === 'DA' && mod.settings?.hard_rock_offsets === true),
    )
  );
  const rotten = avoidsFruit(replay);
  const key = [field.radius, field.flipX, hard, rotten].join('/');
  let variants = cached.get(map);
  if (!variants) cached.set(map, (variants = new Map()));
  if (!variants.has(key)) {
    if (variants.size >= 3) variants.delete(variants.keys().next().value!);
    variants.set(key, generate(map, field, hard, rotten));
  }
  return variants.get(key) ?? null;
}

export function catchIndex(objects: readonly CatchObject[], time: number, includeTime = false) {
  let low = 0;
  let high = objects.length;
  while (low < high) {
    const mid = (low + high) >>> 1;
    const when = objects[mid]!.time;
    if (when < time || (includeTime && when === time)) low = mid + 1;
    else high = mid;
  }
  return low;
}
