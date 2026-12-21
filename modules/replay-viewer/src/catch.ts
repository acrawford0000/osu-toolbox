import { at } from './brush.ts';
import { sample, type Beatmap, type HitObject, type Replay } from './model.ts';
import { clamp, playfield, type Playfield } from './playfield.ts';

export type CatchObject = {
  time: number;
  x: number;
  kind: 'fruit' | 'droplet' | 'tiny' | 'banana';
  index: number;
  sound: number;
  hyperDash: boolean;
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
  const frame = sample(replay, object.time);
  if (!frame) return false;
  return Math.abs(clamp(frame[1], 0, width) - object.x) <= catchWidth(field) / 2;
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

function generate(map: Beatmap, field: Playfield, hard: boolean) {
  const result: CatchObject[] = [];
  const random = new PositionRandom();
  let previousX = 0;
  let previousTime = 0;
  for (const [index, o] of map.objects.entries()) {
    const add: Add = (time, x, kind, sound = 0) => {
      if (result.length >= maxObjects) return false;
      result.push({ time, x: clamp(field.x(x), 0, width), kind, index, sound, hyperDash: false });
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
  const hard = !!(replay.mods & 16 || replay.lazer?.mods?.some((mod) => mod.acronym === 'HR'));
  const key = [field.radius, field.flipX, hard].join('/');
  let variants = cached.get(map);
  if (!variants) cached.set(map, (variants = new Map()));
  if (!variants.has(key)) {
    if (variants.size >= 3) variants.delete(variants.keys().next().value!);
    variants.set(key, generate(map, field, hard));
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
