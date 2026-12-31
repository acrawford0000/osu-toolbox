import { designs, draw, sample } from './counter.js';

export type Counter = {
  id: string;
  name: string;
  width: number;
  height: number;
  description: string;
};
export const counters: readonly Counter[] = designs;

// The card, inspector and desktop window share one renderer with the offline tosu export.
export function preview(canvas: HTMLCanvasElement, counter: Counter, compact: boolean) {
  const width = compact ? 600 : 1200;
  if (canvas.width !== width) canvas.width = width;
  const height = compact ? 190 : 675;
  if (canvas.height !== height) canvas.height = height;
  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  const scale = (compact ? 322.5 : 525) / Math.max(counter.width, counter.height * 2.3);
  const x = compact ? (canvas.width - counter.width * scale) / 2 : 80;
  const y = compact ? (canvas.height - counter.height * scale) / 2 : 80;
  ctx.resetTransform();
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  ctx.translate(x, y);
  ctx.scale(scale, scale);
  draw(ctx, counter.id, sample);
}

export function thumbnail(counter: Counter) {
  const canvas = document.createElement('canvas');
  canvas.width = 420;
  canvas.height = 300;
  const ctx = canvas.getContext('2d');
  if (ctx) {
    const shade = ctx.createLinearGradient(0, 0, 0, canvas.height);
    shade.addColorStop(0, '#262541');
    shade.addColorStop(0.6, '#874974');
    shade.addColorStop(1, '#171a30');
    ctx.fillStyle = shade;
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.translate((canvas.width - counter.width) / 2, (canvas.height - counter.height) / 2);
    draw(ctx, counter.id, sample);
  }
  return canvas.toDataURL();
}
