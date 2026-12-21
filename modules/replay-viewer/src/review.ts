import {
  frameIndex,
  sample,
  type Beatmap,
  type Replay,
  type Frame,
  type HitObject,
} from './model.ts';
import { catchObjects, caught } from './catch.ts';
import { grade, holdGrade, windows, classicSlider, classic, type Grade } from './windows.ts';
import { rateAt } from './clock.ts';
import { playfield, clamp } from './playfield.ts';
import { at } from './brush.ts';
export const modes = ['osu!standard', 'osu!taiko', 'osu!catch', 'osu!mania'];
const legacy = [
  'NF',
  'EZ',
  'TD',
  'HD',
  'HR',
  'SD',
  'DT',
  'RX',
  'HT',
  'NC',
  'FL',
  'AT',
  'SO',
  'AP',
  'PF',
  '4K',
  '5K',
  '6K',
  '7K',
  '8K',
  'FI',
  'RD',
  'CN',
  'TP',
  '9K',
  'CO',
  '1K',
  '3K',
  '2K',
  'V2',
  'MR',
];
// A present lazer mod list replaces legacy bits, including an explicitly empty list.
export function effectiveReplay(replay: Replay): Replay {
  const list = replay.lazer?.mods;
  if (!list) return replay;
  const flags = list.reduce((n, mod) => {
    const i = legacy.indexOf(mod.acronym);
    return i === -1 ? n : n | (1 << i);
  }, 0);
  return { ...replay, mods: flags };
}
export function modText(r: Replay) {
  const active = r.lazer?.mods?.map((m) => m.acronym) ?? legacy.filter((_, i) => r.mods & (1 << i));
  return (
    active
      .filter(
        (m) => !(m === 'DT' && active.includes('NC')) && !(m === 'SD' && active.includes('PF')),
      )
      .join(' ') || 'NM'
  );
}
export function fixedGeometry(r: Replay) {
  return !(
    r.mods & (2097152 | 8388608) ||
    r.lazer?.mods?.some((m) => ['RD', 'TP', 'WU', 'WD', 'AS', 'RA'].includes(m.acronym))
  );
}
export function compatible(map: Beatmap, a: Replay, b: Replay) {
  if (a.hash.toLowerCase() !== b.hash.toLowerCase())
    return 'Choose a replay of the same difficulty and map revision.';
  if (a.mode !== b.mode) return 'Choose a replay in the same game mode.';
  const x = playfield(map, a),
    y = playfield(map, b);
  if (
    x.flipX !== y.flipX ||
    x.flipY !== y.flipY ||
    (a.mode === 3 && x.columns !== y.columns) ||
    (((a.mods ^ b.mods) & 0x1f0f8000) !== 0 && a.mode === 3) ||
    !fixedGeometry(a) ||
    !fixedGeometry(b)
  )
    return 'These mods change the playfield or clock. Choose attempts with matching geometry and fixed rates.';
  return '';
}
export function stamp(t: number, precise = true) {
  const ms = Math.max(0, Math.round(t));
  return (
    [Math.floor(ms / 60000), Math.floor(ms / 1000) % 60]
      .map((n) => String(n).padStart(2, '0'))
      .join(':') + (precise ? '.' + String(ms % 1000).padStart(3, '0') : '')
  );
}
// OsuReplayFrame.ToLegacy stores logical button actions for lazer scores.
// Those bits cannot identify the physical keyboard or mouse button used.
export function keys(f: Frame | null, r: Replay) {
  if (!f) return 0;
  if (r.mode === 3) return f[1] | 0;
  if (r.mode === 2) return f[3] === 1 ? 1 : 0;
  if (r.mode === 0) {
    const mask = f[3];
    if (r.version >= 30_000_000) return (mask & 5 ? 1 : 0) | (mask & 10 ? 2 : 0);
    return (mask & 4 ? 1 : mask & 1 ? 4 : 0) | (mask & 8 ? 2 : mask & 2 ? 8 : 0);
  }
  return f[3];
}
export function labels(r: Replay, map: Beatmap) {
  switch (r.mode) {
    case 1:
      return ['Don L', 'Rim L', 'Don R', 'Rim R'];
    case 2:
      return ['Dash'];
    case 3:
      return Array.from({ length: playfield(map, r).columns }, (_, i) => String(i + 1));
    default:
      return r.version >= 30_000_000 ? ['Left', 'Right'] : ['K1', 'K2', 'M1', 'M2'];
  }
}

