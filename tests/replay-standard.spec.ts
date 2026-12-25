import { expect, test } from '@playwright/test';
import type { Beatmap, Frame, HitObject, Replay } from '../modules/replay-viewer/src/model.ts';
import { stablePosition, at } from '../modules/replay-viewer/src/slider-path.ts';
import { review } from '../modules/replay-viewer/src/review.ts';
import { legacyLazerWindows } from '../modules/replay-viewer/src/windows.ts';

const slider: HitObject = {
  kind: 'slider',
  x: 100,
  y: 100,
  time: 1000,
  end: 1500,
  ticks: [],
  spans: 1,
  path: [
    [100, 100],
    [200, 100],
  ],
  combo: false,
  sound: 0,
};

const map: Beatmap = {
  mode: 0,
  title: 'Test',
  artist: '',
  creator: '',
  version: '',
  cs: 5,
  ar: 5,
  od: 10,
  offset: 0,
  stackLeniency: 0.7,
  objects: [slider],
};

const stable: Replay = {
  player: '',
  date: '',
  version: 20250101,
  hash: '',
  mode: 0,
  rate: 1,
  accuracy: null,
  score: 0,
  misses: 0,
  combo: 0,
  mods: 0,
  frames: [],
};
const lazer = { ...stable, version: 30_000_016 };
const v2 = { ...stable, mods: 1 << 29 };

function play(frames: Frame[], replay = stable, object = slider) {
  return review(
    { ...map, objects: [object] },
    { ...replay, frames: [[0, 0, 0, 0], ...frames, [2000, 0, 0, 0]] },
  );
}

test('a simultaneous left and right press supplies two standard actions but a keyboard alias supplies one', () => {
  const objects = [1000, 1030, 1060].map((time) => ({
    ...slider,
    kind: 'circle' as const,
    time,
    end: time,
  }));
  const run = (keys: number) =>
    review(
      { ...map, objects },
      {
        ...stable,
        frames: [
          [0, 0, 0, 0],
          [1000, 100, 100, keys],
          [2000, 0, 0, 0],
        ],
      },
    ).heads.map((h) => h?.result);
  expect(run(15)).toEqual([3, 2, 0]);
  expect(run(5)).toEqual([3, 0, 0]);
});

test('a stable click on the exclusive 50 boundary still encounters the previous note lock', () => {
  const circle = { ...slider, kind: 'circle' as const, end: 1000 };
  const objects = [circle, { ...circle, time: 1100, end: 1100, x: 300 }];
  const run = (time: number) =>
    review(
      { ...map, objects },
      {
        ...stable,
        frames: [
          [0, 0, 0, 0],
          [time, 300, 100, 5],
          [2000, 0, 0, 0],
        ],
      },
    ).heads.map((h) => h?.result);
  expect(run(1100)).toEqual([0, 0]);
  expect(run(1101)).toEqual([0, 3]);
});

test('slider tracking must be regained inside the smaller ball after leaving or releasing', () => {
  const tick = { ...slider, ticks: [0.5] };
  const run = (edge: Frame) =>
    play([[1000, 100, 100, 5], edge, [1250, 150, 150, 5], [1464, 193, 100, 5]], stable, tick);
  expect(run([1100, 120, 150, 5]).tails[0]?.result).toBe(3);
  for (const edge of [
    [1100, 120, 190, 5],
    [1100, 120, 100, 0],
  ] as Frame[]) {
    const result = run(edge);
    expect(result.breaks.map((b) => b.time)).toEqual([1250]);
    expect(result.events.at(-2)).toMatchObject({
      time: 1464,
      bonus: 30,
      combo: 'add',
      counts: false,
    });
    expect(result.tails[0]).toMatchObject({ time: 1500, bonus: 0, result: 2, combo: 'keep' });
  }
});

