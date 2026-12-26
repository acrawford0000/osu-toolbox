import { arc, comboColor, fill, legacySprite, stroke, type Context, type Scene } from './brush.ts';
import type { HitObject, Skin } from './model.ts';
import { animated } from './skin.ts';
import { drawingSurface, gpuTrack, LayerCache, type PreparedLayer } from './gpu.ts';

export function isArgon(skin: Skin) {
  return skin.lazer?.base === 'argon' || skin.lazer?.base === 'argon-pro';
}

// Imported textures use the skin's per-file density. Animate from the replay
// clock so scrubbing never changes frame selection.
const dimensions = new WeakMap<Skin, WeakMap<HTMLImageElement, number>>();
function density(skin: Skin, image: HTMLImageElement) {
  let densities = dimensions.get(skin);
  if (!densities) {
    densities = new WeakMap();
    for (const [key, sprite] of Object.entries(skin.images))
      densities.set(sprite, skin.density?.[key] ?? 1);
    dimensions.set(skin, densities);
  }
  return densities.get(image) ?? 1;
}

export function importedSprite(
  s: Scene,
  key: string,
  x: number,
  y: number,
  scale: number,
  maxSize: number,
  options: {
    tint?: string;
    elapsed?: number;
    maxHeight?: number;
    image?: HTMLImageElement;
    centred?: boolean;
  } = {},
) {
  const image =
    options.image ??
    (options.elapsed === undefined ? s.skin.images[key] : animated(s.skin, key, options.elapsed));
  return image
    ? legacySprite(
        s.ctx,
        image,
        density(s.skin, image),
        x,
        y,
        scale,
        maxSize,
        options.maxHeight ?? maxSize,
        options.tint,
        options.centred,
      )
    : false;
}

function channel(color: string, transform: (v: number) => number) {
  const value = Number.parseInt(color.slice(1, 7), 16);
  return (
    '#' +
    [value >>> 16, (value >>> 8) & 255, value & 255]
      .map((v) =>
        Math.min(255, Math.max(0, Math.round(transform(v))))
          .toString(16)
          .padStart(2, '0'),
      )
      .join('')
  );
}

function darken(color: string, amount: number) {
  return channel(color, (v) => v / (1 + amount));
}

function gradient(ctx: Context, color: string, y: number, r: number, start: number, end: number) {
  const g = ctx.createLinearGradient(0, y - r, 0, y + r);
  g.addColorStop(0, darken(color, start));
  g.addColorStop(1, darken(color, end));
  return g;
}

// Pro uses the same procedural circle as Argon. Their track fill opacity
// differs. Dimensions are ratios of the 128-unit native circle.
const border = 2 / 58;
const gradientBand = border * 2.5;
const outerSize = 1 - border * 4;
const innerSize = outerSize - gradientBand * 2;
const fillSize = innerSize - gradientBand * 2;

export function argonCircle(
  ctx: Context,
  x: number,
  y: number,
  r: number,
  color: string,
  slider: boolean,
) {
  const dark = darken(color, 4);
  if (!slider) {
    arc(ctx, x, y, r * (127 / 128));
    fill(ctx, dark);
  }
  const rings = [
    { size: outerSize, fill: gradient(ctx, color, y, r * outerSize, 0, 0.1) },
    { size: innerSize, fill: gradient(ctx, color, y, r * innerSize, 0.5, 0.6) },
    { size: fillSize, fill: dark },
  ];
  for (const ring of rings) {
    arc(ctx, x, y, r * ring.size);
    fill(ctx, ring.fill);
  }
  arc(ctx, x, y, r * (1 - border));
  stroke(ctx, '#ffffff', r * border * 2);
}

export function argonBall(
  ctx: Context,
  x: number,
  y: number,
  r: number,
  color: string,
  angle: number,
) {
  const radius = r * outerSize;
  arc(ctx, x, y, radius);
  fill(ctx, gradient(ctx, color, y, radius, 0, 0.5));
  arc(ctx, x, y, radius - r * gradientBand);
  stroke(ctx, '#ffffff', r * gradientBand * 2);
  ctx.save();
  ctx.translate(x, y);
  ctx.rotate(angle);
  ctx.beginPath();
  ctx.moveTo(-r * 0.14, -r * 0.27);
  ctx.lineTo(r * 0.12, 0);
  ctx.lineTo(-r * 0.14, r * 0.27);
  stroke(ctx, '#ffffff', r * 0.09);
  ctx.restore();
}

type Track = {
  x: number;
  y: number;
  width: number;
  height: number;
  layer: PreparedLayer;
};
// Separate render workers own separate caches. Limit each to at most
// 12 million retained pixels (about 46 MiB RGBA), even on pathological maps.
const tracks = new LayerCache<Track>(64, 8_000_000, { entries: 96, pixels: 12_000_000 });
let prepared = false;
let lastBatch: object | undefined;
export function beginTrackFrame(batch?: object) {
  if (batch && lastBatch === batch) return;
  lastBatch = batch;
  tracks.beginFrame();
  prepared = false;
}

// Speculate only on a warm frame. Look at the next few starts, without
// extending the visible-object query or keeping jobs alive across seeks.
export function preloadTrack(s: Scene) {
  if (prepared || !(s.skin.images.hitcircle || isArgon(s.skin))) return;
  const objects = s.map.objects;
  const horizon = s.time + s.field.preempt;
  let lo = 0,
    hi = objects.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (objects[mid]!.time < horizon) lo = mid + 1;
    else hi = mid;
  }
  for (let i = lo; i < Math.min(lo + 8, objects.length) && !prepared; i++) {
    const o = objects[i]!;
    if (o.time > horizon + 300) break;
    if (o.kind === 'slider') importedTrack(s, o, i, s.patternColor ?? comboColor(s, i), true);
  }
}

