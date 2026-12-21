import type { Files } from './desktop';
import { patchIni, readText, setText } from './draft';
import {
  artworkSize,
  checkFiles,
  decodeArtwork,
  drawing,
  encodePNG,
  resizePNG,
  type Size,
} from './artwork-pixels';
import { artworkExtension, pngName, findPath, updateArtworkReferences } from './artwork-references';

export { artworkSize } from './artwork-pixels';

function editPath(files: Files, requested: string) {
  const name = findPath(files, requested);
  if (!name || !artworkExtension.test(name)) throw Error('Choose an image in this draft.');
  const png = pngName(name);
  const existing = findPath(files, png);
  if (existing && existing !== name) throw Error('A PNG with this filename already exists.');
  return { name, png };
}

function installPNG(files: Files, name: string, png: string, encoded: string) {
  const next = { ...files };
  delete next[name];
  next[png] = encoded;
  const result = updateArtworkReferences(next, [[name, png]]);
  checkFiles(result);
  return result;
}

export async function resizeArtwork(files: Files, asset: string, size: Size) {
  const { name, png } = editPath(files, asset);
  const encoded = await resizePNG(name, files[name]!, size);
  return installPNG(files, name, png, encoded);
}

function rgb(color: string): [number, number, number] {
  if (!/^#[\da-f]{6}$/i.test(color)) throw Error('Choose a solid six-digit hex colour.');
  const value = Number.parseInt(color.slice(1), 16);
  return [value >>> 16, (value >>> 8) & 255, value & 255];
}

function applyTint(data: Uint8ClampedArray, tint: [number, number, number]) {
  for (let i = 0; i < data.length; i += 4)
    for (let channel = 0; channel < 3; channel++)
      data[i + channel] = (data[i + channel]! * tint[channel]!) / 255;
}

/** Multiply RGB by the chosen tint. Preserve alpha and texture dimensions. */
export async function tintArtwork(files: Files, asset: string, color: string) {
  const tint = rgb(color);
  const { name, png } = editPath(files, asset);
  const { width, height } = artworkSize(name, files[name]!);
  const { canvas, ctx } = drawing(width, height);
  const bitmap = await decodeArtwork(name, files[name]!);
  try {
    ctx.drawImage(bitmap, 0, 0);
  } finally {
    bitmap.close();
  }
  const img = ctx.getImageData(0, 0, width, height);
  applyTint(img.data, tint);
  ctx.putImageData(img, 0, 0);
  return installPNG(files, name, png, await encodePNG(canvas));
}

type Image = { density: 1 | 2; bitmap: ImageBitmap };
type AssetIndex = Map<string, string>;
function imagePath(index: AssetIndex, stem: string, density: number) {
  const extensions = ['.png', '.jpg', '.jpeg', '.webp'];
  const template = stem.toLowerCase() + (density === 2 ? '@2x' : '');
  for (const extension of extensions) {
    const path = index.get(template + extension);
    if (path) return path;
  }
}

function firstCombo(source: string) {
  const chosen = /^\s*Combo1\s*:\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})/im.exec(source);
  return chosen
    ? (chosen.slice(1, 4).map((n) => Math.min(255, Number(n))) as [number, number, number])
    : undefined;
}

function glyphPrefix(files: AssetIndex) {
  for (let i = 0; i < 4096; i++) {
    const candidate = i ? 'studio-instant-' + i : 'studio-instant';
    if (
      !imagePath(files, candidate + '-0', 1) &&
      !imagePath(files, candidate + '-0', 2) &&
      !Array.from({ length: 9 }, (_, j) => j + 1).some(
        (n) => imagePath(files, candidate + '-' + n, 1) || imagePath(files, candidate + '-' + n, 2),
      )
    )
      return candidate;
  }
  throw Error('A free hit-circle prefix could not be allocated.');
}

function centred(
  ctx: CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D,
  image: Image | undefined,
  width: number,
  height: number,
  density: 1 | 2,
  scale: number,
) {
  if (!image) return;
  const ratio = (density * scale) / image.density;
  const w = image.bitmap.width * ratio,
    h = image.bitmap.height * ratio;
  ctx.drawImage(image.bitmap, (width - w) / 2, (height - h) / 2, w, h);
}

function sliderFallbacks(files: Files, keys: AssetIndex) {
  const next = { ...files };
  for (const ending of ['start', 'end']) {
    const base = 'slider' + ending + 'circle';
    // A deliberately custom slider cap may omit its overlay. Preserve that choice.
    if (imagePath(keys, base, 1) || imagePath(keys, base, 2)) continue;
    for (const density of [1, 2]) {
      for (const overlay of ['', 'overlay']) {
        const source = imagePath(keys, 'hitcircle' + overlay, density);
        if (
          !source ||
          (overlay && (imagePath(keys, base + overlay, 1) || imagePath(keys, base + overlay, 2)))
        )
          continue;
        const extension = artworkExtension.exec(source)![0];
        next[base + overlay + (density === 2 ? '@2x' : '') + extension] = files[source]!;
      }
    }
  }
  return next;
}

/** Stable's glyph render disappears faster than the playfield hit circle.
 * Bake one fixed-colour circle into the font while keeping the slider cap art.
 */
