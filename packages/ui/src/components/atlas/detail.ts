import type { Frame } from './view.ts';

type Context = CanvasRenderingContext2D;
type Origin = Pick<Frame, 'left' | 'top' | 'scale'> & { ratio: number };

// Keep some room on each side for small movements. Larger pans shift the
// existing pixels and repaint only the newly exposed strips. Everything
// here is in device pixels until we hand the strip back to the painter.
const margin = 96;
const maxPixels = 8 * 1024 * 1024; // 32 MiB at four bytes per pixel

export function detailLayer(layer: (ctx: Context, view: Frame) => void) {
  let cache: Context | undefined;
  let origin: Origin | undefined;

  function dispose() {
    if (cache) cache.canvas.width = 0;
    cache = undefined;
    origin = undefined;
  }

  function draw(ctx: Context, view: Frame, ratio: number) {
    const w = ctx.canvas.width + margin * 2;
    const h = ctx.canvas.height + margin * 2;
    if (w * h > maxPixels) {
      dispose();
      return layer(ctx, view);
    }
    if (!cache) {
      const canvas = document.createElement('canvas');
      cache = canvas.getContext('2d', { willReadFrequently: true }) ?? undefined;
      if (!cache) return layer(ctx, view);
    }
    const off = cache;
    const tile = off.canvas;
    if (tile.width !== w || tile.height !== h) {
      tile.width = w;
      tile.height = h;
      origin = undefined;
    }
    const { left, top, scale } = view;
    function paint(base: Origin, x: number, y: number, width: number, height: number) {
      if (!width || !height) return;
      off.save();
      off.beginPath();
      off.rect(x, y, width, height);
      off.clip();
      off.clearRect(x, y, width, height);
      off.setTransform(ratio, 0, 0, ratio, x, y);
      layer(off, {
        ...view,
        w: width / ratio,
        h: height / ratio,
        left: base.left + (margin - x) / ratio,
        top: base.top + (margin - y) / ratio,
      });
      off.restore();
    }
    // Snap only the translation of the raster. Measure from the stored
    // origin every time so subpixel pointer deltas never accumulate drift.
    let dx = origin ? Math.round((left - origin.left) * ratio) : 0;
    let dy = origin ? Math.round((top - origin.top) * ratio) : 0;
    if (
      !origin ||
      origin.scale !== scale ||
      origin.ratio !== ratio ||
      Math.abs(dx) >= w ||
      Math.abs(dy) >= h
    ) {
      origin = { left, top, scale, ratio };
      paint(origin, 0, 0, w, h);
      dx = dy = 0;
    } else if (Math.abs(dx) > margin || Math.abs(dy) > margin) {
      origin.left += dx / ratio;
      origin.top += dy / ratio;
      off.globalCompositeOperation = 'copy';
      off.drawImage(tile, dx, dy);
      off.globalCompositeOperation = 'source-over';
      paint(origin, dx > 0 ? 0 : w + dx, 0, Math.abs(dx), h);
      paint(origin, Math.max(dx, 0), dy > 0 ? 0 : h + dy, w - Math.abs(dx), Math.abs(dy));
      dx = dy = 0;
    }
    ctx.save();
    ctx.resetTransform();
    ctx.drawImage(tile, dx - margin, dy - margin);
    ctx.restore();
  }
  return { draw, dispose };
}