test('a button already held at the head cannot take over until released', () => {
  const frames: Frame[] = [
    [900, 0, 0, 5],
    [1000, 100, 100, 15],
    [1100, 120, 100, 5],
    [1464, 193, 100, 5],
    [1500, 200, 100, 5],
  ];
  expect(play(frames).tails[0]?.result).toBe(2);
  expect(play(frames, lazer).tails[0]?.bonus).toBe(0);
  frames.splice(3, 0, [1150, 130, 100, 0], [1200, 140, 100, 5]);
  expect(play(frames).tails[0]?.result).toBe(3);
  expect(play(frames, lazer).tails[0]?.bonus).toBe(30);
});

test('stable checks the early tail once and lazer can recover between the window edges', () => {
  const frames: Frame[] = [
    [1000, 100, 100, 1],
    [1464, 193, 100, 0],
    [1480, 196, 100, 1],
    [1490, 198, 100, 0],
  ];
  expect(play(frames).tails[0]).toMatchObject({ result: 2, bonus: 0, combo: 'keep' });
  expect(play(frames, lazer).tails[0]).toMatchObject({
    time: 1480,
    result: 3,
    bonus: 30,
    combo: 'add',
  });
  const classic = { ...lazer, lazer: { mods: [{ acronym: 'CL' }] } };
  expect(play(frames.slice(0, 2), classic).tails[0]).toMatchObject({ result: 2, combo: 'add' });
});

test('short stable sliders check halfway and stop accepting presses at the end', () => {
  const short = { ...slider, end: 1050 };
  const frames: Frame[] = [
    [1000, 100, 100, 5],
    [1025, 150, 100, 5],
    [1026, 150, 100, 0],
  ];
  expect(play(frames, stable, short).tails[0]?.result).toBe(3);
  const late = play([[1051, 100, 100, 1]], stable, short);
  expect(late.misses).toHaveLength(1);
  expect(late.events.filter((e) => e.counts).map((e) => e.result)).toEqual([0]);
});

test('stable ScoreV2 caps the single slider grade by the timed head and allows a recovered 50', () => {
  const run = (time: number, replay: Replay) =>
    play(
      [
        [time, 100, 100, 1],
        [1464, 193, 100, 1],
      ],
      replay,
    );
  expect(run(1020, stable).tails[0]?.result).toBe(3);
  expect(run(1020, v2).tails[0]?.result).toBe(2);
  expect(run(1060, v2).tails[0]?.result).toBe(1);
  const partial = run(1100, v2);
  expect(partial.events.filter((e) => e.counts).map((e) => e.result)).toEqual([1]);
  expect(partial.breaks).toHaveLength(1);
  expect(partial.misses).toHaveLength(0);
  expect(play([], v2).tails[0]?.result).toBe(0);
});

test('lazer build metadata selects fractional windows independently of the replay format', () => {
  const circle = { ...slider, kind: 'circle' as const, end: 1000 };
  const atBoundary = (build: string) =>
    play([[1020, 100, 100, 1]], { ...lazer, lazer: { client_version: build } }, circle).heads[0]
      ?.result;
  expect(atBoundary('2024.1208.0-lazer')).toBe(3);
  expect(atBoundary('2025.616.0-tachyon')).toBe(3);
  expect(atBoundary('2025.702.0-tachyon')).toBe(2);
  expect(atBoundary('2025.710.0-lazer')).toBe(2);
  expect(atBoundary('unknown')).toBe(2);
  expect(legacyLazerWindows({ ...lazer, version: 30_000_000 })).toBe(true);
  expect(legacyLazerWindows(stable)).toBe(false);
});

test('stable sliders use the first real update at the legacy tail boundary', () => {
  const tracked = (t: number) =>
    play([
      [1000, 100, 100, 1],
      [t, 193, 100, 1],
      [1479, 196, 100, 0],
    ]).tails[0]?.result;
  expect(tracked(1463)).toBe(3);
  expect(tracked(1462)).toBe(2);
  expect(
    play([
      [1000, 100, 100, 1],
      [1420, 186, 100, 0],
      [1479, 196, 100, 1],
    ]).tails[0]?.result,
  ).toBe(2);
});

