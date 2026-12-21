import type { Beatmap, Replay } from './model.ts';
import { clamp } from './playfield.ts';

const endTimes = new WeakMap<Beatmap, number>();
export function lastEnd(map: Beatmap) {
  let end = endTimes.get(map);
  if (end === undefined) {
    end = map.objects.reduce((latest, object) => Math.max(latest, object.end), 0);
    endTimes.set(map, end);
  }
  return end;
}

function multiplier(input: unknown, fallback: number) {
  return typeof input === 'number' && Number.isFinite(input) && input >= 0.1 && input <= 4
    ? input
    : fallback;
}

// ModTimeRamp operates in chart time. A seek should have the same speed
// as continuously playing to that point, regardless of the user's review speed.
export function rateAt(map: Beatmap, replay: Replay, time: number) {
  const ramp = replay.lazer?.mods?.find((m) => m.acronym === 'WU' || m.acronym === 'WD');
  if (!ramp) return replay.rate;
  const initial = multiplier(ramp.settings?.initial_rate, 1);
  const final = multiplier(ramp.settings?.final_rate, ramp.acronym === 'WU' ? 1.5 : 0.75);
  const start = map.objects[0]?.time ?? 0;
  const portion = clamp((time - start) / Math.max(1, (lastEnd(map) - start) * 0.75));
  const scaled = (initial + (final - initial) * portion) * 100;
  return (scaled % 2 === 0.5 ? Math.floor(scaled) : Math.round(scaled)) / 100;
}

export function pitchFollowsRate(replay: Replay) {
  const mods = replay.lazer?.mods;
  if (!mods) return !!(replay.mods & 512);
  return mods.some(({ acronym, settings }) => {
    if (acronym === 'NC' || acronym === 'DC') return true;
    if (acronym === 'WU' || acronym === 'WD') return settings?.adjust_pitch !== false;
    return (acronym === 'DT' || acronym === 'HT') && settings?.adjust_pitch === true;
  });
}

// Stable's synthetic skip frames are removed by the Rust decoder. A positive
// first real frame preserves the recorded intro skip without trimming the map.
export function playbackStart(map: Beatmap | null, replay: Replay | null) {
  if (!map || !replay || replay.auto) return 0;
  return Math.max(0, Math.min(replay.frames[0]?.[0] ?? 0, map.objects[0]?.time ?? 0));
}
