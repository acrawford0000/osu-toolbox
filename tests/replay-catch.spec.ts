import { expect, test } from '@playwright/test';
import {
  catchIndex,
  catchObjects,
  caught,
  catchWidth,
  judgeCatch,
} from '../modules/replay-viewer/src/catch.ts';
import { playfield } from '../modules/replay-viewer/src/playfield.ts';
import { review } from '../modules/replay-viewer/src/review.ts';
import type { Beatmap, HitObject, Replay } from '../modules/replay-viewer/src/model.ts';

function object(time: number, x: number, extra?: Partial<HitObject>): HitObject {
  return {
    time,
    end: time,
    kind: 'circle',
    x,
    y: 120,
    sound: 0,
    path: [],
    ticks: [],
    spans: 1,
    combo: false,
    ...extra,
  };
}

function beatmap(objects: HitObject[], mode = 2): Beatmap {
  return {
    offset: 0,
    stackLeniency: 0.7,
    title: 'Catch',
    artist: '',
    creator: '',
    version: '',
    mode,
    ar: 5,
    cs: 5,
    od: 5,
    objects,
  };
}

const replay: Replay = {
  date: '',
  version: 30000016,
  hash: 'a'.repeat(32),
  player: 'Player',
  mode: 2,
  mods: 0,
  rate: 1,
  accuracy: null,
  misses: 0,
  score: 0,
  combo: 0,
  frames: [],
};

test('review keeps separate Catch grades on a converted map and excludes bonus from accuracy', () => {
  const map = beatmap(
    [object(100, 250), object(200, 20), object(300, 100, { kind: 'spinner', end: 600 })],
    0,
  );
  const run: Replay = {
    ...replay,
    mods: 128,
    frames: [
      [0, 250, 0, 0],
      [700, 250, 0, 0],
    ],
  };
  const a = review(map, run);
  expect(a.available).toBe(true);
  expect(a.events.filter((e) => e.counts).map((e) => e.catchResult)).toEqual(['great', 'miss']);
  expect(a.events.some((e) => !e.counts && e.combo === 'keep')).toBe(true);
  expect(a.misses.map((f) => f.time)).toEqual([200]);
  expect(review(map, { ...run, mods: 0, mode: 3 }).available).toBe(false);
});

test('reversed juice streams use reverse tick times and the legacy tail subdivision', () => {
  const map = beatmap(
    [
      object(100, 90, {
        kind: 'slider',
        end: 1200,
        spans: 2,
        path: [
          [90, 120],
          [450, 120],
        ],
        ticks: [0.25, 0.5],
      }),
      object(900, 120),
    ],
    0,
  );
  const values = catchObjects(map, replay)!;
  expect(values.filter(({ kind }) => kind === 'fruit').map(({ time, x }) => [time, x])).toEqual([
    [100, 90],
    [650, 450],
    [900, 120],
    [1200, 90],
  ]);
  expect(values.filter(({ kind }) => kind === 'droplet').map(({ time, x }) => [time, x])).toEqual([
    [237.5, 180],
    [375, 270],
    [925, 270],
    [1062.5, 180],
  ]);
  expect(values.filter(({ kind }) => kind === 'tiny').map(({ time }) => time)).toEqual([
    168.5, 306.5, 443.75, 512.5, 581.25, 718.75, 787.5, 856.25, 993.5, 1113.5,
  ]);
  expect(values.every(({ index, time }) => index === (time === 900 ? 1 : 0))).toBe(true);
  expect(catchIndex(values, 650)).toBe(8);
  expect(catchIndex(values, 650, true)).toBe(9);
  expect(catchObjects(map, { ...replay, rate: 1.5 })).toBe(values);
});

test('seeded bananas and droplets remain deterministic after mirroring', () => {
  const map = beatmap([
    object(50, 90, {
      kind: 'slider',
      end: 550,
      path: [
        [90, 120],
        [220, 120],
      ],
      ticks: [0.5],
    }),
    object(605.25, 256, { kind: 'spinner', end: 915.25 }),
  ]);
  const values = catchObjects(map, replay)!;
  const mirrored = catchObjects(map, { ...replay, mods: 1 << 30 })!;
  const bananas = values.filter(({ kind }) => kind === 'banana');
  expect(bananas.map(({ time }) => time)).toEqual([605, 682.5, 760, 837.5, 915]);
  expect(new Set(bananas.map(({ x }) => x)).size).toBe(5);
  for (const [i, object] of values.entries()) {
    expect(mirrored[i]?.time).toEqual(object.time);
    expect(mirrored[i]?.kind).toEqual(object.kind);
    expect(mirrored[i]?.x).toBeCloseTo(512 - object.x, 9);
  }
  expect(catchObjects(map, replay)).toBe(values);
});

test('the CS-scaled catching range uses interpolated replay X and stops when frames end', () => {
  const map = beatmap([object(25, 234.5), object(40, 380), object(90, 205)]);
  const cursor: Replay = {
    ...replay,
    frames: [
      [0, 170, 0, 1],
      [50, 215, 0, 0],
    ],
  };
  const field = playfield(map, cursor);
  const objects = catchObjects(map, cursor)!;
  expect(catchWidth(field)).toBeCloseTo(85.4);
  expect(catchWidth(playfield({ ...map, cs: 3 }, cursor))).toBeCloseTo(109.312);
  expect(caught(objects[0]!, cursor, field)).toBe(true);
  expect(caught(objects[1]!, cursor, field)).toBe(false);
  expect(caught(objects[2]!, cursor, field)).toBe(false);
  expect(objects[0]!.hyperDash).toBe(true);
});