export type Finding = {
  time: number;
  label: string;
  error: number | null;
  miss: boolean;
  sound: number;
  sample?: 'tick' | 'edge';
};

// One immutable head state per map object, even for a chord or a stack.
// The inspector points at the map time. Drawing, the HUD and audio use
// the actual input time, or the time that a missed note expired.
export type Outcome = {
  time: number;
  result: Grade;
  error: number | null;
  combo: 'add' | 'break' | 'keep';
  counts: boolean;
  bonus?: number;
  sliderEnd?: boolean;
};
type Press = { index: number; pressed: number };

function headInputs(r: Replay) {
  const presses: Press[] = [];
  let previous = 0;
  for (const [index, frame] of r.frames.entries()) {
    const mask = frame[3];
    // K1 and M1 both trigger the left action. Keep the original physical
    // key histories for inspection, even on a transfer with no new action.
    const state =
      r.mode === 0
        ? (mask & 5 ? 1 : 0) | (mask & 10 ? 2 : 0)
        : r.mode === 3
          ? frame[1] | 0
          : mask & 15;
    const pressed = state & ~previous;
    if (pressed) presses.push({ index, pressed });
    previous = state;
  }
  return presses;
}

function outcome(time: number, result: Grade, error: number | null = null): Outcome {
  return { time, result, error, combo: result ? 'add' : 'break', counts: true };
}

const budget = 4_000_000;
const maxEvents = 250_000;

