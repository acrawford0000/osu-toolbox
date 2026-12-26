export type ReplayMarker = { time: number; kind: 'miss' | 'break'; name: string; color?: string };

// Group close events by type so a miss can't cover a break on short tracks.
export function groupMarkers(markers: ReplayMarker[], duration: number, width: number) {
  const rows: Record<ReplayMarker['kind'], number[][]> = { miss: [], break: [] };
  const spacing = Math.max(22 / Math.max(1, width), 1 / 80) * duration;
  markers.forEach((marker, index) => {
    const row = rows[marker.kind],
      group = row.at(-1);
    if (group && marker.time - markers[group[0]!]!.time < spacing) group.push(index);
    else row.push([index]);
  });
  return [...rows.break, ...rows.miss];
}
