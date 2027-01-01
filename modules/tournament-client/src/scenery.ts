import { directions, type Gradient } from './studio';
// Design-space geometry is shared by preview and output, independent of resolution.
let reduced: MediaQueryList | undefined;
function reduceMotion() {
  reduced ??= window.matchMedia('(prefers-reduced-motion: reduce)');
  return reduced.matches;
}

export type Fade = { end: number; duration: number };
export function beginFade(duration: number): Fade | undefined {
  if (!duration || reduceMotion()) return;
  return { end: performance.now() + duration, duration };
}

// Fade in only the newly composed frame. A hidden feed or revoked chat must
// disappear immediately, so never retain a previous scene for blending.
export function paintFade(ctx: CanvasRenderingContext2D, color: string, fade: Fade) {
  const remaining = fade.end - performance.now();
  if (remaining <= 0 || reduceMotion()) return false;
  ctx.save();
  ctx.globalAlpha = Math.min(1, remaining / fade.duration);
  ctx.fillStyle = color;
  ctx.fillRect(0, 0, ctx.canvas.width, ctx.canvas.height);
  ctx.restore();
  return true;
}

// Rasterise the diagonal edges once. A one-period overscan lets the film
// translate seamlessly without re-antialiasing long oblique strokes each frame.
function stripes(left: string, right: string, ink: string) {
  const canvas = document.createElement('canvas');
  canvas.width = 1536;
  canvas.height = 720;
  const ctx = canvas.getContext('2d')!;
  const fill = ctx.createLinearGradient(0, 0, 0, canvas.height);
  fill.addColorStop(0, left);
  fill.addColorStop(0.5, ink);
  fill.addColorStop(1, right);
  ctx.fillStyle = fill;
  ctx.strokeStyle = fill;
  const path = new Path2D();
  for (let x = -1024; x < 1600; x += 256) {
    for (const [offset, thickness] of [
      [0, 46],
      [53, 8],
      [78, 2],
      [172, 14],
      [194, 2],
    ] as const) {
      const start = x + offset;
      path.moveTo(start, 720);
      path.lineTo(start + 504, 0);
      path.lineTo(start + 504 + thickness, 0);
      path.lineTo(start + thickness, 720);
      path.closePath();
    }
  }
  ctx.globalAlpha = 0.16;
  ctx.fill(path);
  ctx.globalAlpha = 0.27;
  ctx.lineWidth = 1.5;
  ctx.stroke(path);
  return { canvas, left, right, ink };
}

function cells() {
  const path = new Path2D();
  const radius = 42;
  const pitch = Math.sqrt(3) * radius;
  for (let i = 0; i <= 21; i++) {
    for (let j = -1; j <= 10; j++) {
      const x = i * radius * 1.5;
      const y = (j + (i % 2) * 0.5) * pitch;
      // Only draw the upper half. Neighbouring cells complete the lattice.
      path.moveTo(x - radius, y);
      path.lineTo(x - radius / 2, y - pitch / 2);
      path.lineTo(x + radius / 2, y - pitch / 2);
      path.lineTo(x + radius, y);
    }
  }
  return path;
}

function bubbles(layer: number) {
  const path = new Path2D();
  for (let i = 0; i < 18; i++) {
    const x = (i * 331 + layer * 101) % 1280;
    const y = ((i * 181 + layer * 379) % 960) - 120;
    const r = 6 + layer * 4 + ((i * 43) % 37);
    path.moveTo(x + r, y);
    path.arc(x, y, r, 0, Math.PI * 2);
  }
  return path;
}

let lines: ReturnType<typeof stripes> | undefined;
let honeycomb: Path2D | undefined;
let circles: Path2D[] | undefined;

export function scenery(
  ctx: CanvasRenderingContext2D,
  motion: string,
  left: string,
  right: string,
  ink: string,
) {
  if (!motion || motion === 'Still') return;
  const time = reduceMotion() ? 0 : performance.now() / 1000;
  if (motion === 'Lines') {
    if (!lines || lines.left !== left || lines.right !== right || lines.ink !== ink) {
      lines = stripes(left, right, ink);
    }
    ctx.drawImage(lines.canvas, Math.round((time * 42) % 256) - 256, 0);
    return;
  }
  ctx.save();
  const wash = ctx.createLinearGradient(0, 0, 1280, 0);
  wash.addColorStop(0, left);
  wash.addColorStop(0.5, ink);
  wash.addColorStop(1, right);
  ctx.fillStyle = wash;
  ctx.strokeStyle = wash;
  if (motion === 'Circles') {
    circles ??= [bubbles(0), bubbles(1), bubbles(2)];
    circles.forEach((path, i) => {
      const distance = (time * (16 + i * 14)) % 960;
      ctx.save();
      ctx.translate(0, distance);
      ctx.lineWidth = i + 1;
      ctx.globalAlpha = 0.25;
      ctx.stroke(path);
      ctx.globalAlpha = 0.08;
      ctx.fill(path);
      ctx.translate(0, -960);
      ctx.fill(path);
      ctx.globalAlpha = 0.25;
      ctx.stroke(path);
      ctx.restore();
    });
  } else if (motion === 'Honeycomb') {
    honeycomb ??= cells();
    ctx.globalAlpha = 0.17;
    ctx.lineWidth = 2;
    ctx.stroke(honeycomb);
    const x = 640 + 720 * Math.sin(0.32 * time);
    const y = 360 + 280 * Math.cos(0.59 * time);
    const light = ctx.createRadialGradient(x, y, 0, x, y, 360);
    light.addColorStop(0, ink);
    light.addColorStop(1, 'transparent');
    ctx.beginPath();
    ctx.rect(x - 360, y - 360, 720, 720);
    ctx.clip();
    ctx.strokeStyle = light;
    ctx.globalAlpha = 0.63;
    ctx.stroke(honeycomb);
  }
  ctx.restore();
}
export function gradientLayer(ctx: CanvasRenderingContext2D, g: Gradient) {
  if (!g.enabled || g.opacity === 0) return;
  const angle = (directions.indexOf(g.direction) * Math.PI) / 4;
  const x = Math.cos(angle),
    y = Math.sin(angle);
  const radius = Math.abs(x) * 640 + Math.abs(y) * 360;
  const offset = g.animate && !reduceMotion() ? Math.sin(performance.now() / 3200) * 0.35 : 0;
  const start = radius * (offset - 1),
    end = radius * (offset + 1);
  const fill = ctx.createLinearGradient(
    640 + x * start,
    360 + y * start,
    640 + x * end,
    360 + y * end,
  );
  fill.addColorStop(0, g.from);
  fill.addColorStop(1, g.to);
  ctx.save();
  ctx.globalAlpha = g.opacity;
  ctx.fillStyle = fill;
  ctx.fillRect(0, 0, 1280, 720);
  ctx.restore();
}
