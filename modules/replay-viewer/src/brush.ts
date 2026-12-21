import type { Frame, PaintView, HitObject } from './model.ts';
import type { Playfield, chart } from './playfield.ts';
import { clamp } from './playfield.ts';
import { gpuSprite, LayerCache, spriteLimit, type PreparedLayer } from './gpu.ts';

export type Context = CanvasRenderingContext2D;
export type Scene = PaintView & {
  ctx: Context;
  field: Playfield;
  data: ReturnType<typeof chart>;
  hidden: boolean;
  frames: [Frame | null, Frame | null];
  viewport: import('./skin-hud.ts').SkinArea;
};

// Original playfield skin. Colors for hit objects and players are supplied by
// the selected skin and the two independent player controls, respectively.
export const ink = '#0c162a',
  light = '#f2f8ff';

export function comboColor(s: Scene, i: number) {
  return s.skin.colors[s.data.combo[i]! % s.skin.colors.length] ?? '#71d8ec';
}

export function arc(ctx: Context, x: number, y: number, r: number) {
  ctx.beginPath();
  ctx.arc(x, y, r, 0, 2 * Math.PI);
}

export function fill(ctx: Context, color: string | CanvasGradient) {
  ctx.fillStyle = color;
  ctx.fill();
}

export function stroke(ctx: Context, color: string | CanvasGradient, width: number) {
  ctx.strokeStyle = color;
  ctx.lineWidth = width;
  ctx.stroke();
}

export function rect(
  ctx: Context,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
  color: string | CanvasGradient,
) {
  ctx.beginPath();
  ctx.roundRect(x, y, w, h, r);
  fill(ctx, color);
}

export function text(
  ctx: Context,
  label: string,
  x: number,
  y: number,
  size: number,
  color = light,
) {
  ctx.font = '750 ' + size + 'px "Inter Variable", sans-serif';
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillStyle = color;
  ctx.fillText(label, x, y);
}