// Grid messages clone map objects. Key short paths by exact coordinates so
// identical copies share a layer without merging their alpha or draw order.
// Keep large paths identity-keyed to bound retained key strings.
const shapes = new WeakMap<HitObject, string>();
function shape(o: HitObject) {
  if (o.path.length > 128) return;
  let value = shapes.get(o);
  if (!value) {
    value = JSON.stringify([o.x, o.y, o.path]);
    shapes.set(o, value);
  }
  return value;
}

// Precompose the shadow, border and translucent track. Compositing each band
// over the live playfield would leak opaque border colour through the fill.
export function importedTrack(s: Scene, o: HitObject, i: number, accent: string, preload = false) {
  const r = s.field.radius;
  const body = s.skin.legacy?.sliderTrack ?? accent;
  const edge = s.skin.legacy?.sliderBorder ?? '#ffffff';
  const base = s.skin.lazer?.base;
  const argon = isArgon(s.skin);
  const x = s.field.x(o.x, i);
  const y = s.field.y(o.y, i);
  const border = argon ? accent : edge;
  const path = shape(o);
  const key = tracks.key(
    path ? tracks : o,
    [r, x, y, +s.field.flipX, +s.field.flipY, border, body, base, path].join('/'),
  );
  let cached = tracks.get(key);
  let retained = true;
  if (!cached) {
    prepared = true;
    const points = o.path.map(([a, b]) => [s.field.x(a, i), s.field.y(b, i)] as const);
    let left = x,
      right = x,
      top = y,
      bottom = y;
    for (const [a, b] of points) {
      left = Math.min(left, a);
      right = Math.max(right, a);
      top = Math.min(top, b);
      bottom = Math.max(bottom, b);
    }
    const pad = Math.ceil(r) + 2;
    const width = Math.ceil(right - left) + 2 * pad;
    const height = Math.ceil(bottom - top) + 2 * pad;
    const resolution = Math.min(
      2,
      1536 / Math.max(width, height),
      Math.sqrt(768_000 / (width * height)),
    );
    if (resolution < 0.25) return false;
    const pixelWidth = Math.ceil(width * resolution);
    const pixelHeight = Math.ceil(height * resolution);
    if (preload && !tracks.reserve(pixelWidth * pixelHeight)) return false;
    const startX = left - pad,
      startY = top - pad;
    const opacity = argon ? (base === 'argon-pro' ? 0.92 : 0.98) : 0;
    const bands = argon
      ? [darken(body, 4)]
      : Array.from({ length: 13 }, (_, level) => {
          const t = (level / 12) ** 1.5;
          return channel(body, (v) => (v / 1.1) * (1 - t) + (v * 1.125 + 63.75) * t);
        });
    let layer: PreparedLayer | undefined = gpuTrack({
      points,
      x,
      y,
      left: startX,
      top: startY,
      width,
      height,
      pixelWidth,
      pixelHeight,
      radius: r,
      border,
      bands,
      argonOpacity: opacity,
    });
    if (!layer) {
      const canvas = drawingSurface(pixelWidth, pixelHeight);
      const ctx = canvas.getContext('2d');
      if (!ctx) return false;
      ctx.scale(canvas.width / width, canvas.height / height);
      ctx.translate(-startX, -startY);
      ctx.lineJoin = ctx.lineCap = 'round';
      ctx.beginPath();
      ctx.moveTo(x, y);
      if (!points.length) ctx.lineTo(x + 0.01, y);
      for (const [a, b] of points) ctx.lineTo(a, b);
      if (argon) {
        stroke(ctx, accent, 2 * r * outerSize);
        ctx.globalCompositeOperation = 'destination-out';
        stroke(ctx, '#ffffff', 2 * r * innerSize);
        ctx.globalCompositeOperation = 'source-over';
        ctx.globalAlpha = opacity;
        stroke(ctx, bands[0]!, 2 * r * innerSize);
      } else {
        for (let level = 0; level < 5; level++)
          stroke(ctx, '#00000010', 2 * r * (1 - level * (5 / 64 / 5)));
        stroke(ctx, edge, 2 * r * (59 / 64));
        ctx.globalCompositeOperation = 'destination-out';
        stroke(ctx, '#ffffff', 2 * r * (1 - 0.1875));
        ctx.globalCompositeOperation = 'source-over';
        // Draw opaque overlapping colour bands, then apply one .7 opacity
        // mask across the interior so the underlying beatmap remains visible.
        for (const [level, color] of bands.entries())
          stroke(ctx, color, 2 * r * (1 - 0.1875) * (1 - level / 13));
        ctx.globalCompositeOperation = 'destination-out';
        ctx.globalAlpha = 0.3;
        stroke(ctx, '#ffffff', 2 * r * (1 - 0.1875));
      }
      layer = canvas;
    }
    cached = { x: startX, y: startY, width, height, layer };
    retained = tracks.set(key, cached);
  }
  // Above the hard limit draw the uncached overflow once. A transient
  // bitmap must stay valid until drawImage has consumed it.
  if (!preload) s.ctx.drawImage(cached.layer, cached.x, cached.y, cached.width, cached.height);
  if (!retained && 'close' in cached.layer) cached.layer.close();
  return true;
}
