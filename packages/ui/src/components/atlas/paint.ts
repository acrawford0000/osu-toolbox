import { clamp, position, type Scene, type Frame } from './view.ts';
import type { dotLayer } from './gpu.ts';
import { detailLayer } from './detail.ts';

type Ctx = CanvasRenderingContext2D;
type Placement = { group: number | undefined; above: boolean };
type Point = { x: number; y: number };
const tones = 8;

// Anchor neighborhoods in world space so panning doesn't move every label.
// Score landmarks can be sparse. Pick among those when drawing, but among
// all visible points when deciding which titles to request from a catalog.
function visibleLabels(scene: Scene, view: Frame, namedOnly: boolean) {
  const { data, labels, matches, visit } = scene;
  const { w, h, left, top, scale, zoom } = view;
  if ((zoom <= 2.5 && matches.length >= 40) || w < 88 || h < 54) return [];
  const dx = 215 / scale,
    dy = 143 / scale,
    stride = Math.ceil(data.width / dx) + 1;
  const candidates = new Map<number, { i: number; distance: number }>();
  visit(-left / scale, -top / scale, (w - left) / scale, (h - top) / scale, (i) => {
    if (namedOnly && !labels.has(i)) return;
    const x = left + data.x[i]! * scale,
      y = top + data.y[i]! * scale;
    if (x < 44 || x > w - 44 || y < 36 || y > h - 18) return;
    const u = data.x[i]! / dx,
      v = data.y[i]! / dy;
    const a = Math.floor(u),
      b = Math.floor(v),
      key = a + stride * b;
    const distance = (u - a - 0.5) ** 2 + (v - b - 0.5) ** 2;
    if (distance < (candidates.get(key)?.distance ?? Infinity))
      candidates.set(key, { i, distance });
  });
  return Array.from(candidates.values(), ({ i }) => i);
}

export function labelCandidates(scene: Scene, view: Frame): number[] {
  const visible = visibleLabels(scene, view, false);
  const limit = 80;
  if (visible.length <= limit) return visible;
  // On a large display spread the request across the viewport.
  return Array.from(
    { length: limit },
    (_, i) => visible[Math.floor((i * visible.length) / limit)]!,
  );
}

