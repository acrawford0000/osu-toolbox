import { zipSync, strToU8 } from 'fflate';
import { alpha, fade, type Cue, type Project } from './timing';

export function y(p: Project) {
  return p.position === 'top' ? 80 : p.position === 'center' ? 240 : 400;
}

function context(canvas: HTMLCanvasElement) {
  const ctx = canvas.getContext('2d');
  if (!ctx) throw Error('Canvas unavailable. Reopen the app and retry.');
  return ctx;
}

// Draw once per cue at storyboard resolution, with room for outlines and descenders.
export function sprite(cue: Cue, p: Project) {
  const surface = document.createElement('canvas');
  const ctx = context(surface);
  const lines = cue.text.split('\n');
  const bold = p.style === 'bold';
  let size = bold ? 32 : 26;
  const font = () => (bold ? '800 ' : '600 ') + size + 'px sans-serif';
  ctx.font = font();
  const width = () =>
    Math.max(
      ...lines.map((line) => {
        const m = ctx.measureText(line);
        return Math.max(m.width, 2 * m.actualBoundingBoxLeft, 2 * m.actualBoundingBoxRight);
      }),
    );
  ctx.textAlign = 'center';
  size = Math.min(size, Math.floor((size * 594) / Math.max(1, width())));
  if (size < 12) throw Error('Line ' + cue.line + ' is too wide. Split it into shorter lines.');
  ctx.font = font();
  const step = Math.ceil(size * 1.4);
  surface.width = Math.ceil(width() / 2) * 2 + 16;
  surface.height = step * lines.length + 14;
  ctx.font = font();
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.lineJoin = 'round';
  ctx.strokeStyle = 'black';
  ctx.fillStyle = p.color;
  ctx.lineWidth = bold ? 5 : 4;
  lines.forEach((text, i) => {
    const x = surface.width / 2,
      center = 7 + step * (i + 0.5);
    ctx.strokeText(text, x, center);
    ctx.fillText(text, x, center);
  });
  return surface;
}
export function draw(
  canvas: HTMLCanvasElement,
  image: HTMLCanvasElement | undefined,
  cue: Cue | undefined,
  time: number,
  p: Project,
) {
  if (canvas.width !== 640 || canvas.height !== 480) {
    canvas.width = 640;
    canvas.height = 480;
  }
  const ctx = context(canvas);
  ctx.clearRect(0, 0, 640, 480);
  if (image && cue) {
    ctx.globalAlpha = alpha(cue, time, p);
    ctx.drawImage(image, 320 - image.width / 2, y(p) - image.height / 2);
  }
}
function event(c: Cue, p: Project, path: string) {
  const { start, end } = c;
  const f = fade(c, p);
  const commands = f
    ? [' F,0,' + start + ',' + (start + f) + ',0,1', ' F,0,' + (end - f) + ',' + end + ',1,0']
    : [' F,0,' + start + ',' + end + ',1,1'];
  return ['Sprite,Foreground,Centre,"' + path + '",320,' + y(p), ...commands];
}
function imagePath(id: number) {
  return 'sb/lyrics/' + String(id).padStart(4, '0') + '.png';
}
export async function archive(
  cues: Cue[],
  p: Project,
  signal: AbortSignal,
  progress: (count: number) => void,
  native = false,
) {
  const ids = new Map<string, number>();
  const images: Uint8Array<ArrayBuffer>[] = [];
  const timing: number[][] = [];
  const events = ['[Events]'];
  let bytes = 0;
  for (const [i, c] of cues.entries()) {
    signal.throwIfAborted();
    let id = ids.get(c.text);
    if (!id) {
      id = ids.size + 1;
      ids.set(c.text, id);
      const canvas = sprite(c, p);
      const blob = await new Promise<Blob | null>((done) => canvas.toBlob(done, 'image/png'));
      if (!blob) throw Error('Image encoding failed. Try a smaller set of cues.');
      bytes += blob.size;
      if (bytes > 16 * 1024 * 1024) throw Error('Images exceed 16 MiB. Split the project.');
      images.push(new Uint8Array(await blob.arrayBuffer()));
    }
    if (native) timing.push([id, c.start, c.end, fade(c, p)]);
    else events.push(...event(c, p, imagePath(id)));
    if (i % 10 === 0) progress(i + 1);
  }
  signal.throwIfAborted();
  if (native) {
    // The bridge accepts a numeric manifest followed by the exact PNG bytes.
    const header = JSON.stringify([y(p), timing, images.map((image) => image.byteLength)]) + '\n';
    return new Blob([header, ...images]);
  }
  const files: Record<string, Uint8Array> = {};
  images.forEach((image, index) => (files[imagePath(index + 1)] = image));
  files['storyboard.osb'] = strToU8(events.join('\r\n') + '\r\n');
  return new Blob([zipSync(files, { level: 0 }).slice()], { type: 'application/zip' });
}
export function download(blob: Blob, name: string) {
  const link = document.createElement('a');
  link.href = URL.createObjectURL(blob);
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 30000);
}
