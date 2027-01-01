import { readLegacy } from '@osu-toolbox/module-replay-viewer/studio';
import { drawing, encodePNG } from './artwork-pixels';
import { patchIni, readText, setText } from './draft';
import type { Files } from './desktop';
import { proposal } from './files';

const sprites = { cursor: 40, cursormiddle: 12, cursortrail: 24 } as const;
type Part = keyof typeof sprites;

// Draw at the target density so the high-resolution edges aren't upscaled pixels.
async function sprite(part: Part, density: number, color: string) {
  const side = sprites[part] * density;
  const { canvas, ctx } = drawing(side, side);
  ctx.translate(side / 2, side / 2);
  ctx.scale(density, density);
  function disc(radius: number, fill: string | CanvasGradient) {
    ctx.beginPath();
    ctx.arc(0, 0, radius, 0, 2 * Math.PI);
    ctx.fillStyle = fill;
    ctx.fill();
  }
  if (part === 'cursor') {
    ctx.beginPath();
    ctx.arc(0, 0, 14, 0, 2 * Math.PI);
    ctx.lineWidth = 8;
    ctx.strokeStyle = '#101522';
    ctx.stroke();
    ctx.lineWidth = 5;
    ctx.strokeStyle = color;
    ctx.stroke();
    ctx.beginPath();
    ctx.arc(0, 0, 15, Math.PI * 1.1, Math.PI * 1.55);
    ctx.lineCap = 'round';
    ctx.lineWidth = 1.5;
    ctx.strokeStyle = '#ffffffc0';
    ctx.stroke();
  } else if (part === 'cursormiddle') {
    disc(5.5, '#101522');
    disc(4, color);
    disc(2, '#ffffff');
  } else {
    const fade = ctx.createRadialGradient(0, 0, 0, 0, 0, 12);
    fade.addColorStop(0, color + 'de');
    fade.addColorStop(0.45, color + '80');
    fade.addColorStop(1, color + '00');
    disc(12, fade);
  }
  return { content: await encodePNG(canvas), side };
}

export async function cursorSet(files: Files, color: string, empty: string[]) {
  if (!/^#[\da-f]{6}$/i.test(color)) throw Error('Choose a solid cursor color.');
  const existing = new Map<string, string>();
  for (const path of Object.keys(files)) {
    if (!/^cursor(?:middle|trail)?(?:-\d+)?(?:@2x)?\.(?:png|jpe?g|webp)$/i.test(path)) continue;
    const key = path.toLowerCase();
    if (existing.has(key) || !key.endsWith('.png') || key.includes('-'))
      throw Error('Move duplicate, numbered or non-PNG cursor variants to a backup folder first.');
    existing.set(key, path);
  }

  const ini = readText(files);
  const center = readLegacy(ini).cursorCentre === false;
  let next = files;
  if (center) {
    const updated = patchIni(ini, 'General', 'CursorCentre', '1');
    if (readLegacy(updated).cursorCentre === false)
      throw Error('Check for duplicate CursorCentre settings in skin.ini.');
    next = setText(next, 'skin.ini', updated);
  }
  const previews: { name: string; side: number; replace: boolean }[] = [];
  for (const part of Object.keys(sprites) as Part[]) {
    for (const density of [1, 2]) {
      const key = part + (density === 2 ? '@2x.png' : '.png');
      const name = existing.get(key) ?? key;
      const { content, side } = await sprite(part, density, color);
      // Reuse the folder copy checks for temporary folders and case-insensitive collisions.
      next = proposal(next, { [name]: content }, name, name, 'copy', empty).next;
      previews.push({ name, side, replace: existing.has(key) });
    }
  }
  return { next, previews, center };
}
