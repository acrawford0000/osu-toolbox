import {
  frameIndex,
  sample,
  type Beatmap,
  type Replay,
  type Frame,
  type HitObject,
} from './model.ts';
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
};

// Only ticks and reversals are combo checkpoints after a successful head.
// Lifting between ticks or missing just the tail isn't a slider break.
function sliderBreak(o: HitObject, index: number, r: Replay, field: Playfield, hitTime: number) {
  const duration = (o.end - o.time) / o.spans;
  const ticks = o.ticks;
  for (let span = 0; span < o.spans; span++) {
    const reverse = span % 2 === 1;
    for (let j = 0; j <= ticks.length; j++) {
      const turn = j === ticks.length;
      if (turn && span === o.spans - 1) break;
      const progress = turn ? (reverse ? 0 : 1) : ticks[reverse ? ticks.length - j - 1 : j]!;
      const t = o.time + duration * (span + (reverse ? 1 - progress : progress));
      if (t < hitTime) continue;
      const cursor = sample(r, t);
      if (!cursor) return;
      const [x, y] = at(o, progress);
      if (
        !keys(cursor, r) ||
        Math.hypot(field.x(x, index) - cursor[1], field.y(y, index) - cursor[2]) >
          field.radius * 2.4
      )
        return t;
    }
  }
}

export function review(map: Beatmap, r: Replay) {
  const field = playfield(map, r),
    frames = r.frames;
  const findings: Finding[] = [];
  let lastKeys = 0;
  const presses: { index: number; pressed: number }[] = [];
  const isMania = r.mode === 3;
  const window = isMania
    ? 174 - 3 * field.od
    : r.mode === 1
      ? 120 - 8 * field.od
      : 200 - 10 * field.od;
  const density = Array<number>(300).fill(0);
  const end = frames.at(-1)?.[0] ?? 0;
  for (let index = 0; index < frames.length; index++) {
    const now = keys(frames[index]!, r),
      pressed = now & ~lastKeys;
    if (pressed) presses.push({ index, pressed });
    lastKeys = now;
  }
  let start = 0,
    work = 0,
    total = 0,
    sum = 0,
    squares = 0;
  const unreliable =
    !!(r.mods & (128 | 8192 | 2097152)) ||
    map.mode !== r.mode ||
    r.lazer?.mods?.some((m) => ['RD', 'TP', 'AP', 'RX', 'WU', 'WD', 'AS'].includes(m.acronym));
  const hits: Finding[] = [];
  const misses: Finding[] = [];
  const breaks: Finding[] = [];
  const unavailable = {
    findings: [],
    hits: [],
    misses: [],
    breaks: [],
    ur: null,
    density,
    available: false,
  };
  for (const [i, o] of map.objects.entries()) {
    if (o.time > end) break;
    const bucket = Math.floor(clamp(o.time / Math.max(end, 1), 0, 0.999999) * density.length);
    density[bucket] = density[bucket]! + 1;
    if (unreliable || o.kind === 'spinner' || o.time < frames[0]![0] - window) continue;
    while (start < presses.length && frames[presses[start]!.index]![0] < o.time - window) start++;
    const x = field.x(o.x, i),
      y = field.y(o.y, i);
    let offset: number | null = null,
      hitTime = o.time,
      hitIndex = -1;
    if (r.mode === 2) {
      const cursor = sample(r, o.time);
      if (!cursor || o.kind !== 'circle') continue;
      if (Math.abs(cursor[1] - x) <= field.radius * 1.8) offset = 0;
    } else {
      const expected = isMania ? 1 << field.lane(o.x) : r.mode === 1 ? (o.sound & 10 ? 10 : 5) : 15;
      for (let j = start; j < presses.length; j++) {
        const step = presses[j]!,
          [t, px, py] = frames[step.index]!;
        if (t > o.time + window) break;
        if (++work > 4_000_000) return unavailable;
        const common = step.pressed & expected;
        if (!common || (r.mode === 0 && Math.hypot(x - px, y - py) > field.radius)) continue;
        step.pressed &= ~(common & -common);
        offset = t - o.time;
        hitTime = t;
        hitIndex = step.index;
        break;
      }
    }
    const f = {
      time: o.time,
      label:
        o.kind === 'slider'
          ? 'Slider head'
          : o.kind === 'hold'
            ? 'Hold head'
            : r.mode === 1
              ? 'Drum note'
              : r.mode === 2
                ? 'Fruit'
                : isMania
                  ? 'Note'
                  : 'Hit circle',
      error: offset,
      miss: offset === null,
      sound: o.sound,
    };
    findings.push(f);
    if (offset === null) misses.push(f);
    else {
      hits.push({ ...f, time: hitTime });
      // Report the first lost checkpoint for each sustained note separately
      // from its head, without adding a hitsound or an error sample.
      let lost: number | undefined;
      if (r.mode === 0 && o.kind === 'slider' && o.end > o.time) {
        work += o.spans * (o.ticks.length + 1);
        if (work > 4_000_000) return unavailable;
        lost = sliderBreak(o, i, r, field, hitTime);
      } else if (isMania && o.kind === 'hold') {
        const lane = 1 << field.lane(o.x);
        // Allow the tail's 1.5x release window. Check recorded changes in
        // source order so even a short release followed by a re-press counts.
        const cutoff = o.end - 1.5 * (151 - 3 * field.od) * r.rate;
        for (let j = hitIndex + 1; j < frames.length && frames[j]![0] < cutoff; j++) {
          if (++work > 4_000_000) return unavailable;
          if (!(keys(frames[j]!, r) & lane)) {
            lost = frames[j]![0];
            break;
          }
        }
      }
      if (lost !== undefined) {
        const issue = {
          time: lost,
          label: isMania ? 'Hold break' : 'Slider break',
          error: null,
          miss: false,
          sound: 0,
        };
        breaks.push(issue);
        findings.push(issue);
      }
      if (r.mode !== 2) {
        total++;
        sum += offset;
        squares += offset ** 2;
      }
    }
  }
  hits.sort((a, b) => a.time - b.time);
  if (breaks.length) {
    breaks.sort((a, b) => a.time - b.time);
    findings.sort((a, b) => a.time - b.time);
  }
  return {
    findings,
    hits,
    misses,
    breaks,
    ur: total >= 2 ? 10 * Math.sqrt(Math.max(0, squares / total - (sum / total) ** 2)) : null,
    density,
    available: !unreliable && findings.length > 0,
  };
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