export async function instantFade(
  files: Files,
  options: { glyphs?: 'original' | 'dot' | 'none'; color?: string } = {},
) {
  const ini = readText(files);
  const configured =
    /^\s*HitCirclePrefix\s*:\s*(.+?)\s*(?:\/\/[^\r\n]*)?$/im.exec(ini)?.[1]?.trim() || 'default';
  if (/^studio-instant(?:-\d+)?$/i.test(configured))
    throw Error(
      'This draft already uses the instant-fade preset. Restore the earlier version before reapplying.',
    );
  const tint = options.color ? rgb(options.color) : firstCombo(ini);
  const over = !/^\s*HitCircleOverlayAboveNumb?er\s*:\s*0\b/im.test(ini);
  const keys = new Map(Object.keys(files).map((name) => [name.toLowerCase(), name] as const));
  const font = glyphPrefix(keys);
  const next = sliderFallbacks(files, keys);
  const images = new Map<string, Image>();
  async function load(stem: string, density: 1 | 2, retain = true) {
    const nominal = imagePath(keys, stem, density);
    const name = nominal ?? imagePath(keys, stem, density === 2 ? 1 : 2);
    if (!name) return;
    const cached = images.get(name);
    if (cached) return cached;
    const image: Image = {
      density: /@2x(?=\.[^.]+$)/i.test(name) ? 2 : 1,
      bitmap: await decodeArtwork(name, files[name]!),
    };
    if (retain) images.set(name, image);
    return image;
  }
  const hd = [
    'hitcircle',
    'hitcircleoverlay',
    ...Array.from({ length: 10 }, (_, i) => configured + '-' + i),
  ].some((stem) => imagePath(keys, stem, 2));
  let logicalWidth = 160;
  try {
    for (const density of (hd ? [1, 2] : [1]) as (1 | 2)[]) {
      const circle = await load('hitcircle', density);
      const overlay = await load('hitcircleoverlay', density);
      const scale = 1.25;
      const width =
        Math.ceil(
          Math.max(
            circle ? circle.bitmap.width / circle.density : 0,
            overlay ? overlay.bitmap.width / overlay.density : 0,
            !circle && !overlay ? 128 : 1,
          ) * scale,
        ) * density;
      const height =
        Math.ceil(
          Math.max(
            circle ? circle.bitmap.height / circle.density : 0,
            overlay ? overlay.bitmap.height / overlay.density : 0,
            !circle && !overlay ? 128 : 1,
          ) * scale,
        ) * density;
      if (density === 1) logicalWidth = width;
      // The game positions both resolutions by their SD glyph metrics.
      const w = logicalWidth * density;
      if (w * height > 600_000) throw Error('The hit circle is too large to bake into ten glyphs.');
      const background = drawing(w, height);
      if (circle) {
        centred(background.ctx, circle, w, height, density, scale);
        if (tint) {
          const pixels = background.ctx.getImageData(0, 0, w, height);
          applyTint(pixels.data, tint);
          background.ctx.putImageData(pixels, 0, 0);
        }
      } else if (!overlay) {
        const ctx = background.ctx;
        ctx.beginPath();
        ctx.arc(w / 2, height / 2, Math.min(w, height) * 0.4, 0, 2 * Math.PI);
        ctx.strokeStyle = '#ebefff';
        ctx.lineWidth = Math.min(w, height) * 0.06;
        ctx.stroke();
      }
      for (let digit = 0; digit < 10; digit++) {
        const { canvas, ctx } = drawing(w, height);
        ctx.drawImage(background.canvas, 0, 0);
        if (!over) centred(ctx, overlay, w, height, density, scale);
        if ((options.glyphs ?? 'original') === 'original') {
          const glyph = await load(configured + '-' + digit, density, false);
          if (glyph) {
            try {
              centred(ctx, glyph, w, height, density, 1);
            } finally {
              glyph.bitmap.close();
            }
          } else {
            ctx.fillStyle = '#f4f5ff';
            ctx.font = 'bold ' + Math.round(height * 0.28) + 'px sans-serif';
            ctx.textAlign = 'center';
            ctx.textBaseline = 'middle';
            ctx.fillText(String(digit), w / 2, height / 2);
          }
        } else if (options.glyphs === 'dot') {
          ctx.beginPath();
          ctx.arc(w / 2, height / 2, Math.min(w, height) * 0.025, 0, 2 * Math.PI);
          ctx.fillStyle = '#f4f5ff';
          ctx.fill();
        }
        if (over) centred(ctx, overlay, w, height, density, scale);
        next[font + '-' + digit + (density === 2 ? '@2x.png' : '.png')] = await encodePNG(canvas);
      }
    }
  } finally {
    for (const image of images.values()) image.bitmap.close();
  }
  const blank = await encodePNG(drawing(1, 1).canvas);
  for (const stem of ['hitcircle', 'hitcircleoverlay']) {
    for (const density of [1, 2] as const) {
      const requested = stem + (density === 2 ? '@2x.png' : '.png');
      const prior = keys.get(requested.toLowerCase());
      if (prior || density === 1 || hd) next[prior ?? requested] = blank;
    }
  }
  let updated = patchIni(ini, 'Fonts', 'HitCirclePrefix', font);
  updated = patchIni(updated, 'Fonts', 'HitCircleOverlap', String(logicalWidth));
  const version = /^\s*Version\s*:\s*(\S+)/im.exec(ini)?.[1]?.toLowerCase();
  if (version !== 'latest' && !(Number(version) > 1))
    updated = patchIni(updated, 'General', 'Version', '2.7');
  const result = setText(next, 'skin.ini', updated);
  checkFiles(result);
  return result;
}