export function review(map: Beatmap, r: Replay) {
  const field = playfield(map, r),
    frames = r.frames;
  const startTime = frames[0]?.[0] ?? 0;
  const end = frames.at(-1)?.[0] ?? 0;
  const density = Array<number>(300).fill(0);
  for (const o of map.objects) {
    if (o.time > end) break;
    const bucket = Math.floor(clamp(o.time / Math.max(end, 1), 0, 0.999999) * density.length);
    density[bucket] = density[bucket]! + 1;
  }
  const unavailable = {
    findings: [],
    hits: [],
    misses: [],
    breaks: [],
    sounds: [],
    events: [],
    heads: [],
    tails: [],
    ur: null,
    density,
    available: false,
  };
  if (
    !frames.length ||
    r.mods & (128 | 8192 | 2097152) ||
    map.mode !== r.mode ||
    r.lazer?.mods?.some((m) => ['RD', 'TP', 'AP', 'RX', 'AS', 'RA'].includes(m.acronym))
  )
    return unavailable;
  const findings: Finding[] = [],
    hits: Finding[] = [],
    misses: Finding[] = [],
    breaks: Finding[] = [],
    sounds: Finding[] = [];
  const events: Outcome[] = [],
    heads = new Array<Outcome | undefined>(map.objects.length),
    tails = new Array<Outcome | undefined>(map.objects.length);
  const mania = r.mode === 3,
    drum = r.mode === 1;
  const presses = r.mode === 2 ? [] : headInputs(r);
  const cl = r.lazer?.mods?.find((m) => m.acronym === 'CL');
  const lock = cl ? cl.settings?.classic_note_lock !== false : classic(r);
  const stableMania = mania && r.version < 30_000_000;
  const singleHold = stableMania && !(r.mods & (1 << 29));
  const legacySlider = classicSlider(r);
  const alwaysTail = cl ? cl.settings?.always_play_tail_sample !== false : classic(r);
  const w = windows(field, r);
  const ramp = mania && r.lazer?.mods?.some((m) => m.acronym === 'WU' || m.acronym === 'WD');
  let work = 0,
    start = 0,
    total = 0,
    sum = 0,
    squares = 0;
  function record(f: Finding, received: number) {
    findings.push(f);
    if (f.miss) misses.push(f);
    else {
      const hit = { ...f, time: received };
      hits.push(hit);
      sounds.push(hit);
    }
  }
  function broken(time: number, label: string) {
    const issue = { time, label, error: null, miss: false, sound: 0 };
    findings.push(issue);
    breaks.push(issue);
  }
  if (r.mode === 2) {
    const objects = catchObjects(map, r);
    if (!objects || objects.length > maxEvents) return unavailable;
    for (const obj of objects) {
      if (obj.time > end) break;
      if (obj.time < startTime || obj.kind === 'banana') continue;
      const success = caught(obj, r, field);
      const small = obj.kind === 'tiny';
      const result = outcome(obj.time, success ? 3 : 0);
      if (small) result.combo = 'keep';
      events.push(result);
      // Tiny droplets affect accuracy but never count as combo misses.
      if (!small)
        record(
          {
            time: obj.time,
            label: obj.kind === 'fruit' ? 'Fruit' : 'Droplet',
            error: success ? 0 : null,
            miss: !success,
            sound: obj.sound,
            sample: obj.kind === 'droplet' ? 'tick' : undefined,
          },
          obj.time,
        );
    }
  }
  // Match standard clicks chronologically. A later target in lazer can
  // force an earlier head to miss. Classic keeps the earlier note locked.
  if (r.mode === 0) {
    let first = 0;
    for (const { index } of presses) {
      const [time, px, py] = frames[index]!;
      while (first < map.objects.length) {
        const o = map.objects[first]!;
        if (lock && o.end > o.time && time < o.end) break;
        if (
          o.kind === 'spinner' ||
          heads[first] ||
          time > o.time + w.meh ||
          o.time < startTime - w.meh
        )
          first++;
        else break;
      }
      let blocking: HitObject | undefined;
      for (let i = first; i < map.objects.length; i++) {
        if (++work > budget) return unavailable;
        const o = map.objects[i]!;
        if (o.time - time > w.miss) break;
        if (o.kind === 'spinner' || heads[i] || time > o.time + w.meh) {
          if (lock && o.end > o.time && time < o.end) blocking = o;
          continue;
        }
        if (blocking && (lock ? blocking.end + 3 < o.time : time < blocking.time)) break;
        const delta = time - o.time;
        if (
          Math.hypot(field.x(o.x, i) - px, field.y(o.y, i) - py) > field.radius ||
          (lock && Math.abs(delta) >= w.miss)
        ) {
          blocking = o;
          continue;
        }
        const result = grade(w, delta);
        if (!lock)
          for (let j = first; j < i; j++) {
            if (++work > budget) return unavailable;
            const prior = map.objects[j]!;
            if (!heads[j] && prior.kind !== 'spinner' && prior.time < o.time)
              heads[j] = outcome(time, 0);
          }
        heads[i] = outcome(time, result, result ? delta : null);
        break;
      }
    }
  }
  if (r.mode !== 2)
    for (const [i, o] of map.objects.entries()) {
      if (o.time > end) break;
      if (events.length > maxEvents) return unavailable;
      const window = ramp ? windows(field, r, rateAt(map, r, o.time)) : w;
      const late = stableMania ? window.ok : window.meh;
      if (o.time < startTime - late) continue;
      if (o.kind === 'spinner') {
        if (r.mode !== 0 || o.end > end) continue;
        let previous: number | undefined,
          angle = 0;
        for (let j = Math.max(0, frameIndex(frames, o.time)); j < frames.length; j++) {
          const [t, x, y, key] = frames[j]!;
          if (t > o.end) break;
          if (++work > budget) return unavailable;
          if (!(key & 15) || Math.hypot(x - 256, y - 192) < 4) {
            previous = undefined;
            continue;
          }
          const a = Math.atan2(y - 192, x - 256);
          if (previous !== undefined)
            angle += Math.abs(Math.atan2(Math.sin(a - previous), Math.cos(a - previous)));
          previous = a;
        }
        const rpm = field.od < 5 ? 90 + field.od * 12 : 150 + (field.od - 5) * 15;
        const required = Math.floor(((o.end - o.time) * rpm) / 60000 + 0.0001);
        const turns = angle / (2 * Math.PI);
        const fraction = required ? turns / required : 1;
        const result =
          r.mods & 4096 || fraction >= 1 ? 3 : fraction > 0.9 ? 2 : fraction > 0.75 ? 1 : 0;
        const spinner = outcome(o.end, result);
        spinner.bonus = Math.floor(turns) * 100 + Math.max(0, Math.floor(turns) - required) * 1000;
        heads[i] = spinner;
        events.push(spinner);
        record(
          {
            time: o.end,
            label: 'Spinner',
            error: result ? 0 : null,
            miss: !result,
            sound: o.sound,
          },
          o.end,
        );
        continue;
      }
      if (drum && o.kind === 'slider') continue;
      const lane = 1 << field.lane(o.x);
      let head = heads[i],
        hitIndex = -1;
      if (mania || drum) {
        while (
          start < presses.length &&
          frames[presses[start]!.index]![0] < o.time - (ramp ? 1100 : window.miss)
        )
          start++;
        const expected = mania ? lane : o.sound & 10 ? 10 : 5;
        for (let j = start; j < presses.length; j++) {
          const step = presses[j]!;
          const t = frames[step.index]![0];
          const delta = t - o.time;
          if (delta > late) break;
          if (++work > budget) return unavailable;
          if (!step.pressed || delta < -window.miss || (mania && !(step.pressed & expected)))
            continue;
          const result = step.pressed & expected ? grade(window, delta) : 0;
          if (drum) {
            // Strong hits use both hands. A second edge at the same
            // timestamp cannot also be spent on the next note.
            for (let k = j; k < presses.length && frames[presses[k]!.index]![0] === t; k++) {
              if (++work > budget) return unavailable;
              presses[k]!.pressed = 0;
            }
          } else step.pressed &= ~lane;
          head = outcome(t, result, result ? delta : null);
          hitIndex = step.index;
          break;
        }
      }
      if (!head) {
        const expired = o.time + late;
        // A recording cut off while a note is still playable proves no miss.
        if (expired > end) continue;
        head = outcome(expired, 0);
      }
      heads[i] = head;
      events.push(head);
      const label =
        o.kind === 'slider'
          ? 'Slider head'
          : o.kind === 'hold'
            ? 'Hold head'
            : drum
              ? 'Drum note'
              : mania
                ? 'Note'
                : 'Hit circle';
      const f = { time: o.time, label, error: head.error, miss: !head.result, sound: o.sound };
      // In ScoreV1 a missed head can be recovered for partial credit.
      // Wait for the tail before labelling the slider as a full miss.
      const partial =
        r.mode === 0 && o.kind === 'slider' && legacySlider && !head.result && o.end > o.time;
      const pendingHold = singleHold && o.kind === 'hold' && !head.result && o.end > o.time;
      if (!partial && !pendingHold) record(f, head.time);
      if (head.error !== null) {
        total++;
        sum += head.error;
        squares += head.error ** 2;
      }
      if (r.mode === 0 && o.kind === 'slider' && o.end > o.time) {
        const duration = (o.end - o.time) / o.spans;
        const parts = o.spans * (o.ticks.length + 1);
        if (parts + events.length > maxEvents) return unavailable;
        let collected = Number(!!head.result),
          lost = false;
        head.counts = !legacySlider;
        head.bonus = head.result ? 30 : 0;
        for (let span = 0; span < o.spans; span++) {
          const reverse = span % 2 === 1;
          for (let j = 0; j <= o.ticks.length; j++) {
            if (++work > budget) return unavailable;
            const turn = j === o.ticks.length,
              tail = turn && span === o.spans - 1;
            const p = turn ? (reverse ? 0 : 1) : o.ticks[reverse ? o.ticks.length - j - 1 : j]!;
            const t = turn && tail ? o.end : o.time + duration * (span + (reverse ? 1 - p : p));
            if (t > end) break;
            const check = (atTime: number, position: number) => {
              const cursor = sample(r, atTime);
              if (!cursor || !(cursor[3] & 15)) return false;
              const [x, y] = at(o, position);
              return (
                Math.hypot(field.x(x, i) - cursor[1], field.y(y, i) - cursor[2]) <=
                field.radius * 2.4
              );
            };
            const grace = Math.min(36, (o.end - o.time) / 2, duration);
            const tracked =
              check(t, p) ||
              (tail && check(t - grace, reverse ? grace / duration : 1 - grace / duration));
            if (tracked) collected++;
            if (!tracked && !tail && head.result && t >= head.time && !lost) {
              broken(t, 'Slider break');
              lost = true;
            }
            const part = outcome(t, tracked ? 3 : 0);
            part.counts = false;
            part.bonus = tracked ? (turn ? 30 : 10) : 0;
            if (tail && !tracked) part.combo = 'keep';
            if (tail) {
              tails[i] = part;
              if (legacySlider) {
                part.counts = true;
                part.sliderEnd = true;
                part.result =
                  collected === parts + 1
                    ? 3
                    : collected === 0
                      ? 0
                      : collected * 2 >= parts + 1
                        ? 2
                        : 1;
                if (partial) {
                  if (collected) broken(o.time, 'Slider break');
                  else record({ ...f, label: 'Slider' }, head.time);
                }
              }
            }
            events.push(part);
            if (tracked || (tail && alwaysTail))
              sounds.push({
                time: t,
                label: turn ? 'Slider edge' : 'Slider tick',
                error: 0,
                miss: false,
                sound: 0,
                sample: turn ? 'edge' : 'tick',
              });
          }
        }
      } else if (mania && o.kind === 'hold' && o.end > o.time) {
        const tailWindow = ramp ? windows(field, r, rateAt(map, r, o.end)) : window;
        const lenience = singleHold ? 1 : 1.5;
        const limit = tailWindow.meh * lenience;
        const expiry = o.end + (stableMania ? tailWindow.ok : tailWindow.meh) * lenience;
        if (singleHold) head.counts = false;
        let down = !!head.result,
          lost = false,
          tail: Outcome | undefined;
        let j = hitIndex < 0 ? Math.max(0, frameIndex(frames, o.time)) : hitIndex + 1;
        for (; j < frames.length; j++) {
          const frame = frames[j]!;
          if (frame[0] > expiry) break;
          if (++work > budget) return unavailable;
          const pressed = !!(frame[1] & lane);
          if (!pressed && down) {
            const delta = frame[0] - o.end;
            if (delta >= -limit) {
              const result =
                lost || head.error === null
                  ? 1
                  : singleHold
                    ? holdGrade(window, head.error, delta)
                    : grade(tailWindow, delta / lenience);
              tail = outcome(frame[0], result, delta);
              break;
            }
            if (!lost && head.result) {
              broken(frame[0], 'Hold break');
              events.push({ ...outcome(frame[0], 0), counts: false });
            }
            lost = true;
          }
          down = pressed;
        }
        if (!tail && expiry <= end) {
          // In stable ScoreV1 a lane held through the entire release window
          // still scores. It has no release edge to plot in the timing meter.
          const held = singleHold && down && head.error !== null;
          const result = held
            ? lost
              ? 1
              : holdGrade(window, head.error!, Math.floor(tailWindow.ok))
            : 0;
          tail = outcome(expiry, result);
        }
        if (tail) {
          tails[i] = tail;
          events.push(tail);
          if (pendingHold) {
            if (tail.result) broken(o.time, 'Hold break');
            else record(f, head.time);
          }
          if (!tail.result && (head.result || !singleHold)) {
            if (!lost && head.result) broken(tail.time, 'Hold release');
            record(
              { time: o.end, label: 'Hold tail', error: null, miss: true, sound: 0 },
              tail.time,
            );
          }
        }
      }
    }
  for (const list of [hits, sounds, events, findings, misses, breaks])
    list.sort((a, b) => a.time - b.time);
  return {
    findings,
    hits,
    misses,
    breaks,
    sounds,
    events,
    heads,
    tails,
    ur: total >= 2 ? 10 * Math.sqrt(Math.max(0, squares / total - (sum / total) ** 2)) : null,
    density,
    available: findings.length > 0,
  };
}

