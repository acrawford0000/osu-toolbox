import type { Beatmap, Frame, HitObject, Replay } from './model.ts';
import { playfield } from './playfield.ts';
import { catchObjects } from './catch.ts';
import { at } from './brush.ts';

// Bound sustained motion independently of duration (the decoder accepts six
// hours). Short maps get smooth trajectories. Never allocate one frame per ms.
const motionBudget = 96_000;

// Generate in the same ruleset and map-time coordinate system as the recording.
// Never inherit a score, life graph, player identity or recorded frames.
export function autoReplay(map: Beatmap, hash: string, attempt?: Replay): Replay {
  if (!map.objects.length) throw Error('This beatmap contains no playable objects.');
  const frames: Frame[] = [];
  const replay: Replay = {
    auto: true,
    hash,
    mode: attempt?.mode ?? map.mode,
    player: 'Auto',
    mods: ((attempt?.mods ?? 0) & ~(128 | 8192 | 4096)) | 2048,
    lazer: attempt?.lazer?.mods
      ? {
          mods: [
            ...attempt.lazer.mods.filter((m) => !['AT', 'RX', 'AP', 'SO'].includes(m.acronym)),
            { acronym: 'AT' },
          ],
        }
      : undefined,
    version: 0,
    rate: attempt?.rate ?? 1,
    date: '',
    score: 0,
    combo: 0,
    misses: 0,
    accuracy: null,
    frames,
  };
  const field = playfield(map, replay);
  const objects = map.objects;
  const end = objects.reduce((last, o) => Math.max(last, o.end), 0);
  if (replay.mode === 3) {
    // Accumulate simultaneous key transitions, including overlapping holds.
    // A repeated key releases before the next press, even at the same time.
    const changes: [number, number][] = [];
    const next = new Float64Array(field.columns).fill(Infinity);
    for (let i = objects.length - 1; i >= 0; --i) {
      const o = objects[i]!,
        lane = field.lane(o.x),
        bit = 1 << lane;
      const release = o.kind === 'hold' ? o.end : o.time + 55;
      changes.push(
        [o.time, bit],
        [Math.max(o.time + 0.01, Math.min(release, next[lane]! - 1)), -bit],
      );
      next[lane] = o.time;
    }
    changes.sort(([a, x], [b, y]) => a - b || x - y);
    let mask = 0;
    frames.push([Math.min(0, changes[0]![0] - 1), 0, 0, 0]);
    for (const [t, key] of changes) {
      mask = key > 0 ? mask | key : mask & ~-key;
      frames.push([t, mask, 0, 0]);
    }
    frames.push([end + 800, 0, 0, 0]);
    return replay;
  }

  if (replay.mode === 2) {
    const drops = catchObjects(map, replay);
    if (!drops) throw Error('This beatmap has too many catch objects for Auto.');
    frames.push([Math.min(0, (drops[0]?.time ?? 0) - 1), 256, 192, 0]);
    for (const obj of drops) {
      const previous = frames.at(-1)!;
      if (previous[0] === obj.time) continue;
      const dash = Math.abs(previous[1] - obj.x) > (obj.time - previous[0]) * 0.5;
      previous[3] = dash ? 1 : 0;
      frames.push([obj.time, obj.x, 192, 0]);
    }
    const last = frames.at(-1)!;
    frames.push([Math.max(end, last[0]) + 800, last[1], 192, 0]);
    return replay;
  }

  const span = (o: HitObject, i: number) =>
    Math.max(0, Math.min(o.end, objects[i + 1]?.time ?? Infinity) - o.time);
  const duration = objects.reduce((n, o, i) => n + span(o, i), 0);
  const interval = Math.max(replay.mode === 1 ? 65 : 10, duration / motionBudget);
  frames.push([Math.min(0, objects[0]!.time - 1), 256, 192, 0]);
  let hand = 0;

  for (const [i, o] of objects.entries()) {
    const start = o.time;
    const next = objects[i + 1]?.time ?? Infinity;
    const length = span(o, i);
    if (replay.mode === 1) {
      // Alternate drum hands. Finish hits use both sides of the same colour.
      const drum = o.kind === 'slider' || o.kind === 'spinner';
      const count = drum ? Math.max(1, Math.ceil(length / interval)) : 1;
      const period = length / count;
      for (let j = 0; j < count; j++) {
        const time = start + j * period;
        const rim = j === 0 ? o.sound & 10 : o.kind === 'spinner' && j % 2;
        const keys = !drum && o.sound & 4 ? 5 : 1 << (2 * (hand++ % 2));
        frames.push([time, 256, 192, keys << (rim ? 1 : 0)]);
        const release = Math.min(time + 45, next, drum ? time + period * 0.6 : Infinity);
        frames.push([release, 256, 192, 0]);
      }
      continue;
    }
    const held = i % 2 ? 10 : 5;
    const prev = frames[frames.length - 1]!;
    const travel = Math.min(400, start - prev[0]);
    if (start > prev[0]) {
      frames.push([start - travel, prev[1], prev[2], 0]);
      // Ease into the target. Frame interpolation handles short jumps.
      const x = o.kind === 'spinner' ? 326 : field.x(o.x, i);
      const y = o.kind === 'spinner' ? 192 : field.y(o.y, i);
      if (travel > 50)
        frames.push([
          start - travel / 2,
          prev[1] + 0.75 * (x - prev[1]),
          prev[2] + 0.75 * (y - prev[2]),
          0,
        ]);
    }
    const count = Math.ceil(length / interval);
    for (let j = 0; j <= count; j++) {
      const elapsed = count ? (length * j) / count : 0;
      let x = o.x,
        y = o.y;
      if (o.kind === 'slider' && o.end > start) {
        const phase = ((elapsed * o.spans) / (o.end - start)) % 2;
        [x, y] = at(o, 1 - Math.abs(1 - phase));
      } else if (o.kind === 'spinner') {
        const angle = (elapsed * Math.PI) / 85;
        x = 256 + 70 * Math.cos(angle);
        y = 192 + 70 * Math.sin(angle);
      }
      frames.push([start + elapsed, field.x(x, i), field.y(y, i), held]);
    }
    const last = frames[frames.length - 1]!;
    const release = Math.min(last[0] + (length ? 1 : 50), start + (next - start) * 0.45);
    frames.push([Math.max(last[0], release), last[1], last[2], 0]);
  }
  const last = frames[frames.length - 1]!;
  frames.push([end + 800, last[1], last[2], 0]);
  return replay;
}
