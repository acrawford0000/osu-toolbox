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
  'Use a static SVG with simple shapes and solid colors. Remove styles, links, effects and embedded media.';

function number(value: string) {
  const n = Number(value);
  if (!numeric.test(value) || !Number.isFinite(n) || Math.abs(n) > 100_000)
    throw Error(unsupported);
  return n;
}

function color(value: string) {
  if (
    /^(?:#[0-9a-f]{3,8}|[a-z]{1,24})$/i.test(value) &&
    (value === 'none' || CSS.supports('color', value))
  )
    return value;
  const match = /^(rgba?)\(([^()]+)\)$/i.exec(value);
  if (!match) throw Error(unsupported);
  const parts = match[2]!.split(',').map((part) => part.trim());
  if (parts.length !== (match[1]!.toLowerCase() === 'rgba' ? 4 : 3)) throw Error(unsupported);
  const channels = parts.slice(0, 3);
  if (!channels.every((part) => /^\d{1,3}$/.test(part) && Number(part) <= 255))
    throw Error(unsupported);
  const alpha = number(parts[3] ?? '1');
  if (alpha < 0 || alpha > 1) throw Error(unsupported);
  return 'rgba(' + [...channels.map(Number), alpha].join(',') + ')';
}

function coefficients(matrix: DOMMatrixReadOnly) {
  const { a, b, c, d, e, f } = matrix;
  const values = [a, b, c, d, e, f];
  if (
    values.some((v, i) => !Number.isFinite(v) || Math.abs(v) > (i < 4 ? 4096 : 1_000_000)) ||
    Math.abs(a * d - b * c) < 1e-9
  )
    throw Error('Simplify extreme or collapsed transforms in this SVG.');
  return values;
}

// Parse numeric SVG transform lists ourselves. Only a canonical 2D matrix reaches the decoder.
function transform(value: string, parent: DOMMatrixReadOnly) {
  if (!value || value.length > 512) throw Error(unsupported);
  let local = new DOMMatrix();
  let combined = parent;
  for (let i = 0; value; i++) {
    const call = /^(translate|scale|rotate|matrix)\s*\(([^()]+)\)/.exec(value);
    if (!call || i >= 16) throw Error(unsupported);
    const args = call[2]!
      .trim()
      .split(/\s*,\s*|\s+/)
      .map(number);
    const [x, y = 0, z = 0] = args;
    if (call[1] === 'translate' && args.length <= 2) local = local.translate(x, y);
    else if (call[1] === 'scale' && args.length <= 2) local = local.scale(x, args[1] ?? x);
    else if (call[1] === 'rotate' && (args.length === 1 || args.length === 3))
      local = local.translate(y, z).rotate(x).translate(-y, -z);
    else if (call[1] === 'matrix' && args.length === 6) local = local.multiply(new DOMMatrix(args));
    else throw Error(unsupported);
    coefficients(local);
    combined = parent.multiply(local);
    coefficients(combined);
    value = value.slice(call[0].length);
    if (value) {
      const separator = /^(?:\s*,\s*|\s+)/.exec(value);
      if (!separator || separator[0].length === value.length) throw Error(unsupported);
      value = value.slice(separator[0].length);
    }
  }
  return { combined, text: 'matrix(' + coefficients(local).join(' ') + ')' };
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
  function copy(input: Element, target: Element, depth: number, parent: DOMMatrixReadOnly) {
    let combined = parent;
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
      if (key === 'transform' && depth > 0) {
        const result = transform(value, parent);
        combined = result.combined;
        target.setAttribute(key, result.text);
        continue;
      }
      if (!paint.has(key) && !allowed.includes(key)) throw Error(unsupported);
      if (input === root && allowed.includes(key)) continue;
      if (key === 'fill' || key === 'stroke') {
        target.setAttribute(key, color(value));
        continue;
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
      copy(node, child, depth + 1, combined);
      target.appendChild(child);
    }
  }
  const scale = view ? Math.min(width / view[2]!, height / view[3]!) : 1;
  // Account for magnification when checking nested transforms. A large viewBox can
  // shrink ordinary artwork to a single pixel without collapsing its geometry.
  const viewport = new DOMMatrix().scale(Math.max(1, scale));
  coefficients(viewport);
  copy(root, svg, 0, viewport);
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
