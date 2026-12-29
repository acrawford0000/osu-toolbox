import { spriteFragment, spriteVertex, trackFragment, trackVertex } from './gpu-shaders.ts';

declare const __REPLAY_WASM__: boolean;
export const sharedAvailable = typeof __REPLAY_WASM__ !== 'undefined' && __REPLAY_WASM__;
export type ReplayAcceleration = 'auto' | 'canvas' | 'webgpu' | 'shared-gl' | 'legacy';
export function accelerationChoice(v: string): ReplayAcceleration {
  return v === 'canvas' ||
    (sharedAvailable && (v === 'webgpu' || v === 'shared-gl' || v === 'legacy'))
    ? v
    : 'auto';
}
let playfield: 'loading' | 'webgpu' | 'webgl2' | 'fallback' = 'loading';
export function sharedStatus(value: typeof playfield) {
  playfield = value;
}
export function automaticRenderer() {
  return preference === 'auto';
}
export function sharedPreference() {
  if (!sharedAvailable) return;
  if (preference === 'auto' || preference === 'webgpu') return 'webgpu';
  if (preference === 'shared-gl') return 'webgl2';
}
type Status = 'idle' | 'webgl2' | 'unavailable' | 'software' | 'lost';
let preference: ReplayAcceleration = 'auto';
let status: Status = 'idle';
const counts = { tints: 0, lights: 0, tracks: 0, fallbacks: 0 };
let generation = 0;
let renderer: 'WebGPU' | 'WebGL 2' | 'Canvas 2D' = 'Canvas 2D';

export function recordRenderer(canvas: HTMLCanvasElement, name: typeof renderer) {
  renderer = name;
  // Workers send stats along with the bitmap. Publish only after the visible canvas accepts it.
  if (canvas.dataset && canvas.dataset.renderer !== name) canvas.dataset.renderer = name;
}

export function paintedRenderer(shared: boolean): typeof renderer {
  return shared ? (playfield === 'webgpu' ? 'WebGPU' : 'WebGL 2') : 'Canvas 2D';
}

/** Counts newly prepared layers across all panels in this WebView. A cache
 * hit needs only drawImage and does not submit another shader pass. */
export function replayAcceleration() {
  return {
    preference,
    renderer,
    shared: sharedPreference() ? playfield : undefined,
    status: preference === 'canvas' ? ('canvas' as const) : status,
    ...counts,
  };
}

export function graphicsGeneration() {
  return generation;
}

export function setReplayAcceleration(value: ReplayAcceleration) {
  if (preference === value) return;
  preference = accelerationChoice(value);
  playfield = 'loading';
  generation++;
}

// Keep independent variants when two panels draw the same object or image.
// The LRU owns only derived layers, never a decoded map or skin. Bound both
// the pixel count (large tracks) and the number of canvases (tiny sprites).
export type PreparedLayer = HTMLCanvasElement | OffscreenCanvas | ImageBitmap;

export function drawingSurface(width: number, height: number) {
  if (typeof document === 'undefined') return new OffscreenCanvas(width, height);
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  return canvas;
}
export class LayerCache<T extends { layer: PreparedLayer }> {
  private revision = generation;
  private ids = new WeakMap<object, number>();
  private nextId = 0;
  private entries = new Map<string, { value: T; frame: number }>();
  private frame = 0;
  private pixels = 0;
  // Several tracks can occupy one page. Charge its full allocation once
  // until the last entry is evicted. Sprites always own their own layer.
  private readonly owners = new Map<PreparedLayer, number>();
  private readonly maxEntries: number;
  private readonly maxPixels: number;

  private readonly burst?: { entries: number; pixels: number };

  constructor(maxEntries: number, maxPixels: number, burst?: { entries: number; pixels: number }) {
    this.burst = burst;
    this.maxEntries = maxEntries;
    this.maxPixels = maxPixels;
  }

  key(source: object, variant: string) {
    let id = this.ids.get(source);
    if (id === undefined) this.ids.set(source, (id = ++this.nextId));
    return id + '/' + variant;
  }

  // One paint can include multiple panels. Protect the previous paint too:
  // the newest slider is often drawn before any of the old ones are touched.
  beginFrame() {
    this.frame++;
    this.trim(0, 0);
  }

  owns(layer: PreparedLayer) {
    return this.owners.has(layer);
  }

  clear() {
    for (const layer of this.owners.keys()) if ('close' in layer) layer.close();
    this.owners.clear();
    this.entries.clear();
    this.pixels = 0;
    this.revision = generation;
  }

  get(key: string) {
    // Track keys can survive a context reset. Validate the layer on access.
    if (this.revision !== generation) this.clear();
    const cached = this.entries.get(key);
    if (cached && (!this.burst || cached.frame !== this.frame)) {
      cached.frame = this.frame;
      this.entries.delete(key);
      this.entries.set(key, cached);
    }
    return cached?.value;
  }

