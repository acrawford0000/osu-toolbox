import { maxSkinBytes } from './skin-limits';
import type { Files } from './desktop';

export type Size = { width: number; height: number };
export type Bitmap = { width: number; height: number; pixels: Uint8ClampedArray };

const memberLimit = 16 * 1024 * 1024;
const pixelLimit = 8_388_608;
const dimensionLimit = 4096;
const base64Chunk = 24_576;
const extensions: Record<string, string> = {
  png: 'image/png',
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  webp: 'image/webp',
};

export function decodedSize(content: string) {
  return (
    Math.floor((content.length * 3) / 4) -
    (content.endsWith('==') ? 2 : content.endsWith('=') ? 1 : 0)
  );
}

export function checkSize(width: number, height: number) {
  if (
    !Number.isSafeInteger(width) ||
    !Number.isSafeInteger(height) ||
    width < 1 ||
    height < 1 ||
    width > dimensionLimit ||
    height > dimensionLimit ||
    width * height > pixelLimit
  )
    throw Error('Artwork must fit within 4096 pixels per side and 8 megapixels.');
}

export function checkFiles(files: Files) {
  let bytes = 0;
  let count = 0;
  for (const content of Object.values(files)) {
    const size = decodedSize(content);
    if (++count > 4096 || size > memberLimit || (bytes += size) > maxSkinBytes)
      throw Error('The resulting skin exceeds the file count or export size limits.');
  }
}

function typeOf(name: string) {
  const extension = name.split('.').at(-1)?.toLowerCase() ?? '';
  return Object.hasOwn(extensions, extension) ? extensions[extension] : undefined;
}

function webp(data: DataView, length: number): Size | undefined {
  if (length < 30 || data.getUint32(0) !== 0x52494646 || data.getUint32(8) !== 0x57454250) return;
  const chunk = data.getUint32(12);
  if (chunk === 0x56503858) {
    const uint24 = (i: number) => data.getUint16(i, true) | (data.getUint8(i + 2) << 16);
    return { width: uint24(24) + 1, height: uint24(27) + 1 };
  }
  if (chunk === 0x5650384c && data.getUint8(20) === 0x2f) {
    const bits = data.getUint32(21, true);
    return { width: (bits & 0x3fff) + 1, height: ((bits >>> 14) & 0x3fff) + 1 };
  }
  if (chunk === 0x56503820 && (data.getUint32(22) & 0x00ffffff) === 0x009d012a) {
    return { width: data.getUint16(26, true) & 0x3fff, height: data.getUint16(28, true) & 0x3fff };
  }
}
const jpegFrames = new Set([
  0xc0, 0xc1, 0xc2, 0xc3, 0xc5, 0xc6, 0xc7, 0xc9, 0xca, 0xcb, 0xcd, 0xce, 0xcf,
]);
function jpeg(data: DataView, length: number): Size | undefined {
  if (length < 12 || data.getUint16(0) !== 0xffd8) return;
  for (let i = 2; i + 8 < length;) {
    if (data.getUint8(i++) !== 0xff) return;
    while (i < length && data.getUint8(i) === 0xff) i++;
    if (i + 7 >= length) return;
    const marker = data.getUint8(i++);
    if (marker === 0xda || marker === 0xd9) return;
    const size = data.getUint16(i);
    if (size < 2) return;
    if (jpegFrames.has(marker))
      return { width: data.getUint16(i + 5), height: data.getUint16(i + 3) };
    i += size;
  }
}

/** Validate encoded bounds before asking the browser to decode an image. */
export function artworkSize(name: string, content: string): Size {
  const mime = typeOf(name);
  if (!mime || decodedSize(content) > memberLimit)
    throw Error('Choose a PNG, JPEG or WebP image within the skin file limit.');
  const raw = atob(content.slice(0, mime === 'image/jpeg' ? 512 * 1024 : 40));
  const bytes = Uint8Array.from(raw, (character) => character.charCodeAt(0));
  const data = new DataView(bytes.buffer);
  let size: Size | undefined;
  if (
    mime === 'image/png' &&
    bytes.length >= 24 &&
    data.getUint32(0) === 0x89504e47 &&
    data.getUint32(4) === 0x0d0a1a0a &&
    data.getUint32(12) === 0x49484452
  )
    size = { width: data.getUint32(16), height: data.getUint32(20) };
  else if (mime === 'image/jpeg') size = jpeg(data, bytes.length);
  else if (mime === 'image/webp') size = webp(data, bytes.length);
  if (!size) throw Error('Could not read the dimensions of ' + name + '.');
  checkSize(size.width, size.height);
  return size;
}

