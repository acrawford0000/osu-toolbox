import { rateAt } from './clock.ts';
import { frameIndex, type Beatmap, type Replay } from './model.ts';
import type { Playfield } from './playfield.ts';
import { grade, inputOffset, holdGrade, windows, type Grade } from './windows.ts';

type Strike = {
  missedError?: number;
  order?: number;
  time: number;
  result: Grade;
  error: number | null;
};
type NoteTrace = {
  head: Strike;
  tail?: Strike;
  breakTime?: number;
  breakOrder?: number;
  body?: number[];
};

function strike(time: number, result: Grade, error: number | null = null): Strike {
  // Preserve a timed miss for diagnostics without adding it to hit errors.
  if (!result && error !== null) return { time, result, error: null, missedError: error };
  return { time, result, error };
}

// A regrip can still earn up to Good on a stable single-grade hold.
function capBrokenHold(value: Grade, dropped: boolean): Grade {
  return dropped && (value === 3 || value === 5) ? 4 : value;
}

// Index changes only. Alternating down/up frame indices keep two changes at the
// same millisecond distinct. Chords advance each affected lane independently.
function laneInputs(r: Replay, columns: number) {
  const lanes = Array.from({ length: columns }, () => [] as number[]);
  const mask = (1 << columns) - 1;
  let previous = 0,
    count = 0;
  for (const [frame, [, bits]] of r.frames.entries()) {
    for (let changed = (bits ^ previous) & mask; changed; changed &= changed - 1) {
      if (++count > 4_000_000) return;
      lanes[31 - Math.clz32(changed & -changed)]!.push(frame);
    }
    previous = bits;
  }
  return lanes;
}