  private trim(extraEntries: number, extraPixels: number) {
    while (
      this.entries.size + extraEntries > this.maxEntries ||
      this.pixels + extraPixels > this.maxPixels
    ) {
      const oldest = this.entries.entries().next().value;
      if (!oldest) break;
      const [
        first,
        {
          value: { layer },
          frame,
        },
      ] = oldest;
      if (this.burst && frame >= this.frame - 1) break;
      this.entries.delete(first);
      const remaining = this.owners.get(layer)! - 1;
      if (remaining) this.owners.set(layer, remaining);
      else {
        this.owners.delete(layer);
        this.pixels -= layer.width * layer.height;
        if ('close' in layer) layer.close();
      }
    }
  }

  // Reclaim cold entries first. Grow past the ordinary budgets only if
  // doing so keeps recent artwork alive. Never evict a hot set in a loop.
  private cost(layer: PreparedLayer | number) {
    return typeof layer === 'number'
      ? layer
      : this.owners.has(layer)
        ? 0
        : layer.width * layer.height;
  }

  reserve(layer: PreparedLayer | number) {
    this.trim(1, this.cost(layer));
    // Trimming may have released the final reference to this page.
    const pixels = this.cost(layer);
    return (
      this.entries.size < (this.burst?.entries ?? this.maxEntries) &&
      this.pixels + pixels <= (this.burst?.pixels ?? this.maxPixels)
    );
  }

  // Insert only on a miss. Replacing a key would orphan its previous layer.
  set(key: string, value: T) {
    if (this.entries.has(key)) return false;
    const { layer } = value;
    if (!this.reserve(layer) || !layer.width || !layer.height) return false;
    this.pixels += this.cost(layer);
    this.owners.set(layer, (this.owners.get(layer) ?? 0) + 1);
    this.entries.set(key, { value, frame: this.frame });
    return true;
  }
}

type GL = WebGL2RenderingContext;
type Device = ReturnType<typeof initialise>;
let device: Device | undefined;
let scratch: OffscreenCanvas | undefined;
export const spriteLimit = 384;

function program(gl: GL, vertex: string, fragment: string) {
  const handle = gl.createProgram()!;
  function attach(type: number, source: string) {
    const shader = gl.createShader(type)!;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(handle, shader);
    gl.deleteShader(shader);
  }
  attach(gl.VERTEX_SHADER, vertex);
  attach(gl.FRAGMENT_SHADER, fragment);
  gl.linkProgram(handle);
  if (!gl.getProgramParameter(handle, gl.LINK_STATUS)) throw Error('Cannot link replay shader');
  return { handle, uniform: (name: string) => gl.getUniformLocation(handle, name) };
}

function initialise(gl: GL, canvas: OffscreenCanvas) {
  const sprite = program(gl, spriteVertex, spriteFragment);
  const track = program(gl, trackVertex, trackFragment);
  gl.disable(gl.DITHER);
  gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
  // Worker ImageBitmaps ignore UNPACK_FLIP_Y_WEBGL. Upload all sprites
  // top-down and flip the active rows in the shader for both hosts.
  gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
  gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA8, spriteLimit, spriteLimit);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 4, gl.FLOAT, false, 0, 0);
  gl.vertexAttribDivisor(0, 1);
  if (gl.getError() !== gl.NO_ERROR) throw Error('Cannot allocate replay effects');
  return {
    gl,
    canvas,
    sprite: sprite.handle,
    tint: sprite.uniform('tint'),
    spriteHeight: sprite.uniform('spriteHeight'),
    track: track.handle,
    extent: track.uniform('extent'),
    radius: track.uniform('radius'),
    pixel: track.uniform('pixel'),
    border: track.uniform('border'),
    bands: track.uniform('bands[0]'),
    argonOpacity: track.uniform('argonOpacity'),
  };
}

function lost() {
  device = undefined;
  status = 'lost';
  generation++;
}

function acquire() {
  if (status !== 'idle') return device;
  if (!scratch) {
    if (
      typeof OffscreenCanvas === 'undefined' ||
      !OffscreenCanvas.prototype.transferToImageBitmap
    ) {
      status = 'unavailable';
      return;
    }
    scratch = new OffscreenCanvas(1, 1);
    scratch.addEventListener('webglcontextlost', (event) => {
      event.preventDefault();
      lost();
    });
    scratch.addEventListener('webglcontextrestored', () => {
      status = 'idle';
      generation++;
    });
  }
  const gl = scratch.getContext('webgl2', {
    alpha: true,
    premultipliedAlpha: true,
    antialias: false,
    depth: true,
    failIfMajorPerformanceCaveat: true,
  });
  if (!gl) {
    status = 'unavailable';
    return;
  }
  const info = gl.getExtension('WEBGL_debug_renderer_info');
  const renderer: string = gl.getParameter(info?.UNMASKED_RENDERER_WEBGL ?? gl.RENDERER);
  if (/swiftshader|llvmpipe|softpipe|software|basic render driver|\bwarp\b/i.test(renderer)) {
    status = 'software';
    return;
  }
  device = initialise(gl, scratch);
  status = 'webgl2';
  return device;
}