test('Hard Rock offsets nearby fruit ahead of Mirror and rejects unrelated conversions', () => {
  const map = beatmap([object(50, 100), object(300, 105), object(540, 110)]);
  const hard = { ...replay, mods: 16 };
  const objects = catchObjects(map, hard)!;
  expect(objects.map(({ x }) => x).slice(0, 2)).toEqual([100, 110]);
  expect(objects[2]!.x).not.toEqual(110);
  const mirrored = catchObjects(map, { ...hard, mods: hard.mods | (1 << 30) })!;
  expect(mirrored.map(({ x }) => x)).toEqual(objects.map(({ x }) => 512 - x));
  expect(catchObjects({ ...map, mode: 3 }, replay)).toBeNull();
});

test('catch movement refines a rounded boundary without changing the recording', () => {
  const map = beatmap([object(100, 242.8)]);
  const attempt: Replay = {
    ...replay,
    frames: [
      [90, 195, 0, 0],
      [110, 205.25, 0, 0],
    ],
  };
  const field = playfield(map, attempt);
  const fruit = catchObjects(map, attempt)![0]!;
  // The half-width is 42.7. A 20.5 ms walk constrains the frames
  // to 89.75 and 110.25 at the midpoint of their feasible range.
  const edge = { ...fruit, x: 242.9 };
  const refined = { ...attempt, catchOffsets: [-250, 250] };
  expect(judgeCatch(edge, attempt, field)?.result).toBe('miss');
  expect(caught(edge, refined, field)).toBe(true);
  expect(caught(edge, attempt, field)).toBe(false);
  expect(judgeCatch(edge, refined, field)).toEqual({ result: 'great', uncertain: true });
  expect(judgeCatch(edge, { ...attempt, catchOffsets: [-250] }, field)?.result).toBe('miss');
  expect(judgeCatch({ ...edge, time: 111 }, refined, field)).toBeNull();
  expect(attempt.frames.map((f) => f[0])).toEqual([90, 110]);
});

test('Catch keeps distinct fruit, droplet, tiny and bonus judgements and flags ambiguous export edges', () => {
  const map = beatmap([object(100, 242.5)]);
  const attempt: Replay = {
    ...replay,
    frames: [
      [90, 190, 0, 0],
      [110, 210, 0, 0],
    ],
  };
  const field = playfield(map, attempt);
  const fruit = catchObjects(map, attempt)![0]!;
  expect(judgeCatch(fruit, attempt, field)).toEqual({ result: 'great', uncertain: true });
  expect(judgeCatch({ ...fruit, x: 243 }, attempt, field)).toEqual({
    result: 'miss',
    uncertain: true,
  });
  expect(judgeCatch({ ...fruit, kind: 'droplet', x: 230 }, attempt, field)).toEqual({
    result: 'large_tick_hit',
    uncertain: false,
  });
  expect(judgeCatch({ ...fruit, kind: 'droplet', x: 250 }, attempt, field)).toEqual({
    result: 'large_tick_miss',
    uncertain: false,
  });
  expect(judgeCatch({ ...fruit, kind: 'tiny', x: 215 }, attempt, field)?.result).toBe(
    'small_tick_hit',
  );
  expect(judgeCatch({ ...fruit, kind: 'tiny', x: 260 }, attempt, field)?.result).toBe(
    'small_tick_miss',
  );
  expect(judgeCatch({ ...fruit, kind: 'banana', x: 210 }, attempt, field)?.result).toBe(
    'large_bonus',
  );
  expect(judgeCatch({ ...fruit, kind: 'banana', x: 270 }, attempt, field)?.result).toBe(
    'banana_miss',
  );
  expect(judgeCatch({ ...fruit, time: 130 }, attempt, field)).toBeNull();
});

test('Difficulty Adjust offsets fruit without shrinking the catcher and Rotten Fruits reverses judgement', () => {
  const map = beatmap([object(100, 100), object(300, 105), object(325, 460)]);
  const spicy: Replay = {
    ...replay,
    lazer: { mods: [{ acronym: 'DA', settings: { hard_rock_offsets: true } }] },
  };
  expect(catchWidth(playfield(map, spicy))).toBeCloseTo(85.4);
  expect(catchObjects(map, spicy)?.map(({ x }) => x)).toEqual([100, 110, 460]);

  const rotten: Replay = {
    ...spicy,
    lazer: { mods: [{ acronym: 'RF' }] },
    frames: [
      [0, 100, 0, 0],
      [400, 100, 0, 0],
    ],
  };
  const fruit = catchObjects(map, rotten)!;
  const field = playfield(map, rotten);
  expect(fruit.every((piece) => !piece.hyperDash)).toBe(true);
  expect(caught(fruit[0]!, rotten, field)).toBe(true);
  expect(fruit.map((piece) => judgeCatch(piece, rotten, field)?.result)).toEqual([
    'miss',
    'miss',
    'great',
  ]);
});
