import { expect, test } from '@playwright/test';
import { estimateOffset, alignment } from '../modules/replay-viewer/src/alignment';
import { keys } from '../modules/replay-viewer/src/review';
import { inputOrder } from '../modules/replay-viewer/src/input-display';
import { recording } from './replay-recording';
import type { Viewer } from '../modules/replay-viewer/src/model';

test('waveforms estimate the B clock in both directions, rejecting ambiguity', () => {
  let seed = 19;
  const a = Array.from({ length: 6000 }, () => (seed = (seed * 16807) % 2147483647) / 2147483647);
  for (const lag of [-32, 0, 29]) {
    const b = a.map((_, i) => (a[i - lag] ?? 0) * 0.7);
    expect(estimateOffset(a, b, 60000)).toBe(lag * 10);
  }
  const pulse = a.map((_, i) => (i % 20 === 0 ? 1 : 0));
  expect(estimateOffset(pulse, pulse, 60000)).toBeNull();
  expect(
    estimateOffset(
      a,
      a.map(() => 0),
      60000,
    ),
  ).toBeNull();
});
test('chart timing includes the longest hold and preserves offsets when waveforms are unavailable', async () => {
  const { beatmap } = recording();
  const x = {
    ...beatmap,
    objects: [{ ...beatmap.objects[0]!, end: 91000 }, beatmap.objects[1]!],
    offset: 250,
  };
  const y = { ...x, offset: 150 };
  const read = async () => [0, 0.4, 0.6];
  const result = await alignment(
    { waveform: read } as unknown as Viewer,
    ['a', 'b'],
    [x, y],
    true,
    () => true,
  );
  expect(result).toMatchObject({ duration: 94000, confidence: 'same audio', suggestion: 100 });
  expect(
    await alignment(
      {
        waveform: async () => {
          throw Error();
        },
      } as unknown as Viewer,
      ['a', 'b'],
      [x, y],
      false,
      () => true,
    ),
  ).toMatchObject({ confidence: 'unavailable', suggestion: 100 });
});
test('taiko rows change order without remapping other modes or losing catch motion', () => {
  expect(inputOrder(1, 4, 'ddkk')).toEqual([0, 2, 1, 3]);
  expect(inputOrder(1, 4, 'kddk')).toEqual([1, 0, 2, 3]);
  expect(inputOrder(1, 4, 'drums')).toEqual([1, 3, 0, 2]);
  expect(inputOrder(0, 4, 'kddk')).toEqual([0, 1, 2, 3]);
  const { replay } = recording();
  replay.mode = 2;
  replay.frames = [
    [0, 110, 0, 1],
    [20, 100, 0, 0],
    [30, 200, 0, 1],
    [50, 200, 0, 0],
  ];
  expect(replay.frames.map((f, i) => keys(f, replay, i))).toEqual([3, 4, 1, 0]);
});