export function painter(scene: Scene, gpu?: ReturnType<typeof dotLayer>) {
  const { data, counts, matches, visit } = scene;
  const coast = data.coast ? new Path2D(data.coast) : undefined;
  const paths = data.districts.map((d) => new Path2D(d.path));
  const regions = data.regions
    .map((r, i) => ({ ...r, index: i, n: counts[i]! }))
    .filter((r) => r.n)
    .sort((a, b) => b.n - a.n);
  const modes = new Map<string, { x: number; y: number; n: number }>();
  for (const region of regions) {
    const entry = modes.get(region.mode) ?? { x: 0, y: 0, n: 0 };
    entry.x += region.x * region.n;
    entry.y += region.y * region.n;
    entry.n += region.n;
    modes.set(region.mode, entry);
  }
  const tokens = getComputedStyle(document.documentElement);
  const token = (name: string) => tokens.getPropertyValue('--' + name).trim();
  const land = Array.from({ length: tones }, (_, i) => token('atlas-land-' + i));
  const dots = Array.from({ length: tones }, (_, i) => token('atlas-dot-' + i));
  const water = token('atlas-water'),
    ink = token('media-ink');
  const font = tokens.fontFamily;
  const density = clamp(
    Math.sqrt((data.width * data.height) / (11 * Math.max(1, matches.length))),
    0.4,
    3.4,
  );

  function layer(ctx: Ctx, view: Frame) {
    const { w, h, scale, left, top } = view;
    ctx.save();
    ctx.translate(left, top);
    ctx.scale(scale, scale);
    ctx.strokeStyle = water;
    if (coast) {
      ctx.globalAlpha = matches.length === data.x.length ? 1 : 0.18;
      ctx.fillStyle = land[0]!;
      ctx.fill(coast);
    }
    ctx.lineWidth = 0.55 / scale;
    data.districts.forEach(({ tone, region }, i) => {
      ctx.fillStyle = land[tone]!;
      ctx.globalAlpha = counts[region] ? 1 : 0.22;
      ctx.fill(paths[i]!);
      ctx.globalAlpha = 0.45;
      ctx.stroke(paths[i]!);
    });
    ctx.restore();
    // Each dot is drawn exactly once. Batch by palette and brightness to
    // avoid per-play style changes and allocation of individual UI nodes.
    const batches = Array.from({ length: tones * 3 }, (): number[] => []);
    let count = 0;
    const radius = clamp((scale <= 2 ? 1.28 : 1) * Math.sqrt(scale) * density, 0.62, 5);
    const edge = radius * 1.16;
    visit(
      (-left - edge) / scale,
      (-top - edge) / scale,
      (w - left + edge) / scale,
      (h - top + edge) / scale,
      (i) => {
        const x = left + data.x[i]! * scale,
          y = top + data.y[i]! * scale;
        if (x < -edge || x > w + edge || y < -edge || y > h + edge) return;
        const tier = (Math.imul(i, 2654435761) >>> 16) % 3;
        batches[data.tone[i]! + tier * tones]!.push(x, y);
        count++;
      },
    );
    const opacity = (j: number) =>
      Math.min(1, 0.4 + Math.floor(j / tones) * 0.24 + (density - 1) * 0.12);
    if (options.willReadFrequently && gpu?.draw(ctx, w, h, radius, count, batches, dots, opacity))
      return;
    batches.forEach((coords, j) => {
      if (!coords.length) return;
      const p = new Path2D();
      const r = radius * (0.76 + Math.floor(j / tones) * 0.2);
      for (let i = 0; i < coords.length; i += 2) {
        const x = coords[i]!,
          y = coords[i + 1]!;
        p.moveTo(x + r, y);
        p.arc(x, y, r, 0, Math.PI * 2);
      }
      ctx.fillStyle = dots[j % tones]!;
      ctx.globalAlpha = opacity(j);
      ctx.fill(p);
    });
    ctx.globalAlpha = 1;
  }

  function annotate(ctx: Ctx, view: Frame, point: Point | undefined, placement?: Placement) {
    const { w, h, left, top, scale, zoom } = view;
    const occupied = [
      [0, 0, 300, 56],
      [w - 250, h - 57, w, h],
    ];
    if (w > 575) occupied.push([0, h - 48, 300, h]);
    if (point)
      occupied.push([
        point.x - 106,
        point.y - (placement?.above ? 54 : 19),
        point.x + 106,
        point.y + (placement?.above ? 19 : 54),
      ]);
    const shown = new Set<string>();
    ctx.lineJoin = 'round';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.strokeStyle = water;
    ctx.fillStyle = ink;
    function draw(text: string, x: number, y: number, size: number, bold: boolean, offsets = [0]) {
      if (x < 10 || y < 4 || x > w - 10 || y > h - 4) return;
      ctx.font = (bold ? '700 ' : '500 ') + size + 'px ' + font;
      const a = ctx.measureText(text).width / 2 + 7,
        b = size / 2 + 5;
      x = clamp(x, a + 2, w - a - 2);
      if (x - a < 0 || x + a > w) return;
      for (const offset of offsets) {
        const cy = y + offset;
        if (
          cy - b < 2 ||
          cy + b > h - 2 ||
          occupied.some(([l, t, r, d]) => x + a > l! && cy + b > t! && x - a < r! && cy - b < d!)
        )
          continue;
        occupied.push([x - a, cy - b, x + a, cy + b]);
        ctx.lineWidth = bold ? 3.6 : 3;
        ctx.strokeText(text, x, cy);
        ctx.fillText(text, x, cy);
        shown.add(text);
        return;
      }
    }
    if (zoom < 3)
      for (const [label, mode] of modes) {
        draw(
          label,
          left + (scale * mode.x) / mode.n,
          top + (scale * mode.y) / mode.n,
          clamp(w / 56, 14, 20),
          true,
          w < 575 ? [0, 16, -16] : [18, -14, 48, -46, 78, -76],
        );
      }
    if (zoom < 5)
      for (const r of regions) {
        const active = placement?.group === r.index;
        if (w < 575 && !active) continue;
        const size = active
          ? clamp(w / 51, 14, 24)
          : clamp(Math.round(10 + Math.sqrt(r.n / matches.length) * 32), 12, 25);
        draw(
          r.label,
          left + scale * r.x,
          top + scale * r.y,
          size,
          size >= 17,
          w < 575 ? [0, -14, 14] : [0, -28, 28, -48, 48, -67],
        );
      }
    if (scene.labels.size) {
      for (const i of visibleLabels(scene, view, true)) {
        const full = scene.labels.get(i)!;
        const label = full.length > 32 ? full.slice(0, 31) + '…' : full;
        if (shown.has(label)) continue;
        const { x, y } = position(data, view, i);
        draw(label, x, y - 14, 13 + (i % 3) * 2, true);
      }
    }
  }
  function highlight(
    ctx: Ctx,
    view: Frame,
    related: Uint32Array | undefined,
    accent: string,
    point?: Point,
  ) {
    if (!related || view.zoom < 3) return;
    ctx.fillStyle = accent;
    ctx.strokeStyle = ink;
    ctx.lineWidth = 1.75;
    ctx.beginPath();
    for (const i of related) {
      if (!scene.present[i]) continue;
      const { x, y } = position(data, view, i);
      if (
        x < 0 ||
        x > view.w ||
        y < 0 ||
        y > view.h ||
        (point && Math.hypot(x - point.x, y - point.y) < 6)
      )
        continue;
      ctx.moveTo(x + 4, y);
      ctx.arc(x, y, 4, 0, Math.PI * 2);
    }
    ctx.fill();
    ctx.stroke();
  }
  // The overview is reused across pan and wheel events. At reading scale
  // the viewport index bounds actual drawing work to nearby points.
  let overview: HTMLCanvasElement | undefined;
  const detail = detailLayer(layer);
  // Dense paths can retain substantial GPU scratch storage in WebView2.
  // Prefer a software backing store for large atlases. Discard the overview
  // when its filter changes instead of relying on a later GC cycle.
  const options: CanvasRenderingContext2DSettings = { willReadFrequently: data.x.length >= 32000 };
  const draw = (
    canvas: HTMLCanvasElement,
    view: Frame,
    point: Point | undefined,
    related?: Uint32Array,
    accent?: string,
    placement?: Placement,
  ) => {
    const { w, h, scale, left, top } = view;
    if (!w || !h) return;
    const ratio = Math.min(window.devicePixelRatio || 1, 2);
    const ctx = canvas.getContext('2d', options);
    if (!ctx) return;
    if (canvas.width !== Math.round(w * ratio)) canvas.width = Math.round(w * ratio);
    if (canvas.height !== Math.round(h * ratio)) canvas.height = Math.round(h * ratio);
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.fillStyle = water;
    ctx.fillRect(0, 0, w, h);
    if (scale <= 2 && data.x.length > 1000) {
      detail.dispose();
      if (!overview) {
        overview = document.createElement('canvas');
        overview.width = 2 * data.width;
        overview.height = 2 * data.height;
        const off = overview.getContext('2d', options)!;
        layer(off, { w: overview.width, h: overview.height, left: 0, top: 0, scale: 2, zoom: 1 });
      }
      ctx.drawImage(overview, left, top, data.width * scale, data.height * scale);
    } else if (matches.length > 1000) detail.draw(ctx, view, ratio);
    else layer(ctx, view);
    annotate(ctx, view, point, placement);
    if (accent) highlight(ctx, view, related, accent, point);
  };
  return Object.assign(draw, {
    dispose() {
      detail.dispose();
      if (overview) overview.width = 0;
      overview = undefined;
    },
  });
}
