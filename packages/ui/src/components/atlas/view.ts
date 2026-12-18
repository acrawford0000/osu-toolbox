export type AtlasCamera = { x: number; y: number; zoom: number };
export type AtlasData = {
  width: number;
  height: number;
  x: Float32Array;
  y: Float32Array;
  group: Uint16Array;
  tone: Uint8Array;
  regions: readonly {
    mode: string;
    label: string;
    count: number;
    x: number;
    y: number;
    width: number;
    height: number;
  }[];
  coast?: string;
  districts: readonly { path: string; tone: number; region: number }[];
  landmarks: readonly { index: number; label: string }[];
};
export type Frame = {
  w: number;
  h: number;
  scale: number;
  left: number;
  top: number;
  zoom: number;
};
export const maxZoom = 96;
export const clamp = (value: number, min: number, max: number) =>
  Math.max(min, Math.min(max, value));
export const fit = (data: AtlasData) => ({ x: data.width / 2, y: data.height / 2, zoom: 1 });
export function frame(data: AtlasData, cam: AtlasCamera, w: number, h: number): Frame {
  const scale = Math.max(0.001, Math.min((w - 22) / data.width, (h - 16) / data.height)) * cam.zoom;
  return { w, h, scale, left: w / 2 - cam.x * scale, top: h / 2 - cam.y * scale, zoom: cam.zoom };
}
export const position = (data: AtlasData, view: Frame, i: number) => ({
  x: view.left + data.x[i]! * view.scale,
  y: view.top + data.y[i]! * view.scale,
});

const columns = 48,
  rows = 32;
export function scene(data: AtlasData, matches: Uint32Array) {
  const bins = Array.from({ length: columns * rows }, () => [] as number[]);
  const counts = new Uint32Array(data.regions.length);
  const X = (x: number) => clamp(Math.floor((x * columns) / data.width), 0, columns - 1);
  const Y = (y: number) => clamp(Math.floor((y * rows) / data.height), 0, rows - 1);
  const present = new Uint8Array(data.x.length);
  for (const i of matches) {
    present[i] = 1;
    const group = data.group[i]!;
    counts[group] = counts[group]! + 1;
    bins[X(data.x[i]!) + columns * Y(data.y[i]!)]!.push(i);
  }
  const labels = new Map<number, string>();
  for (const { index, label } of data.landmarks) if (present[index]) labels.set(index, label);
  function visit(
    left: number,
    top: number,
    right: number,
    bottom: number,
    fn: (i: number) => void,
  ) {
    const x0 = X(left),
      x1 = X(right),
      y0 = Y(top),
      y1 = Y(bottom);
    for (let y = y0; y <= y1; y++)
      for (let x = x0; x <= x1; x++) {
        for (const i of bins[y * columns + x]!) fn(i);
      }
  }
  function hit(view: Frame, x: number, y: number, radius: number) {
    const px = (x - view.left) / view.scale,
      py = (y - view.top) / view.scale,
      r = radius / view.scale;
    let best = r * r,
      index = -1;
    visit(px - r, py - r, px + r, py + r, (i) => {
      const d = (data.x[i]! - px) ** 2 + (data.y[i]! - py) ** 2;
      if (d < best) {
        best = d;
        index = i;
      }
    });
    return index;
  }
  function neighbor(current: number, dx: number, dy: number) {
    if (!present[current]) return matches[0];
    const x = data.x[current]!,
      y = data.y[current]!;
    let rank = Infinity,
      choice = -1;
    for (const i of matches) {
      const a = data.x[i]! - x,
        b = data.y[i]! - y;
      if (a * dx + b * dy <= 0) continue;
      const distance = a * a + b * b + 3 * (a * dy - b * dx) ** 2;
      if (distance < rank) {
        rank = distance;
        choice = i;
      }
    }
    if (choice !== -1) return choice;
    // Wrap at the edge so keyboard-only users never get stuck on an island.
    const at = matches.indexOf(current);
    return matches[(at + dx + dy + matches.length) % matches.length];
  }
  return { visit, hit, neighbor, matches, counts, labels, present, data };
}
export type Scene = ReturnType<typeof scene>;
