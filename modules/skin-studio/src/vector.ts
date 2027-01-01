import { checkSize, drawing, encodePNG } from './artwork-pixels';
import { validPart } from './files';

const namespace = 'http://www.w3.org/2000/svg';
const shapes = new Map([
  ['svg', ['viewBox', 'width', 'height', 'version', 'xmlns']],
  ['g', []],
  ['path', ['d']],
  ['circle', ['cx', 'cy', 'r']],
  ['ellipse', ['cx', 'cy', 'rx', 'ry']],
  ['rect', ['x', 'y', 'width', 'height', 'rx', 'ry']],
  ['polygon', ['points']],
  ['polyline', ['points']],
  ['line', ['x1', 'x2', 'y1', 'y2']],
]);
const paint = new Set([
  'fill',
  'fill-rule',
  'opacity',
  'fill-opacity',
  'stroke',
  'stroke-width',
  'stroke-opacity',
  'stroke-linecap',
  'stroke-linejoin',
]);
const numeric = /^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i;
const unsupported =
  'Use a static SVG with simple shapes and solid colors. Remove styles, transforms, links, effects and embedded media.';

function number(value: string) {
  const n = Number(value);
  if (!numeric.test(value) || !Number.isFinite(n) || Math.abs(n) > 100_000)
    throw Error(unsupported);
  return n;
}

function dimension(value: string | null, fallback?: number) {
  const n = value === null ? fallback : number(value.trim().replace(/px$/, ''));
  if (!n || n < 0) throw Error('Supply a positive SVG width and height in pixels or a viewBox.');
  return Math.ceil(n);
}

// Rebuild a static shape tree. Never attach the input document or send the original
// bytes to the image decoder. In particular no URL attributes, CSS or entity definitions.
function sanitize(source: string) {
  const xml = source.trim().replace(/^<\?xml\s+[^?]*\?>/, '');
  if (/<[!?]|&/.test(xml)) throw Error(unsupported);
  const root = new DOMParser().parseFromString(xml, 'image/svg+xml').documentElement;
  if (root.localName !== 'svg' || root.namespaceURI !== namespace)
    throw Error('Choose a valid SVG with the standard SVG namespace.');
  const view = root
    .getAttribute('viewBox')
    ?.trim()
    .split(/[\s,]+/)
    .map(number);
  if (view && (view.length !== 4 || view[2]! <= 0 || view[3]! <= 0))
    throw Error('Choose an SVG with a valid viewBox.');
  const width = dimension(root.getAttribute('width'), view?.[2]);
  const height = dimension(root.getAttribute('height'), view?.[3]);
  checkSize(width, height);
  const output = document.implementation.createDocument(namespace, 'svg');
  const svg = output.documentElement;
  svg.setAttribute('width', String(width));
  svg.setAttribute('height', String(height));
  if (view) svg.setAttribute('viewBox', view.join(' '));
  let nodes = 0,
    coordinates = 0,
    drawables = 0;
  function copy(input: Element, target: Element, depth: number) {
    const name = input.localName;
    const allowed = shapes.get(name);
    if (
      !allowed ||
      input.namespaceURI !== namespace ||
      input.prefix ||
      (depth > 0 && name === 'svg')
    )
      throw Error(unsupported);
    if (++nodes > 512 || depth > 16)
      throw Error('Simplify the SVG to 512 elements and 16 nested groups or fewer.');
    if (name !== 'g' && name !== 'svg') drawables++;
    for (const attribute of Array.from(input.attributes)) {
      const key = attribute.name,
        value = attribute.value.trim();
      if (!paint.has(key) && !allowed.includes(key)) throw Error(unsupported);
      if (input === root && allowed.includes(key)) continue;
      if (key === 'fill' || key === 'stroke') {
        if (
          !/^(?:#[0-9a-f]{3,8}|[a-z]{1,24})$/i.test(value) ||
          (value !== 'none' && !CSS.supports('color', value))
        )
          throw Error(unsupported);
      } else if (key === 'd' || key === 'points') {
        if (
          !(key === 'd' ? /^[Mm][MmZzLlHhVvCcSsQqTtAa0-9Ee+.,\s-]+$/ : /^[0-9Ee+.,\s-]+$/).test(
            value,
          )
        )
          throw Error(unsupported);
        const values = value.match(/[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?/gi) ?? [];
        coordinates += values.length;
        if (coordinates > 8192 || value.length > 32768)
          throw Error('Simplify the paths in this SVG.');
        for (const token of values) number(token);
      } else if (key === 'stroke-linecap' || key === 'stroke-linejoin' || key === 'fill-rule') {
        if (!/^(butt|round|square|miter|bevel|nonzero|evenodd)$/.test(value))
          throw Error(unsupported);
      } else number(value);
      target.setAttribute(key, value);
    }
    for (const node of Array.from(input.childNodes)) {
      if (node.nodeType === Node.TEXT_NODE && !node.textContent?.trim()) continue;
      if (!(node instanceof Element) || (name !== 'g' && name !== 'svg')) throw Error(unsupported);
      const child = output.createElementNS(namespace, node.localName);
      copy(node, child, depth + 1);
      target.appendChild(child);
    }
  }
  copy(root, svg, 0);
  if (!drawables) throw Error('Choose an SVG that contains artwork.');
  return { width, height, svg: new XMLSerializer().serializeToString(svg) };
}

export async function convertVector(file: File) {
  if (!/\.svg$/i.test(file.name) || file.size > 128 * 1024)
    throw Error('Choose a UTF-8 SVG up to 128 KiB.');
  const name = file.name.replace(/\.svg$/i, '.png');
  if (!validPart(name) || name === '.png')
    throw Error('Rename this SVG to a short, valid filename.');
  const { width, height, svg } = sanitize(
    new TextDecoder('utf-8', { fatal: true }).decode(await file.arrayBuffer()),
  );
  const image = new Image();
  const url = URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml' }));
  try {
    image.src = url;
    await image.decode();
    const { canvas, ctx } = drawing(width, height);
    ctx.drawImage(image, 0, 0, width, height);
    // Invalid path data can decode successfully as an empty image. Read small
    // strips so the blank-image check never needs a second full-size buffer.
    for (let y = 0; y < height; y += 64) {
      const { data } = ctx.getImageData(0, y, width, Math.min(64, height - y));
      for (let i = 3; i < data.length; i += 4) {
        if (data[i]) return { name, width, height, png: await encodePNG(canvas) };
      }
    }
    throw Error('The SVG rendered no visible pixels. Check the paths, colors and viewBox.');
  } finally {
    URL.revokeObjectURL(url);
  }
}
