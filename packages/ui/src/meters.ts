// Timing hooks are deliberately independent of Svelte. A frame never subscribes
// to overlay state, and switching off sampling removes the animation callback.
export type Operation =
  'Replay search' | 'Beatmap search' | 'Replay load' | 'Skin decode' | 'Library refresh';
type Assets = {
  images: Record<string, HTMLImageElement>;
  animations?: Record<string, HTMLImageElement[]>;
  sounds: Record<string, AudioBuffer>;
};
const surfaces = new WeakMap<HTMLCanvasElement, WeakRef<Assets>>();
let measuring = false;
let recording = false;
let last = 0;
let raf = 0;
let frames = 0;
let draws = 0;
let monitorHz = 0,
  paced = 0;
export function setMonitorRefresh(hz: number) {
  if (hz !== monitorHz) paced = 0;
  monitorHz = hz;
}
export function recordPacedFrame() {
  if (measuring) paced++;
}
let completed = 0,
  sampleWidth = 0;
export function finishSample(width: number) {
  if (measuring) {
    completed++;
    sampleWidth = width;
  }
}
const intervals: number[] = [];
const paints: number[] = [];
let work: { name: Operation; ms: number }[] = [];
let generation = 0;

function frame(now: number) {
  if (last && now > last && intervals.length < 2048) intervals.push(now - last);
  last = now;
  frames++;
  raf = requestAnimationFrame(frame);
}

export function monitorFrames(active: boolean, capture: boolean, cadence: boolean) {
  if (raf) cancelAnimationFrame(raf);
  raf = last = 0;
  measuring = active;
  recording = capture;
  generation++;
  work = [];
  paced = completed = sampleWidth = 0;
  frames = draws = intervals.length = paints.length = 0;
  if (active && cadence) raf = requestAnimationFrame(frame);
}

export function startDraw(canvas: HTMLCanvasElement, assets?: Assets) {
  if (assets && surfaces.get(canvas)?.deref() !== assets) surfaces.set(canvas, new WeakRef(assets));
  return measuring ? performance.now() : undefined;
}

export function finishDraw(start?: number) {
  if (start === undefined) return;
  draws++;
  if (paints.length < 2048) paints.push(performance.now() - start);
}

export async function profileTask<T>(name: Operation, run: () => Promise<T>): Promise<T> {
  if (!recording) return run();
  const start = performance.now(),
    job = generation;
  try {
    return await run();
  } finally {
    if (recording && generation === job && work.length < 64)
      work.push({ name, ms: rounded(performance.now() - start) });
  }
}

function rounded(n: number) {
  return Math.round(n * 100) / 100;
}

function distribution(values: number[]) {
  if (!values.length) return null;
  values.sort((a, b) => a - b);
  const at = (fraction: number) => rounded(values[Math.ceil(values.length * fraction) - 1]!);
  return { p50: at(0.5), p95: at(0.95), max: at(1) };
}

function footprint() {
  const images = new Set<HTMLImageElement>();
  const audio = new Set<AudioBuffer>();
  let pixels = 0,
    width = 0,
    height = 0;
  for (const canvas of document.querySelectorAll('canvas')) {
    pixels += canvas.width * canvas.height;
    if (canvas.width * canvas.height > width * height) {
      width = canvas.width;
      height = canvas.height;
    }
    const skin = surfaces.get(canvas)?.deref();
    if (!skin) continue;
    for (const image of Object.values(skin.images)) if (image) images.add(image);
    for (const sequence of Object.values(skin.animations ?? {}))
      for (const image of sequence) if (image) images.add(image);
    for (const buffer of Object.values(skin.sounds)) if (buffer) audio.add(buffer);
  }
  let imageBytes = 0,
    soundBytes = 0;
  for (const image of images) imageBytes += image.naturalWidth * image.naturalHeight * 4;
  for (const buffer of audio) soundBytes += buffer.length * buffer.numberOfChannels * 4;
  return { width, height, canvasBytes: pixels * 4, imageBytes, soundBytes };
}

// Only fixed renderer names enter profiler exports, never arbitrary page text.
function activeRenderers() {
  const counts = new Map<string, number>();
  for (const canvas of document.querySelectorAll<HTMLCanvasElement>('canvas[data-renderer]')) {
    const name = canvas.dataset.renderer;
    if (
      !canvas.clientWidth ||
      !canvas.clientHeight ||
      !name ||
      !['WebGPU', 'WebGL 2', 'Canvas 2D'].includes(name)
    )
      continue;
    counts.set(name, (counts.get(name) ?? 0) + 1);
  }
  return Array.from(counts, ([name, n]) => (n > 1 ? name + ' ×' + n : name)).join(' + ');
}

export function sampleView(elapsed: number, includeSizes: boolean) {
  const sample = {
    ms: rounded(elapsed),
    renderer: activeRenderers(),
    ...(monitorHz ? { monitorHz, pacedFps: rounded((1000 * paced) / elapsed) } : {}),
    fps: frames ? rounded((1000 * frames) / elapsed) : null,
    ...(completed ? { renderFps: rounded((1000 * completed) / elapsed), sampleWidth } : {}),
    draws: rounded((1000 * draws) / elapsed),
    frameMs: distribution(intervals),
    drawMs: distribution(paints),
    sizes: includeSizes ? footprint() : null,
    operations: work,
  };
  paced = completed = sampleWidth = 0;
  frames = draws = intervals.length = paints.length = 0;
  work = [];
  return sample;
}
export type ViewSample = ReturnType<typeof sampleView>;