/** Each lane owns a forward-only cursor. Never use the saved score to assign inputs. */
export function judgeMania(map: Beatmap, replay: Replay, field: Playfield) {
  const { frames } = replay;
  const inputs = laneInputs(replay, field.columns);
  if (!inputs) return;
  const notes = inputs.map(() => [] as number[]);
  map.objects.forEach((o, i) => notes[field.lane(o.x)]!.push(i));
  const traces = new Array<NoteTrace | undefined>(map.objects.length);
  const stable = replay.version < 30_000_000;
  const scoreV2 = stable && !!(replay.mods & (1 << 29));
  const single = stable && !scoreV2;
  let bodyWork = 0;
  let bodyTicks = 0;
  const start = frames[0]![0],
    end = frames.at(-1)![0];
  const base = windows(field, replay);
  const earlyGate = scoreV2 ? Math.min(base.miss, Math.floor(188 - 3 * field.od)) : Infinity;
  const ramp = replay.lazer?.mods?.some((m) => m.acronym === 'WU' || m.acronym === 'WD');
  const at = (time: number) => (ramp ? windows(field, replay, rateAt(map, replay, time)) : base);

  // Only real updates can close a release window. A press on that update
  // is processed before the automatic judgement of a dropped hold.
  function firstFrame(time: number) {
    const k = frameIndex(frames, time);
    return frames[k]?.[0] === time ? time : (frames[k + 1]?.[0] ?? Infinity);
  }

  for (const [lane, indices] of notes.entries()) {
    const keys = inputs[lane]!;
    const edgeTime = (edge: number) => frames[keys[edge] ?? -1]?.[0] ?? Infinity;
    // Lazer applies releases before presses in one state change. Distinct
    // changes retain their order even when the replay rounds them to one ms.
    const edgeOrder = (edge: number) =>
      keys[edge]! * 2 * field.columns + (edge % 2 ? 0 : field.columns) + lane;
    let key = 0,
      unlocked = -Infinity;
    for (const [n, i] of indices.entries()) {
      const o = map.objects[i]!;
      if (o.time > end + at(o.time).miss) break;
      const w = at(o.time);
      const late = stable ? Math.floor(w.ok) : w.meh;
      const deadline = o.time + late;
      if (deadline < start) continue;
      const next = map.objects[indices[n + 1] ?? -1]?.time ?? Infinity;
      const hold = o.kind === 'hold' && o.end > o.time;
      // Stable ScoreV2's early input gate operates in map time. Keep it
      // separate from the rate-adjusted windows that grade an accepted hit.
      const earliest = Math.max(unlocked, o.time - Math.min(w.miss, earlyGate));
      while (key < keys.length && edgeTime(key) < earliest) key += 2;
      const down = edgeTime(key);
      // Lazer passes input to the next note once its start time arrives.
      // Stable protects an early hit until that hit's own start.
      const accepted = stable ? down < deadline : down <= deadline && down < next;
      const expired = !stable && down >= next ? Math.min(deadline, down) : deadline;
      // CanBeHit includes the last Meh instant. An export can stop there
      // without a release or press proving a miss. Keep forced misses when a
      // press on the next note closes this one at that same time.
      if (!accepted && (expired > end || (!stable && expired === end && down > end))) continue;
      const head = accepted
        ? strike(down, grade(w, down - o.time + inputOffset(replay, keys[key]!)), down - o.time)
        : strike(single ? firstFrame(expired) : expired, 0);
      if (!stable && accepted) head.order = edgeOrder(key);
      const trace: NoteTrace = { head };
      traces[i] = trace;
      if (!hold) {
        if (accepted) {
          key += 2;
          if (stable) unlocked = o.time;
        }
        continue;
      }

      const tail = at(o.end);
      const bound = stable ? Math.floor(tail.ok) * (single ? 1 : 1.5) : tail.meh * 1.5;
      const expiry = o.end + bound;
      const tailStart = o.end - Math.floor(tail.meh);
      const headClose = o.time + Math.floor(w.meh);
      // Lazer can regrip through the normal Meh window, never at or after
      // the next note's start. Only the release gets the 1.5x lenience.
      const regripEnd = o.end + tail.meh;
      // In short holds, the head and release windows overlap. A key
      // already up when the head window closes cannot recover the tail.
      if (single && down > headClose && headClose >= tailStart && firstFrame(headClose) < down) {
        trace.tail = strike(firstFrame(headClose), 0);
        continue;
      }
      let missedAt = expiry;
      const firstPress = key;
      while (key < keys.length) {
        const press = edgeTime(key);
        if (stable ? press >= expiry : press >= next || press > regripEnd) break;
        const release = edgeTime(key + 1);
        // Lazer lets an already judged hold share a regrip with the next
        // head. Column.OnNewResult only closes earlier notes on a hit.
        const shared =
          !stable &&
          (!accepted || key !== firstPress) &&
          o.end < next &&
          press >= next - at(next).miss;
        if (shared && grade(at(next), press - next + inputOffset(replay, keys[key]!)) > 0) {
          trace.tail = strike(press, 0);
          break;
        }
        if (!shared) key += 2;
        const dropped = trace.breakTime !== undefined;
        // Stable awards combo while the key is held. Use the first recorded
        // update at each 100 ms boundary measured from the press. An up
        // transition on that update takes priority. Regrips restart the clock.
        if (single) {
          const stop = Math.min(o.end, end);
          let nextTick = press + 100;
          for (let j = frameIndex(frames, press) + 1; j < frames.length; j++) {
            const t = frames[j]![0];
            if (t > stop || t >= release) break;
            if (++bodyWork > 4_000_000) return;
            if (t < nextTick) continue;
            if (++bodyTicks > 200_000) return;
            (trace.body ??= []).push(t);
            nextTick += 100;
          }
        }
        if (stable ? release >= expiry : release > expiry) {
          if (single) {
            // Stable stops accepting releases at late OK, but grades a
            // continuous hold at the first update through the 50 window.
            const time = firstFrame(o.end + Math.floor(tail.meh));
            missedAt = time;
            if (time <= end) {
              const value = holdGrade(w, press - o.time, time - o.end);
              trace.tail = strike(time, capBrokenHold(value, dropped));
            }
          }
          break;
        }
        const delta = release - o.end;
        const early = stable ? -Math.floor(tail.meh) : -1.5 * tail.miss;
        if (delta < early) {
          if (!dropped) {
            trace.breakTime = release;
            if (!stable) trace.breakOrder = edgeOrder(shared ? key + 1 : key - 1);
            if (shared) break;
          }
          if (scoreV2 && delta >= -tail.meh * 1.5 && edgeTime(key) >= expiry && expiry <= end) {
            trace.tail = strike(expiry, 1, delta);
            break;
          }
          if (
            single &&
            release <= headClose &&
            headClose + 1 >= tailStart &&
            firstFrame(tailStart) < edgeTime(key)
          ) {
            trace.tail = strike(firstFrame(tailStart), 0);
            break;
          }
          continue;
        }
        if (single) {
          // A press before the 50 window has no valid head offset.
          // Stable uses the hold's full span up to its last body millisecond.
          const error = press - o.time < -w.meh ? o.end - o.time - 1 : press - o.time;
          const value = holdGrade(w, error, delta);
          trace.tail = strike(release, capBrokenHold(value, dropped), delta);
        } else {
          const value = grade(
            tail,
            (delta + inputOffset(replay, keys[shared ? key + 1 : key - 1]!)) / 1.5,
          );
          trace.tail = strike(release, value && (dropped || !head.result) ? 1 : value, delta);
          if (!stable) trace.tail.order = edgeOrder(shared ? key + 1 : key - 1);
        }
        break;
      }
      if (!trace.tail && (stable ? missedAt <= end : missedAt < end))
        trace.tail = strike(missedAt, 0);
      if (stable && trace.tail) unlocked = o.time;
    }
  }
  return traces;
}