function decode(content: string) {
  const bytes = new Uint8Array(decodedSize(content));
  for (let offset = 0; offset < content.length; offset += base64Chunk) {
    const chunk = atob(content.slice(offset, offset + base64Chunk));
    const start = (offset * 3) / 4;
    for (let i = 0; i < chunk.length; i++) bytes[start + i] = chunk.charCodeAt(i);
  }
  return bytes;
}

export function drawing(width: number, height: number) {
  checkSize(width, height);
  // OffscreenCanvas is available on the Windows WebView. The DOM fallback
  // covers hosts with an older browser engine.
  const canvas =
    typeof OffscreenCanvas === 'undefined'
      ? Object.assign(document.createElement('canvas'), { width, height })
      : new OffscreenCanvas(width, height);
  const ctx = canvas.getContext('2d', { willReadFrequently: true });
  if (!ctx || !('drawImage' in ctx)) throw Error('2D image processing is unavailable.');
  return { canvas, ctx };
}

export async function decodeArtwork(name: string, content: string): Promise<ImageBitmap> {
  artworkSize(name, content);
  const data = decode(content);
  return createImageBitmap(new Blob([data], { type: typeOf(name) }), { imageOrientation: 'none' });
}

export async function encodePNG(canvas: HTMLCanvasElement | OffscreenCanvas): Promise<string> {
  const image =
    'convertToBlob' in canvas
      ? await canvas.convertToBlob({ type: 'image/png' })
      : await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/png'));
  if (!image || image.size > memberLimit)
    throw Error('The generated PNG exceeds the editable file limit.');
  const bytes = new Uint8Array(await image.arrayBuffer());
  const chunks: string[] = [];
  for (let start = 0; start < bytes.length; start += 8192)
    chunks.push(String.fromCharCode(...bytes.subarray(start, start + 8192)));
  return btoa(chunks.join(''));
}

export async function resizePNG(name: string, content: string, size: Size) {
  const { width, height } = size;
  const { canvas, ctx } = drawing(width, height);
  const bitmap = await decodeArtwork(name, content);
  try {
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = 'high';
    ctx.drawImage(bitmap, 0, 0, width, height);
    return await encodePNG(canvas);
  } finally {
    bitmap.close();
  }
}

export async function pixels(name: string, content: string, size: Size): Promise<Bitmap> {
  const { width, height } = size;
  const { ctx } = drawing(width, height);
  const bitmap = await decodeArtwork(name, content);
  try {
    ctx.imageSmoothingQuality = 'high';
    ctx.drawImage(bitmap, 0, 0, width, height);
    return { width, height, pixels: ctx.getImageData(0, 0, width, height).data };
  } finally {
    bitmap.close();
  }
}

/** Match the native Studio preview contract. Only decoded pixels leave the webview. */
export async function viewerImage(name: string, content: string) {
  const frame = await pixels(name, content, artworkSize(name, content));
  const bytes = new Uint8Array(8 + frame.pixels.length);
  const header = new DataView(bytes.buffer);
  header.setUint32(0, frame.width, true);
  header.setUint32(4, frame.height, true);
  bytes.set(frame.pixels, 8);
  return bytes;
}

export function premultipliedBlend(a: Uint8ClampedArray, b: Uint8ClampedArray, fraction: number) {
  if (a.length !== b.length || a.length % 4 || !Number.isFinite(fraction))
    throw Error('The animation frames have incompatible pixel data.');
  const weight = Math.min(1, Math.max(0, fraction));
  const inverse = 1 - weight;
  const result = new Uint8ClampedArray(a.length);
  for (let i = 0; i < result.length; i += 4) {
    const left = a[i + 3]! * inverse;
    const right = b[i + 3]! * weight;
    const alpha = left + right;
    result[i + 3] = alpha;
    if (alpha > 0)
      for (let c = 0; c < 3; c++) result[i + c] = (a[i + c]! * left + b[i + c]! * right) / alpha;
  }
  return result;
}

export function canvasForPixels(data: Uint8ClampedArray, width: number, height: number) {
  const { canvas, ctx } = drawing(width, height);
  const pixels = ctx.createImageData(width, height);
  pixels.data.set(data);
  ctx.putImageData(pixels, 0, 0);
  return canvas;
}