test('a fractional estimate changes an older lazer grade without changing the inspected time', () => {
  const circle = { ...slider, kind: 'circle' as const, end: 1000 };
  const run = (us: number) =>
    play([[1020, 100, 100, 1]], { ...lazer, version: 30000000, inputOffsets: [0, us, 0] }, circle)
      .heads[0];
  expect(run(0)?.result).toBe(3);
  expect(run(250)).toMatchObject({ time: 1020, error: 20, result: 2 });
  expect(run(500)?.result).toBe(3);
});

test('a tied release cannot undo a stable tail already judged on the held frame', () => {
  const short = { ...slider, end: 1062.5 };
  const held: Frame = [1031, 150, 100, 1],
    up: Frame = [1031, 150, 100, 0];
  expect(play([[1000, 100, 100, 1], held, up], stable, short).tails[0]?.result).toBe(3);
  expect(play([[1000, 100, 100, 1], up, held], stable, short).tails[0]?.result).toBe(2);
});

test('stable slider bodies wait for the preceding slider, while heads can overlap', () => {
  const overlap = { ...slider, time: 1100 };
  const frames: Frame[] = [
    [0, 0, 0, 0],
    [1000, 100, 100, 1],
    [1100, 100, 100, 3],
    [1464, 193, 100, 3],
    [1600, 193, 100, 0],
  ];
  const r = review({ ...map, objects: [slider, overlap] }, { ...stable, frames });
  expect(r.heads.map((h) => h?.result)).toEqual([3, 3]);
  expect(r.tails.map((t) => t?.result)).toEqual([3, 2]);
  expect(r.events.filter((e) => e.sliderPart === 'tick' && e.bonus)).toHaveLength(1);
  const skipped = review(
    { ...map, objects: [slider, { ...overlap, ticks: [0.5] }] },
    { ...stable, frames },
  );
  expect(skipped.tails[1]?.result).toBe(1);
  expect(skipped.breaks).toEqual([]);
  expect(skipped.events.filter((e) => e.combo === 'add')).toHaveLength(3);
  expect(skipped.events.every((e) => e.combo !== 'break')).toBe(true);
});

test('an unpressed stable head expires after the tail award on the same update', () => {
  const short = { ...slider, end: 1138 };
  const run = (version: number) =>
    play(
      [
        [900, 0, 0, 1],
        [1000, 100, 100, 1],
        [1090, 165, 100, 1],
        [1102, 174, 100, 1],
        [1140, 200, 100, 0],
      ],
      { ...stable, version },
      short,
    );
  expect(run(20240101).events.map((e) => [e.sliderPart, e.time, e.combo])).toEqual([
    ['tick', 1102, 'add'],
    ['head', 1102, 'break'],
    ['end', 1138, 'keep'],
  ]);
  expect(run(20190101).heads[0]?.time).toBe(1101);
});

test('one sparse stable update can settle only one overdue checkpoint before the grade', () => {
  const obj = {
    ...slider,
    ticks: [0.5],
    path: [
      [100, 100],
      [115, 100],
    ] as [number, number][],
  };
  const held = play(
    [
      [1000, 100, 100, 1],
      [1500, 115, 100, 1],
      [1501, 115, 100, 1],
    ],
    stable,
    obj,
  );
  expect(held.tails[0]?.result).toBe(2);
});

test('stable path segments use the cumulative whole millisecond on forward and reverse spans', () => {
  const obj = {
    ...slider,
    end: 1203,
    spans: 2,
    path: [
      [100, 100],
      [150, 100],
      [200, 100],
    ] as [number, number][],
  };
  expect(stablePosition(obj, 1050)).toEqual([150, 100]);
  expect(stablePosition(obj, 1152)).toEqual([150, 100]);
  expect(at(obj, 50 / 101.5)[0]).toBeLessThan(150);
});