// Input data is shared by the inspector, HUD, linked windows and both
// render paths. Reuse it per immutable map/attempt rather than per frame.
const reviews = new WeakMap<Beatmap, WeakMap<Replay, ReturnType<typeof review>>>();
export function analysisFor(map: Beatmap, r: Replay) {
  let attempts = reviews.get(map);
  if (!attempts) reviews.set(map, (attempts = new WeakMap()));
  let result = attempts.get(r);
  if (!result) attempts.set(r, (result = review(map, r)));
  return result;
}
export function stepTime(replay: Replay, time: number, dir: number) {
  const frames = replay.frames,
    i = frameIndex(frames, time);
  if (dir > 0) return frames[i + 1]?.[0] ?? frames.at(-1)![0];
  let j = i;
  while (j >= 0 && frames[j]![0] >= time) j--;
  return frames[j]?.[0] ?? 0;
}
export function nearby<T extends { time: number }>(events: T[], time: number) {
  let lo = 0,
    hi = events.length;
  while (lo < hi) {
    const i = (lo + hi) >>> 1;
    if (events[i]!.time <= time) lo = i + 1;
    else hi = i;
  }
  return lo;
}
export function segments(r: Replay, time: number, count: number) {
  const result = Array.from({ length: count }, () => [] as { start: number; end: number }[]);
  const start = time - 2000;
  const frames = r.frames;
  const first = Math.max(0, frameIndex(frames, start));
  for (let i = first; i < Math.min(frames.length - 1, first + 4000); i++) {
    const f = frames[i]!;
    if (f[0] > time + 2000) break;
    const mask = keys(f, r);
    const from = clamp((f[0] - start) / 4000) * 100,
      to = clamp((frames[i + 1]![0] - start) / 4000) * 100;
    if (to <= from) continue;
    result.forEach((row, j) => {
      if (!(mask & (1 << j))) return;
      const last = row.at(-1);
      if (last && last.end === from) last.end = to;
      else row.push({ start: from, end: to });
    });
  }
  return result;
}
