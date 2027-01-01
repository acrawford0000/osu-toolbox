import { arc, fill, ink, light, rect, stroke, text, type Scene } from './brush.ts';
import { frameIndex, sample, standardActions, type AnalysisCursor } from './model.ts';
import { clamp } from './playfield.ts';

// Reconstruct from chart time on every seek. Limit even a burst of coincident
// input frames to a small window, without consulting the score or hit results.
function path(s: Scene, track: AnalysisCursor) {
  const { ctx, cursorSize: scale } = s;
  const { frames, color, flipX, flipY } = track;
  const time = s.time + track.offset;
  const head = sample({ mode: 0, frames }, time);
  if (!head) return;
  const end = frameIndex(frames, time);
  const start = Math.max(frameIndex(frames, time - 500) + 1, end - 191);
  const x = (v: number) => (flipX ? 512 - v : v);
  const y = (v: number) => (flipY ? 384 - v : v);
  const cx = x(head[1]),
    cy = y(head[2]);
  ctx.save();
  ctx.globalAlpha = 0.8;
  ctx.beginPath();
  for (let i = start; i <= end; i++) {
    const f = frames[i]!;
    ctx.lineTo(x(f[1]), y(f[2]));
  }
  ctx.lineTo(cx, cy);
  stroke(ctx, ink, 3.4 * scale);
  stroke(ctx, color, 1.6 * scale);
  for (let i = start; i <= end; i++) {
    const f = frames[i]!;
    const px = x(f[1]),
      py = y(f[2]);
    const down = standardActions(f[3]) & ~standardActions(frames[i - 1]?.[3] ?? 0);
    ctx.globalAlpha = 1 - 0.75 * ((time - f[0]) / 500);
    if (!down) {
      arc(ctx, px, py, 2.7 * scale);
      fill(ctx, color);
      stroke(ctx, ink, 1.2 * scale);
      arc(ctx, px, py, 1.3 * scale);
      fill(ctx, light);
      continue;
    }
    const r = 5.5 * scale;
    ctx.beginPath();
    if (down & 1) {
      ctx.moveTo(px - r, py - r);
      ctx.lineTo(px + r, py + r);
      ctx.moveTo(px - r, py + r);
      ctx.lineTo(px + r, py - r);
    }
    if (down & 2) {
      ctx.moveTo(px - r, py);
      ctx.lineTo(px + r, py);
      ctx.moveTo(px, py - r);
      ctx.lineTo(px, py + r);
    }
    stroke(ctx, ink, 4 * scale);
    stroke(ctx, color, 2.4 * scale);
  }
  ctx.restore();
  return { x: cx, y: cy, pressed: !!standardActions(head[3]), color, id: track.id };
}

export function analysisCursors(s: Scene) {
  const { ctx, cursorSize: scale } = s;
  const tracks = s.analysisPlayers ?? [
    {
      id: 'A',
      frames: s.replay.frames,
      color: s.colors[0],
      offset: 0,
      flipX: false,
      flipY: false,
    },
  ];
  const heads = tracks.map((t) => path(s, t));
  const labels: [number, number][] = [];
  for (const head of heads) {
    if (!head) continue;
    const { x, y, pressed, color, id } = head;
    const r = (pressed ? 11 : 8) * scale;
    arc(ctx, x, y, r);
    stroke(ctx, ink, 5 * scale);
    stroke(ctx, color, 2.8 * scale);
    arc(ctx, x, y, 1.5 * scale);
    fill(ctx, light);
    if (tracks.length === 1) continue;
    // Offset tags at crossings so players remain identifiable even with
    // identical paths or user-selected colors.
    for (let i = 0; i < 16; i++) {
      const angle = ((i - 1) * Math.PI) / 4;
      const distance = 20 + r + (i >= 8 ? 24 : 0);
      const tx = clamp(x + Math.cos(angle) * distance, -37, 549);
      const ty = clamp(y + Math.sin(angle) * distance, -26, 410);
      if (
        i < 15 &&
        (labels.some(([a, b]) => Math.abs(tx - a) < 21 && Math.abs(ty - b) < 21) ||
          heads.some((other) => other && Math.hypot(tx - other.x, ty - other.y) < 15 + 11 * scale))
      )
        continue;
      labels.push([tx, ty]);
      const bearing = Math.atan2(ty - y, tx - x);
      ctx.beginPath();
      ctx.moveTo(x + r * Math.cos(bearing), y + r * Math.sin(bearing));
      ctx.lineTo(tx, ty);
      stroke(ctx, ink, 3.2);
      stroke(ctx, color, 1.5);
      rect(ctx, tx - 9, ty - 9, 18, 18, 5, ink);
      stroke(ctx, color, 1.8);
      text(ctx, id, tx, ty, 12);
      break;
    }
  }
}
