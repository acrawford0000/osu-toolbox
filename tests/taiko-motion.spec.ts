import { test, expect } from '@playwright/test';
import { drumBars, drumFaceFrame } from '../modules/replay-viewer/src/drum';
import { recording } from './replay-recording';
import { chart, playfield } from '../modules/replay-viewer/src/playfield';
import { drumReaction, taikoMotion } from '../modules/replay-viewer/src/tracks';

function fixture() {
  const { beatmap: map, replay } = recording();
  map.mode = replay.mode = 1;
  replay.mods = 0;
  map.sliderMultiplier = 1.4;
  map.timing = [{ time: 0, beatLength: 60000 / 185, velocity: 1.6 }];
  function at(width = 1920, height = 1080, time = 1000) {
    return taikoMotion({
      viewport: { x: 0, y: 0, width, height, unit: height / 768 },
      map,
      replay,
      time,
      field: playfield(map, replay),
      data: chart(map),
    });
  }
  return { at, map, replay };
}

test('taiko geometry scales equally across resolutions and only applies clock rate once', () => {
  const { at, replay } = fixture();
  for (const [width, height] of [
    [1920, 1080],
    [1280, 720],
    [960, 540],
    [1024, 768],
    [1366, 768],
  ] as const) {
    const { distance, target, lane } = at(width, height);
    const scale = Math.max(height / 1080, width / 1920);
    expect(target).toBeCloseTo(360 * scale);
    expect(lane.height).toBeCloseTo(281.25 * scale);
    expect(distance(1081)).toBeCloseTo(176.2236 * scale);
    expect(distance(1000)).toBe(0);
  }
  const normal = at().distance(1081);
  replay.rate = 1.5;
  replay.mods = 64;
  expect(at().distance(1081)).toBe(normal);
  replay.mods = 2;
  expect(at().distance(1081)).toBeCloseTo(normal * 0.8);
  replay.mods = 16;
  replay.version = 30000000;
  expect(at().distance(1081)).toBeCloseTo((normal * 1.4 * 4) / 3);
  replay.mods = 0;
  replay.lazer = { mods: [{ acronym: 'DA', settings: { scroll_speed: 1.2 } }] };
  expect(at().distance(1081)).toBeCloseTo(normal * 1.2);
});

test('taiko objects retain their own velocity on either side of a change, even for overlapping rolls', () => {
  const { map, at, replay } = fixture();
  map.timing = [
    { time: 0, beatLength: 500, velocity: 4 },
    { time: 1800, beatLength: 500, velocity: 0.5 },
  ];
  const frame = at();
  expect(frame.distance(2000)).toBeLessThan(frame.distance(1500));
  expect(frame.visible).not.toContain(0);
  expect(frame.visible).toContain(1);
  expect(frame.distance(2000, 1500)).toBeCloseTo(2 * frame.distance(1500));
  expect(at(1920, 1080, 1800).distance(2000, 1500)).toBeCloseTo(frame.distance(2000, 1500) / 5);
  replay.lazer = { mods: [{ acronym: 'CS' }] };
  expect(at().distance(2000)).toBeCloseTo(2 * at().distance(1500));
});

test('taiko strikes lift above the lane, settle and disappear at the same times after seeking', () => {
  expect(drumReaction(-1, true, 1)).toBeUndefined();
  const hit = drumReaction(0, true, 1);
  expect(hit).toEqual({ lift: 0, scale: 1, opacity: 1 });
  expect(drumReaction(300, true, 1)).toMatchObject({ lift: 1, opacity: 0.625 });
  expect(drumReaction(300, true, 1)?.scale).toBeCloseTo(0.85);
  expect(drumReaction(450, true, 1.5)?.lift).toBe(1);
  expect(drumReaction(610, true, 1)?.lift).toBeLessThan(1);
  expect(drumReaction(799, true, 1)?.opacity).toBeCloseTo(0, 2);
  expect(drumReaction(800, true, 1)).toBeUndefined();
  expect(drumReaction(300, true, 1, false)).toBeUndefined();
  expect(drumReaction(50, false, 1, false)).toEqual(drumReaction(50, false, 1));
  expect(drumReaction(50, false, 1)).toEqual({ lift: 0, scale: 1, opacity: 0.5 });
  expect(drumReaction(100, false, 1)).toBeUndefined();
  expect(drumReaction(0, true, 1)).toEqual(hit);
});

