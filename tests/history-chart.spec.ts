import { test, expect } from '@playwright/test';
import {
  clampRange,
  extent,
  formatValue,
  nearestPoint,
  nextTime,
  preparePoints,
  samplePoints,
  timestampLabel,
  type HistoryLine,
} from '../packages/ui/src/components/historyChart';

test('each line uses its own nearest snapshot and preserves both endpoints', () => {
  const target = Date.parse('2024-11-25T12:00Z');
  const snapshot = (time: string, value: number) => ({ timestamp: Date.parse(time), value });
  const a = snapshot('2024-11-25T10:31Z', 94);
  const b = snapshot('2024-11-23T12:00Z', 72);
  const c = snapshot('2024-11-27T12:00Z', 73);
  const d = snapshot('2024-11-26T09:15Z', 47);
  const lines: HistoryLine[] = [[a], [b, c], [d]].map((points, key) => ({
    key,
    label: String(key),
    detail: '',
    visible: true,
    points,
  }));
  expect(lines.map((line) => nearestPoint(line.points, target))).toEqual([a, b, d]);
  expect(timestampLabel(a.timestamp)).toBe('Nov 25, 2024 · 10:31 UTC');
  expect(nearestPoint([b, c], target + 1)).toBe(c);
  expect(nearestPoint([b, c], a.timestamp - 1e9)).toBe(b);
  expect(nearestPoint([b, c], a.timestamp + 1e9)).toBe(c);
  expect(nearestPoint([], target)).toBeUndefined();
  expect(nextTime(lines, target, true, extent(lines))).toBe(d.timestamp);
  expect(nextTime(lines, target, false, extent(lines))).toBe(a.timestamp);
  expect(clampRange([1, 20], [-3, 2])).toEqual([1, 6]);
  expect(clampRange([1, 20], [17, 22])).toEqual([15, 20]);
});

test('invalid samples are skipped while zero, duplicate times and exact scores survive', () => {
  const points = [
    { timestamp: 7, value: '18446744073709551615' },
    { timestamp: 1, value: 0 },
    { timestamp: 2, value: '' },
    { timestamp: 3, value: Infinity },
    { timestamp: NaN, value: 0 },
    { timestamp: 1, value: '2' },
  ];
  const sorted = preparePoints(points);
  expect(sorted).toEqual([points[1], points[5], points[0]]);
  expect(nearestPoint(sorted, 1)?.value).toBe(0);
  expect(nearestPoint(sorted, 4)?.value).toBe('2');
  expect(formatValue(sorted.at(-1)!.value, new Intl.NumberFormat('en-US'))).toBe(
    '18,446,744,073,709,551,615',
  );
});

test('dense drawings retain extrema without changing full-resolution readings', () => {
  const points = Array.from({ length: 100_000 }, (_, i) => ({
    timestamp: i * 1000,
    value: i === 45677 ? 123_456 : i,
  }));
  const drawing = samplePoints(points, [0, 99_999_000], 400);
  expect(drawing.length).toBeLessThanOrEqual(802);
  expect(drawing).toContain(points[45677]);
  expect(drawing).not.toContain(points[45678]);
  expect(nearestPoint(points, 45_678_123)).toBe(points[45678]);
  expect(samplePoints(points, [1500, 2500], 400)).toEqual(points.slice(1, 4));
});
