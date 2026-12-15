export type HistoryPoint = { timestamp: number; value: number | string };
export type HistoryLine = {
  key: number;
  label: string;
  detail: string;
  points: readonly HistoryPoint[];
  visible: boolean;
};
export type TimeRange = [number, number];

export function preparePoints(points: readonly HistoryPoint[]) {
  return points
    .filter(
      ({ timestamp, value }) =>
        Number.isFinite(timestamp) &&
        Math.abs(timestamp) <= 8.64e15 &&
        (typeof value === 'number' || (typeof value === 'string' && /^\d+(\.\d+)?$/.test(value))) &&
        Number.isFinite(Number(value)),
    )
    .sort((a, b) => a.timestamp - b.timestamp);
}

function lowerBound(points: readonly HistoryPoint[], timestamp: number) {
  let low = 0;
  let high = points.length;
  while (low < high) {
    const mid = (low + high) >>> 1;
    if (points[mid]!.timestamp < timestamp) low = mid + 1;
    else high = mid;
  }
  return low;
}

// Search the full history of this line, including observations outside the viewport.
export function nearestPoint(points: readonly HistoryPoint[], timestamp: number) {
  if (!Number.isFinite(timestamp)) return;
  const index = lowerBound(points, timestamp);
  const before = points[index - 1];
  const after = points[index];
  if (!after || (before && timestamp - before.timestamp <= after.timestamp - timestamp))
    return before;
  return after;
}

export function nextTime(
  lines: readonly HistoryLine[],
  time: number,
  forward: boolean,
  [start, end]: TimeRange,
) {
  let target = forward ? end : start;
  for (const { points } of lines) {
    // Timestamps are integer milliseconds. Skip duplicate observations on a step.
    const index = forward ? lowerBound(points, time + 1) : lowerBound(points, time) - 1;
    const point = points[index];
    if (point)
      target = forward ? Math.min(target, point.timestamp) : Math.max(target, point.timestamp);
  }
  return target;
}

export function extent(lines: readonly HistoryLine[]): TimeRange {
  let start = Infinity;
  let end = -Infinity;
  for (const { points } of lines) {
    if (!points.length) continue;
    start = Math.min(start, points[0]!.timestamp);
    end = Math.max(end, points.at(-1)!.timestamp);
  }
  if (start === Infinity) return [0, 1];
  // Centre a single snapshot on a one-day timeline.
  return start === end ? [start - 43_200_000, end + 43_200_000] : [start, end];
}

export function clampRange([min, max]: TimeRange, [from, to]: TimeRange): TimeRange {
  const duration = Math.min(max - min, Math.max(1, Math.round(to - from)));
  const start = Math.max(min, Math.min(max - duration, Math.round(from)));
  return [start, start + duration];
}

// Keep each pixel column's extrema in time order so a narrow spike survives zooming.
// Adjacent observations just outside the viewport let the SVG clip crossing segments.
export function samplePoints(
  points: readonly HistoryPoint[],
  [start, end]: TimeRange,
  width: number,
) {
  if (!points.length || points[0]!.timestamp > end || points.at(-1)!.timestamp < start) return [];
  const first = Math.max(0, lowerBound(points, start) - 1);
  const after = Math.min(points.length, lowerBound(points, end + 1) + 1);
  if (after - first <= width * 2) return points.slice(first, after);
  const result = [points[first]!];
  let i = first + 1;
  const column = (index: number) =>
    Math.floor(((points[index]!.timestamp - start) * width) / (end - start));
  while (i < after - 1) {
    const x = column(i);
    let low = i;
    let high = i;
    do {
      const y = Number(points[i]!.value);
      if (y < Number(points[low]!.value)) low = i;
      if (y > Number(points[high]!.value)) high = i;
      i++;
    } while (i < after - 1 && column(i) === x);
    result.push(points[Math.min(low, high)]!);
    if (high !== low) result.push(points[Math.max(low, high)]!);
  }
  result.push(points[after - 1]!);
  return result;
}

export function formatValue(value: HistoryPoint['value'], format: Intl.NumberFormat) {
  // Score totals can exceed Number.MAX_SAFE_INTEGER. Only round the drawing coordinates.
  return format.format(
    typeof value === 'string' && /^\d+$/.test(value) ? BigInt(value) : Number(value),
  );
}

export function valueScale(lines: readonly HistoryLine[], decimals: number, divisions: number) {
  let min = Infinity;
  let max = -Infinity;
  for (const { points } of lines) {
    for (const { value } of points) {
      const y = Number(value);
      min = Math.min(min, y);
      max = Math.max(max, y);
    }
  }
  if (min === Infinity) return { min: 0, max: 1, ticks: [] };
  const unit = 10 ** -decimals;
  const ideal = Math.max(unit, (max - min) / divisions, Math.abs(max) * Number.EPSILON * 2);
  const power = 10 ** Math.floor(Math.log10(ideal));
  const step = [1, 2, 5, 10].find((n) => n * power >= ideal)! * power;
  const start = Math.floor(min / step) * step;
  const count = Math.max(1, Math.ceil((max - start) / step));
  const ticks = Array.from({ length: count + 1 }, (_, i) => start + step * i);
  return { min: start, max: ticks.at(-1)!, ticks };
}

const date = new Intl.DateTimeFormat('en-US', {
  timeZone: 'UTC',
  month: 'short',
  day: 'numeric',
  year: 'numeric',
});
export function timestampLabel(time: number, precise = true) {
  const until = !precise || time % 60_000 === 0 ? 16 : time % 1000 === 0 ? 19 : 23;
  return date.format(time) + ' · ' + new Date(time).toISOString().slice(11, until) + ' UTC';
}

export function timeScale([start, end]: TimeRange, width: number) {
  const span = end - start;
  const day = 86_400_000;
  const count = Math.min(span, Math.max(1, Math.floor(width / 125)));
  const format = new Intl.DateTimeFormat('en-US', {
    timeZone: 'UTC',
    month: 'short',
    ...(span / count >= day * 30 ? { year: 'numeric' } : { day: 'numeric' }),
  });
  const label = (time: number) => {
    if (span / count >= day) return format.format(time);
    return new Date(time)
      .toISOString()
      .slice(11, span / count >= 60_000 ? 16 : span / count >= 1000 ? 19 : 23);
  };
  const ticks = Array.from({ length: count + 1 }, (_, i) => Math.round(start + (i * span) / count));
  const full = span < day ? (time: number) => timestampLabel(time) : date.format;
  return { label, ticks, rangeText: full(start) + ' – ' + full(end) };
}
