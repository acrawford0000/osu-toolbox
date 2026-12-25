import {
  frameIndex,
  sample,
  type Beatmap,
  type Replay,
  type Frame,
  type HitObject,
  type SampleSettings,
} from './model.ts';
import { catchObjects, judgeCatch, type CatchResult } from './catch.ts';
import { grade, windows, classicSlider, classic, type Grade } from './windows.ts';
import { judgeMania } from './mania-judgements.ts';
import { playfield, clamp, type Playfield } from './playfield.ts';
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
export function compatible(
  map: Beatmap,
  a: Replay,
  b: Replay,
  other?: Beatmap | null,
  inSet = false,
  flexible = false,
) {
  if (a.hash.toLowerCase() !== b.hash.toLowerCase()) {
    if (
      !other ||
      (!inSet &&
        !flexible &&
        !(map.beatmapSetId && map.beatmapSetId > 0 && map.beatmapSetId === other.beatmapSetId))
    )
      return 'Choose the same difficulty and map revision, or an installed difficulty from this mapset.';
    if (!flexible && map.offset !== other.offset)
      return 'These difficulties need the same audio file and timing offset for synchronized playback.';
    if (a.mode !== b.mode && !inSet && !flexible) return 'Choose a replay in the same game mode.';
    if (!fixedGeometry(a) || !fixedGeometry(b))
      return 'Choose replays with fixed rates and supported mods.';
    return '';
  }
  if (a.mode !== b.mode)
    return (inSet || flexible) && fixedGeometry(a) && fixedGeometry(b)
      ? ''
      : 'Choose a replay in the same game mode.';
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
export function keys(f: Frame | null, r: Replay, index?: number) {
  if (!f) return 0;
  if (r.mode === 3) return f[1] | 0;
  if (r.mode === 2) {
    // Legacy Catch records the target position and dash. As in lazer,
    // assign direction to the interval leading into the next position.
    const i = index ?? frameIndex(r.frames, f[0]);
    const start = r.frames[i],
      next = r.frames[i + 1];
    const delta = start && next && next[0] > start[0] ? next[1] - start[1] : 0;
    return (f[3] === 1 ? 1 : 0) | (delta < 0 ? 2 : delta > 0 ? 4 : 0);
  }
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
      return ['Dash', 'Left', 'Right'];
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
  samples?: SampleSettings;
  sampleTime?: number;
};

export type ReplayIssue = {
  time: number;
  kind: 'miss' | 'break';
  name: string;
  detail: string;
};

export function reviewIssues(result: ReturnType<typeof review> | null): ReplayIssue[] {
  if (!result) return [];
  return [
    ...result.misses.map((event, index): ReplayIssue => ({
      time: event.time,
      kind: 'miss',
      name: 'Miss ' + (index + 1),
      detail: event.label,
    })),
    ...result.breaks.map((event): ReplayIssue => ({
      time: event.time,
      kind: 'break',
      name: event.label,
      detail: '',
    })),
  ].sort((a, b) => a.time - b.time);
}

export function adjacentIssue<T extends { time: number }>(
  events: T[],
  time: number,
  direction: number,
) {
  if (!events.length) return undefined;
  const index = direction > 0 ? nearby(events, time + 0.001) : nearby(events, time - 0.001) - 1;
  return events[(index + events.length) % events.length];
}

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
  sliderPart?: 'head' | 'tick' | 'end';
  holdRelease?: boolean;
  catchResult?: CatchResult;
  uncertain?: boolean;
};
type Press = { index: number; pressed: number };

function headInputs(r: Replay) {
  const presses: Press[] = [];
  let previous = 0;
  for (const [index, frame] of r.frames.entries()) {
    const mask = frame[3];
    // K1 and M1 both trigger the left action. Keep the original physical
    // key histories for inspection, even on a transfer with no new action.
    const state = r.mode === 0 ? (mask & 5 ? 1 : 0) | (mask & 10 ? 2 : 0) : mask & 15;
    const pressed = state & ~previous;
    // A double tap can contain two distinct actions in one standard frame.
    // Process each edge once so the second can reach the next object.
    if (r.mode === 0 && pressed === 3) presses.push({ index, pressed: 1 }, { index, pressed: 2 });
    else if (pressed) presses.push({ index, pressed });
    previous = state;
  }
  return presses;
}