// Legacy base sprites are multiplied by a combo/drum colour before their
// uncoloured overlays. Mania lights instead remove black for additive blending.
const variants = new LayerCache<{ layer: PreparedLayer }>(256, 4_000_000);
export function skinTexture(img: HTMLImageElement, color: string | null) {
  const key = variants.key(img, color ?? 'light');
  const ready = variants.get(key);
  if (ready) return ready.layer;
  if (color !== null && !/^#[\da-f]{6}$/i.test(color)) return img;
  const value = color === null ? null : Number.parseInt(color.slice(1), 16);
  const scale = Math.min(1, spriteLimit / Math.max(img.naturalWidth, img.naturalHeight));
  const w = Math.max(1, Math.round(img.naturalWidth * scale));
  const h = Math.max(1, Math.round(img.naturalHeight * scale));
  const layer = gpuSprite(img, w, h, value) ?? canvasSprite(img, w, h, value);
  if (!layer) return img;
  variants.set(key, { layer });
  return layer;
}

function canvasSprite(img: HTMLImageElement, w: number, h: number, value: number | null) {
  const canvas = document.createElement('canvas');
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  ctx.drawImage(img, 0, 0, w, h);
  const pixels = ctx.getImageData(0, 0, w, h);
  const data = pixels.data;
  if (value === null) {
    for (let i = 0; i < data.length; i += 4) {
      const peak = Math.max(data[i]!, data[i + 1]!, data[i + 2]!);
      data[i + 3] = (data[i + 3]! * peak) / 255;
      if (!peak) continue;
      for (let c = i; c < i + 3; c++) data[c] = (data[c]! * 255) / peak;
    }
  } else {
    const red = (value >>> 16) / 255;
    const green = ((value >>> 8) & 255) / 255;
    const blue = (value & 255) / 255;
    for (let i = 0; i < data.length; i += 4) {
      data[i] = data[i]! * red;
      data[i + 1] = data[i + 1]! * green;
      data[i + 2] = data[i + 2]! * blue;
    }
  }
  ctx.putImageData(pixels, 0, 0);
  return canvas;
}

export function sprite(
  ctx: Context,
  img: HTMLImageElement | undefined,
  x: number,
  y: number,
  w: number,
  h = w,
  tint?: string,
) {
  if (!img || !img.naturalWidth) return false;
  ctx.drawImage(tint ? skinTexture(img, tint) : img, x - w / 2, y - h / 2, w, h);
  return true;
}

// Lazer draws legacy textures at logical PNG size and centre-crops oversized
// textures. Preserve transparent padding and the aspect ratio of narrow art.
export function legacySprite(
  ctx: Context,
  image: HTMLImageElement | undefined,
  density: number,
  x: number,
  y: number,
  scale: number,
  maxWidth = Infinity,
  maxHeight = maxWidth,
  tint?: string,
  centred = true,
) {
  if (!image?.naturalWidth || !image.naturalHeight) return false;
  const art = tint ? skinTexture(image, tint) : image;
  const logicalW = image.naturalWidth / density;
  const logicalH = image.naturalHeight / density;
  const width = Math.min(logicalW, maxWidth);
  const height = Math.min(logicalH, maxHeight);
  const sourceW = (width / logicalW) * art.width;
  const sourceH = (height / logicalH) * art.height;
  ctx.drawImage(
    art,
    (art.width - sourceW) / 2,
    (art.height - sourceH) / 2,
    sourceW,
    sourceH,
    x - (centred ? width * scale * 0.5 : 0),
    y - (centred ? height * scale * 0.5 : 0),
    width * scale,
    height * scale,
  );
  return true;
}

export function orb(s: Scene, x: number, y: number, r: number, color: string) {
  const { ctx } = s;
  arc(ctx, x, y, r);
  fill(ctx, color);
  if (!s.skin.flat) {
    const gloss = ctx.createRadialGradient(
      x - r * 0.3,
      y - r * 0.48,
      0,
      x - r * 0.3,
      y - r * 0.48,
      r * 1.55,
    );
    gloss.addColorStop(0, '#ffffff44');
    gloss.addColorStop(0.3, '#143a5b13');
    gloss.addColorStop(1, '#09234f95');
    fill(ctx, gloss);
    arc(ctx, x, y, r * 0.89);
    stroke(ctx, '#ffffff55', r * 0.032);
  }
  arc(ctx, x, y, r * 0.95);
  stroke(ctx, light, r * 0.1);
}

// The decoded path retains turning points. Equal time intervals travel equal
// distances along the polyline, including across short, tightly curved sections.
const lengths = new WeakMap<HitObject, Float64Array>();
function pathDistances(o: HitObject) {
  let distance = lengths.get(o);
  if (!distance) {
    distance = new Float64Array(o.path.length);
    for (let i = 1; i < o.path.length; i++) {
      const [x, y] = o.path[i]!,
        [a, b] = o.path[i - 1]!;
      distance[i] = distance[i - 1]! + Math.hypot(x - a, y - b);
    }
    lengths.set(o, distance);
  }
  return distance;
}

export function pathLength(o: HitObject) {
  return pathDistances(o).at(-1) ?? 0;
}

export function at(o: HitObject, progress: number): [number, number] {
  if (o.path.length < 2) return [o.x, o.y];
  const distance = pathDistances(o);
  let low = 0,
    high = o.path.length - 1;
  const target = clamp(progress) * distance[high]!;
  while (high > low + 1) {
    const mid = (low + high) >>> 1;
    if (distance[mid]! <= target) low = mid;
    else high = mid;
  }
  const t = (target - distance[low]!) / (distance[high]! - distance[low]! || 1);
  const [x, y] = o.path[low]!,
    [x2, y2] = o.path[high]!;
  return [x + (x2 - x) * t, y + (y2 - y) * t];
}
