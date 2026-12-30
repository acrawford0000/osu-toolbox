import { labels, keys, segments } from './review.ts';
import { sample, type Replay, type Beatmap, type Skin } from './model.ts';
import { maniaLaneColor } from './mania-layout.ts';

export type InputOptions = { order: string; layout: string; taiko: boolean; mania: boolean };
export function inputOrder(mode: number, count: number, order: string) {
  if (mode === 1) {
    if (order === 'ddkk') return [0, 2, 1, 3];
    if (order === 'kddk') return [1, 0, 2, 3];
    if (order === 'drums') return [1, 3, 0, 2];
  }
  return Array.from({ length: count }, (_, i) => i);
}
function taikoColor(index: number) {
  return index % 2 ? '#55bafa' : '#ff8945';
}
export function lights(r: Replay, m: Beatmap, time: number, skin: Skin, opts: InputOptions) {
  const names = labels(r, m),
    mask = keys(sample(r, time), r);
  return inputOrder(r.mode, names.length, opts.layout === 'line' ? opts.order : opts.layout).map(
    (i) => ({
      label: names[i]!,
      active: !!(mask & (1 << i)),
      color:
        r.mode === 1 && opts.taiko
          ? taikoColor(i)
          : r.mode === 3 && opts.mania
            ? maniaLaneColor(skin, names.length, i)
            : undefined,
    }),
  );
}
export function lanes(
  r: Replay,
  map: Beatmap,
  time: number,
  order: string,
  slot: string,
  color: string,
  separate: boolean,
  taiko = false,
) {
  const names = labels(r, map),
    rows = segments(r, time, names.length);
  return inputOrder(r.mode, names.length, order).flatMap((j, i) =>
    j >= 2 && !rows[j]!.length && r.mode === 0
      ? []
      : [
          {
            channel: i + (separate && slot !== 'A' ? 100 : 0),
            label: (separate ? slot + ' · ' : '') + names[j]!,
            slot,
            slotColor: color,
            color: r.mode === 1 && taiko ? taikoColor(j) : color,
            segments: rows[j]!,
          },
        ],
  );
}