function outcome(time: number, result: Grade, error: number | null = null): Outcome {
  return { time, result, error, combo: result ? 'add' : 'break', counts: true };
}

const budget = 4_000_000;
const maxEvents = 250_000;

// Walk the recorded positions once per slider. The larger follow circle
// applies only while tracking. After a release or an excursion the cursor
// must enter the ball again, even if it is near the next tick.
function sliderTracker(
  r: Replay,
  field: Playfield,
  o: HitObject,
  i: number,
  head: Outcome,
  press: Press | undefined,
  firstFrame: number,
) {
  const stable = r.version < 30_000_000;
  const duration = o.end - o.time;
  let frame = firstFrame;
  let tracking = false;
  let lastCheck = o.time;
  // A key already held before the head press cannot take over tracking
  // until released. K1/M1 and K2/M2 each represent one logical action.
  const action = press && (press.pressed & 1 ? 5 : 10);
  const other = action === 5 ? 10 : 5;
  let requireAction = !!(press && (r.frames[press.index - 1]?.[3] ?? 0) & other);

  function update(cursor: Frame) {
    const [time, x, y, keys] = cursor;
    if (time >= head.time && !(keys & other)) requireAction = false;
    if (stable && time < o.time) return;
    const mask = time >= head.time && requireAction && action ? action : 15;
    if (!(keys & mask)) {
      tracking = false;
      return;
    }
    const span = clamp((time - o.time) / duration) * o.spans;
    const [px, py] = at(o, 1 - Math.abs((span % 2) - 1));
    const justHit = !stable && head.result && time === head.time;
    const radius = field.radius * (tracking || justHit ? 2.4 : 1);
    tracking = Math.hypot(field.x(px, i) - x, field.y(py, i) - y) <= radius;
  }

  function advance(time: number) {
    while (frame < r.frames.length && r.frames[frame]![0] <= time) update(r.frames[frame++]!);
    if (r.frames[frame - 1]?.[0] !== time) {
      const cursor = sample(r, time);
      if (cursor) update(cursor);
    }
  }

  advance(o.time);
  return (time: number, tail: boolean) => {
    // Stable tests once, exactly 36 ms early (or halfway for short sliders).
    // Lazer can collect the tail throughout the last 36 ms, once the prior
    // tick or repeat and the head have been judged.
    const checkpoint = tail ? time - (stable ? Math.min(36, duration / 2) : 36) : time;
    const due = stable ? Math.floor(checkpoint) : Math.max(head.time, checkpoint);
    lastCheck = Math.max(lastCheck, due);
    advance(lastCheck);
    if (!stable && tail && !tracking) {
      while (frame < r.frames.length && r.frames[frame]![0] <= time && !tracking)
        update(r.frames[frame++]!);
      if (!tracking && time > lastCheck) advance(time);
    }
    return tracking;
  };
}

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
    r.mods & (8192 | 2097152) ||
    (r.mode !== 2 && (r.mods & 128 || r.lazer?.mods?.some((m) => m.acronym === 'RX'))) ||
    // Standard-to-Catch maps use the same nested fruit generator as native
    // Catch. Taiko and mania conversions do not yet have equivalent objects.
    (map.mode !== r.mode && !(map.mode === 0 && r.mode === 2)) ||
    r.lazer?.mods?.some((m) => ['RD', 'TP', 'AP', 'AS', 'RA'].includes(m.acronym))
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
  const presses = r.mode < 2 ? headInputs(r) : [];
  const cl = r.lazer?.mods?.find((m) => m.acronym === 'CL');
  const lock = cl ? cl.settings?.classic_note_lock !== false : classic(r);
  const stableMania = mania && r.version < 30_000_000;
  const singleHold = stableMania && !(r.mods & (1 << 29));
  const legacySlider = classicSlider(r);
  const stableOsu = r.mode === 0 && r.version < 30_000_000;
  const stableV2 = stableOsu && !!(r.mods & (1 << 29));
  const sliderPresses = new Map<number, Press>();
  const alwaysTail = cl ? cl.settings?.always_play_tail_sample !== false : classic(r);
  const w = windows(field, r);
  const traces = mania ? judgeMania(map, r, field) : undefined;
  if (mania && !traces) return unavailable;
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
      const judgement = judgeCatch(obj, r, field);
      if (!judgement) continue;
      const success = !judgement.result.endsWith('miss');
      const small = obj.kind === 'tiny';
      const result = outcome(obj.time, success ? 3 : 0);
      result.catchResult = judgement.result;
      if (judgement.uncertain) result.uncertain = true;
      if (small || obj.kind === 'banana') result.combo = 'keep';
      if (obj.kind === 'banana') result.counts = false;
      events.push(result);
      if (obj.kind === 'banana') continue;
      // Tiny droplets affect accuracy but never count as combo misses.
      if (!small) {
        const source = map.objects[obj.index]!;
        const node =
          source.kind === 'slider' && obj.kind === 'fruit'
            ? Math.round(
                ((obj.time - source.time) * source.spans) / Math.max(1, source.end - source.time),
              )
            : undefined;
        const edge =
          node === undefined ? undefined : source.samples?.edges?.find((e) => e.node === node);
        record(
          {
            time: obj.time,
            label: obj.kind === 'fruit' ? 'Fruit' : 'Droplet',
            error: success ? 0 : null,
            miss: !success,
            sound: edge?.sound ?? obj.sound,
            samples: edge ?? source.samples,
            sampleTime: obj.kind === 'droplet' ? source.time + 6 : obj.time + 5,
            sample: obj.kind === 'droplet' ? 'tick' : undefined,
          },
          obj.time,
        );
      }
    }
  }
  // Match standard clicks chronologically. A later target in lazer can
  // force an earlier head to miss. Classic keeps the earlier note locked.
  if (r.mode === 0) {
    // Stable evaluates input before expiring the previous note. An edge
    // exactly on the exclusive 50 boundary can miss, but cannot skip it.
    // A short stable slider stops accepting presses when the slider ends.
    const expired = (o: HitObject, time: number) =>
      time > o.time + (stableOsu ? Math.ceil(w.meh) : w.meh) ||
      (stableOsu && o.kind === 'slider' && time > o.end);
    let first = 0;
    for (const press of presses) {
      const [time, px, py] = frames[press.index]!;
      while (first < map.objects.length) {
        const o = map.objects[first]!;
        if (lock && o.end > o.time && time < o.end) break;
        if (o.kind === 'spinner' || heads[first] || expired(o, time) || o.time < startTime - w.meh)
          first++;
        else break;
      }
      let blocking: HitObject | undefined;
      for (let i = first; i < map.objects.length; i++) {
        if (++work > budget) return unavailable;
        const o = map.objects[i]!;
        if (o.time - time > w.miss) break;
        if (o.kind === 'spinner' || heads[i] || expired(o, time)) {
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
        if (result && o.kind === 'slider') sliderPresses.set(i, press);
        break;
      }
    }
  }
  if (r.mode !== 2)
    for (const [i, o] of map.objects.entries()) {
      if (o.time > end) break;
      if (events.length > maxEvents) return unavailable;
      const trace = traces?.[i];
      const late = w.meh;
      if (mania ? !trace : o.time < startTime - late) continue;
      if (o.kind === 'spinner') {
        if (r.mode !== 0 || o.end > end) continue;
        let previous: number | undefined,
          angle = 0,
          partialSpin = 0,
          peak = 0;
        const frame = 1000 / 60;
        let step = frame,
          velocity = 0,
          target = 0,
          stationary = 0,
          lastTime = o.time;
        const accel = 0.00008 + Math.max(0, 5000 - (o.end - o.time)) / 2000000;
        for (let j = Math.max(0, frameIndex(frames, o.time)); j < frames.length; j++) {
          const [t, x, y, key] = frames[j]!;
          if (t >= o.end) break;
          if (++work > budget) return unavailable;
          if (stableOsu) {
            const a = Math.atan2(y - 192, x - 256);
            const dt = Math.max(0, t - lastTime);
            lastTime = t;
            if (dt > 0) {
              const limit = (accel * dt) / r.rate;
              velocity =
                r.mods & 4096
                  ? 0.03
                  : clamp(velocity + clamp(target - velocity, -limit, limit), -0.05, 0.05);
              angle += Math.abs(velocity * dt);
              const blend = Math.pow(0.999, dt);
              step = blend * step + (1 - blend) * dt;
              const delta =
                previous === undefined || !(key & 15)
                  ? 0
                  : Math.atan2(Math.sin(a - previous), Math.cos(a - previous));
              if (!delta) target = ++stationary === 1 ? target / 3 : 0;
              else {
                stationary = 0;
                target = delta / (step / r.rate > frame * 1.04 ? dt / r.rate : frame);
              }
            }
            previous = a;
            continue;
          }
          if (!(key & 15)) {
            previous = undefined;
            continue;
          }
          const a = Math.atan2(y - 192, x - 256);
          if (previous !== undefined && t >= o.time) {
            const delta = Math.atan2(Math.sin(a - previous), Math.cos(a - previous));
            partialSpin += delta * r.rate;
            peak = Math.max(peak, Math.abs(partialSpin));
            while (Math.abs(partialSpin) >= 2 * Math.PI) {
              angle += 2 * Math.PI;
              partialSpin -= Math.sign(partialSpin) * 2 * Math.PI;
              peak = Math.abs(partialSpin);
            }
          }
          previous = a;
        }
        const rpm = field.od < 5 ? 90 + field.od * 12 : 150 + (field.od - 5) * 15;
        const required = Math.floor(((o.end - o.time) * rpm) / 60000 + 0.0001);
        const turns = (angle + peak) / (2 * Math.PI);
        const fraction = required ? turns / required : 1;
        const result =
          r.mods & 4096 || fraction >= 1 ? 3 : fraction > 0.9 ? 2 : fraction > 0.75 ? 1 : 0;
        const spinner = outcome(o.end, result);
        const completed = Math.floor(turns);
        const maxRpm = field.od < 5 ? 250 + 26 * field.od : 380 + 10 * (field.od - 5);
        const cap = Math.floor(((o.end - o.time) * maxRpm) / 60000 + 0.0001);
        const regular = required + 2;
        spinner.bonus = stableOsu
          ? completed * 100 + Math.max(0, completed - regular) * 1000
          : Math.min(completed, regular) * 10 +
            Math.max(0, Math.min(completed, cap) - regular) * 50;
        heads[i] = spinner;
        events.push(spinner);
        record(
          {
            time: o.end,
            label: 'Spinner',
            error: result ? 0 : null,
            miss: !result,
            sound: o.sound,
            samples: o.samples,
            sampleTime: o.end + 5,
          },
          o.end,
        );
        continue;
      }
      if (drum && o.kind === 'slider') continue;
      let head = trace ? outcome(trace.head.time, trace.head.result, trace.head.error) : heads[i];
      if (drum) {
        while (start < presses.length && frames[presses[start]!.index]![0] < o.time - w.miss)
          start++;
        const expected = o.sound & 10 ? 10 : 5;
        for (let j = start; j < presses.length; j++) {
          const step = presses[j]!;
          const t = frames[step.index]![0];
          const delta = t - o.time;
          if (delta > late) break;
          if (++work > budget) return unavailable;
          if (!step.pressed) continue;
          const result = step.pressed & expected ? grade(w, delta) : 0;
          // Strong hits use both hands. Don't spend a second simultaneous strike twice.
          for (let k = j; k < presses.length && frames[presses[k]!.index]![0] === t; k++) {
            if (++work > budget) return unavailable;
            presses[k]!.pressed = 0;
          }
          head = outcome(t, result, result ? delta : null);
          break;
        }
      }
      if (!head) {
        const expired =
          stableOsu && o.kind === 'slider' ? Math.min(o.end, o.time + late) : o.time + late;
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
      const edges = o.samples?.edges;
      const first = edges?.[0]?.node === 0 ? edges[0] : undefined;
      // LegacyBeatmapDecoder samples 5 ms after each node or non-slider end.
      const f = {
        time: o.time,
        label,
        error: head.error,
        miss: !head.result,
        sound: first?.sound ?? o.sound,
        samples: first ?? o.samples,
        sampleTime: (o.kind === 'slider' ? o.time : o.end) + 5,
      };
      // A missed classic slider head can be recovered for partial credit.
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
        const firstFrame = frameIndex(frames, Math.ceil(Math.min(o.time, head.time)) - 1) + 1;
        work += frameIndex(frames, Math.max(o.end, head.time)) + 1 - firstFrame;
        if (work > budget) return unavailable;
        const trackedAt = sliderTracker(r, field, o, i, head, sliderPresses.get(i), firstFrame);
        let collected = Number(!!head.result),
          lost = false;
        head.counts = !legacySlider;
        head.sliderPart = 'head';
        head.bonus = head.result ? 30 : 0;
        let edgeIndex = first ? 1 : 0;
        for (let span = 0; span < o.spans; span++) {
          const edge = edges?.[edgeIndex]?.node === span + 1 ? edges[edgeIndex++] : undefined;
          const reverse = span % 2 === 1;
          for (let j = 0; j <= o.ticks.length; j++) {
            if (++work > budget) return unavailable;
            const turn = j === o.ticks.length,
              tail = turn && span === o.spans - 1;
            const p = turn ? (reverse ? 0 : 1) : o.ticks[reverse ? o.ticks.length - j - 1 : j]!;
            const t = turn && tail ? o.end : o.time + duration * (span + (reverse ? 1 - p : p));
            if (t > end) break;
            const tracked = trackedAt(t, tail);
            if (tracked) collected++;
            if (!tracked && !tail && head.result && t >= head.time && !lost) {
              broken(t, 'Slider break');
              lost = true;
            }
            const part = outcome(t, tracked ? 3 : 0);
            part.sliderPart = tail ? 'end' : 'tick';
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
                if (stableV2 && part.result && head.result < part.result)
                  part.result = head.result || 1;
                if (r.version >= 30_000_000) part.combo = part.result ? 'add' : 'break';
                if (partial) {
                  if (collected) broken(o.time, 'Slider break');
                  else record({ ...f, label: 'Slider' }, head.time);
                }
              }
            }
            events.push(part);
            if (tracked || (tail && alwaysTail && (r.version >= 30_000_000 || collected)))
              sounds.push({
                time: t,
                label: turn ? 'Slider edge' : 'Slider tick',
                error: 0,
                miss: false,
                sound: turn ? (edge?.sound ?? o.sound) : 0,
                samples: turn ? (edge ?? o.samples) : o.samples,
                sampleTime: turn ? t + 5 : o.time + 6,
                sample: turn ? 'edge' : 'tick',
              });
          }
        }
      } else if (mania && o.kind === 'hold' && o.end > o.time) {
        if (singleHold) {
          // A stable hold contributes its single grade to combo when it
          // resolves. Counting the head here inflates streaks before drops.
          head.counts = false;
          if (head.result) head.combo = 'keep';
        }
        if (trace?.body) {
          if (trace.body.length + events.length > maxEvents) return unavailable;
          for (const time of trace.body) events.push({ ...outcome(time, 3), counts: false });
        }
        const lost = trace?.breakTime !== undefined;
        if (trace?.breakTime !== undefined && head.result) {
          broken(trace.breakTime, 'Hold break');
          events.push({ ...outcome(trace.breakTime, 0), counts: false });
        }
        if (trace?.tail) {
          const tail = outcome(trace.tail.time, trace.tail.result, trace.tail.error);
          if (!singleHold) tail.holdRelease = true;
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
    const mask = keys(f, r, i);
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