test('Legacy taiko faces sample the head tempo across combo changes, SV and reverse seeks', () => {
  const { map } = fixture();
  map.timing = [
    { time: 0, beatLength: 500, velocity: 1 },
    { time: 1200, tempoStart: 0, beatLength: 500, velocity: 0.5 },
    { time: 1350, beatLength: 200, velocity: 1 },
  ];
  const faces = (time: number, combo: number) =>
    [1300, 1400].map((head) => drumFaceFrame(map, head, time, combo));
  expect(faces(1000, 49)).toEqual([0, 0]);
  expect(faces(1000, 50)).toEqual([1, 0]);
  expect(faces(1250, 149)).toEqual([1, 1]);
  expect(faces(1250, 150)).toEqual([0, 0]);
  expect(faces(1251, 150)).toEqual([0, 1]);
  expect(faces(1251, 0)).toEqual([0, 0]);
  expect(faces(1000, 50)).toEqual([1, 0]);
});

test('barlines cross tempo, meter and inherited sections without stale or duplicate bars', () => {
  const { map } = fixture();
  map.timing = [
    { time: 0, beatLength: 500, velocity: 1 },
    { time: 1350, beatLength: 200, meter: 3, velocity: 1, omitFirstBarLine: true },
    { time: 1950, tempoStart: 1350, beatLength: 200, meter: 3, velocity: 2 },
  ];
  expect([...drumBars(map, 1000)].slice(0, 3)).toEqual([1950, 2550, 3150]);
  expect([...drumBars(map, 1950)][0]).toBe(1950);
  expect([...drumBars(map, 1951)][0]).toBe(2550);
  expect([...drumBars(map, 0)].slice(0, 2)).toEqual([0, 1950]);
});

test('GPU lane motion skips Canvas visibility indexing until the fallback uses it', () => {
  const { map, replay } = fixture();
  let visits = 0;
  const motion = taikoMotion({
    viewport: { x: 0, y: 0, width: 960, height: 540, unit: 540 / 768 },
    map,
    replay,
    time: 1000,
    field: playfield(map, replay),
    data: {
      ...chart(map),
      visible: () => {
        visits++;
        return [1];
      },
    },
  });
  expect(motion.distance(1100)).toBeGreaterThan(0);
  expect(visits).toBe(0);
  expect(motion.visible).toEqual([1]);
  expect(visits).toBe(1);
});

test('a dense stream of inherited changes never hides the next bar', () => {
  const { map } = fixture();
  map.timing = Array.from({ length: 151 }, (_, n) => ({
    time: n * 10,
    tempoStart: 0,
    beatLength: 500,
    velocity: 3,
  }));
  expect([...drumBars(map, 100)][0]).toBe(2000);
  expect([...drumBars(map, 100)]).toHaveLength(32);
});

test('fractional BPM uses the exact handover for both faces and barlines', () => {
  const { map } = fixture();
  map.timing = [{ time: 0, beatLength: 60000 / 105, velocity: 1 }];
  const face = (time: number) => drumFaceFrame(map, 5000, time, 50);
  expect([face(3999.999), face(4000), face(4000.001)]).toEqual([1, 0, 0]);
  map.timing = [{ time: 0, beatLength: 60000 / 175, velocity: 1 }];
  expect([...drumBars(map, 9599.999)][0]).toBeCloseTo(9600, 8);
  expect([...drumBars(map, 9600)][0]).toBeCloseTo(9600, 8);
  expect([...drumBars(map, 9600.001)][0]).toBeGreaterThan(10000);
});