// Transfer out of WebGL before using the layer in Canvas 2D. Callers can
// copy this bitmap once for repeated draws without reading the pixels in JS.
function prepare(
  width: number,
  height: number,
  effect: 'tints' | 'lights' | 'tracks',
  draw: (device: Device) => void,
  scratchSize?: number,
) {
  if (preference === 'canvas' || preference === 'webgpu' || preference === 'shared-gl') return;
  counts.fallbacks++;
  try {
    const active = acquire();
    if (!active) return;
    const { gl, canvas } = active;
    // A resize can synchronously drain the GPU queue. Keep the scratch
    // surface stable while baking a run of differently sized tracks.
    if (canvas.width !== (scratchSize ?? width)) canvas.width = scratchSize ?? width;
    if (canvas.height !== (scratchSize ?? height)) canvas.height = scratchSize ?? height;
    gl.viewport(0, canvas.height - height, width, height);
    draw(active);
    if (gl.isContextLost()) {
      lost();
      return;
    }
    const bitmap = canvas.transferToImageBitmap();
    counts[effect]++;
    counts.fallbacks--;
    return bitmap;
  } catch {
    // A failing driver or blocked context must not interrupt the clock.
    if (!device) status = 'unavailable';
  }
}

function rgb(value: number) {
  return [(value >>> 16) / 255, ((value >>> 8) & 255) / 255, (value & 255) / 255];
}

export function gpuSprite(
  image: HTMLImageElement,
  width: number,
  height: number,
  tint: number | null,
) {
  return prepare(
    width,
    height,
    tint === null ? 'lights' : 'tints',
    ({ gl, sprite, spriteHeight, tint: location }) => {
      gl.disable(gl.DEPTH_TEST);
      gl.useProgram(sprite);
      gl.uniform1i(spriteHeight, height);
      gl.uniform3fv(location, tint === null ? [-1, 0, 0] : rgb(tint));
      // Downsample oversized art once, using the same filter as the Canvas path.
      let source: TexImageSource = image;
      if (image.naturalWidth !== width || image.naturalHeight !== height) {
        source = new OffscreenCanvas(width, height);
        source.getContext('2d')!.drawImage(image, 0, 0, width, height);
      }
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, gl.RGBA, gl.UNSIGNED_BYTE, source);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
  );
}

const hex = /^#[\da-f]{6}$/i;
export function gpuTrack(track: {
  points: readonly (readonly [number, number])[];
  x: number;
  y: number;
  left: number;
  top: number;
  width: number;
  height: number;
  pixelWidth: number;
  pixelHeight: number;
  radius: number;
  border: string;
  bands: string[];
  argonOpacity: number;
  scratchSize?: number;
}) {
  const {
    points,
    left,
    top,
    width,
    height,
    pixelWidth,
    pixelHeight,
    radius,
    border,
    bands,
    argonOpacity,
  } = track;
  // Avoid excessive overdraw on pathological paths. The Canvas path also
  // handles translucent custom borders and degenerate tracks.
  if (
    !points.length ||
    points.length > 512 ||
    !hex.test(border) ||
    !bands.every((c) => hex.test(c))
  ) {
    if (preference === 'auto') counts.fallbacks++;
    return;
  }
  return prepare(
    pixelWidth,
    pixelHeight,
    'tracks',
    (active) => {
      const { gl } = active;
      let { x, y } = track;
      const segments = new Float32Array(4 * points.length);
      for (let i = 0; i < points.length; i++) {
        const [a, b] = points[i]!;
        segments[4 * i] = x - left;
        segments[4 * i + 1] = y - top;
        segments[4 * i + 2] = a - left;
        segments[4 * i + 3] = b - top;
        x = a;
        y = b;
      }
      gl.bufferData(gl.ARRAY_BUFFER, segments, gl.STREAM_DRAW);
      gl.enable(gl.DEPTH_TEST);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      gl.useProgram(active.track);
      gl.uniform2f(active.extent, width, height);
      gl.uniform1f(active.radius, radius);
      gl.uniform1f(active.pixel, Math.max(width / pixelWidth, height / pixelHeight));
      gl.uniform1f(active.argonOpacity, argonOpacity);
      gl.uniform3fv(active.border, rgb(Number.parseInt(border.slice(1), 16)));
      gl.uniform3fv(
        active.bands,
        bands.flatMap((c) => rgb(Number.parseInt(c.slice(1), 16))),
      );
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, points.length);
    },
    track.scratchSize,
  );
}
