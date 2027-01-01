import type { Pair } from './match';
import { gradient } from './profiles';
import {
  allowsLayer,
  defaults,
  motions,
  names,
  scenes,
  typefaces,
  type Box,
  type Branding,
  type Gradient,
  type SceneName,
} from './studio';

const format = 'osu-toolbox.stream-layout';
const limit = 128 * 1024;
type Style = Pick<Branding, 'face' | 'bold' | 'motion' | 'colors' | 'gradients' | 'dim'>;
export type LayoutFile = {
  kind: SceneName;
  counts: Pair<number> | null;
  boxes: Record<string, Box>;
  style: Style;
};

function invalid(): never {
  throw Error('Invalid stream layout. Choose an unmodified Toolbox layout file.');
}

function object(value: unknown): asserts value is Record<string, unknown> {
  if (!value || typeof value !== 'object' || Array.isArray(value)) invalid();
}
function fields(
  value: unknown,
  required: string[],
  optional: string[] = [],
): asserts value is Record<string, unknown> {
  object(value);
  if (
    required.some((k) => !Object.hasOwn(value, k)) ||
    Object.keys(value).some((k) => !required.includes(k) && !optional.includes(k))
  )
    invalid();
}
function unit(v: unknown): v is number {
  return typeof v === 'number' && Number.isFinite(v) && v >= 0 && v <= 1;
}
function pair(v: unknown): asserts v is [unknown, unknown] {
  if (!Array.isArray(v) || v.length !== 2) invalid();
}
function layer(v: unknown): Box {
  fields(v, ['x', 'y', 'width', 'height'], ['hidden', 'locked']);
  const { x, y, width, height, hidden = false, locked = false } = v;
  if (
    !unit(x) ||
    !unit(y) ||
    !unit(width) ||
    !unit(height) ||
    width < 0.05 ||
    height < 0.05 ||
    x + width > 1 + 1e-12 ||
    y + height > 1 + 1e-12 ||
    typeof hidden !== 'boolean' ||
    typeof locked !== 'boolean'
  )
    invalid();
  return { x, y, width, height, hidden, locked };
}
function validatedGradient(v: unknown): Gradient {
  fields(v, ['enabled', 'from', 'to', 'direction', 'opacity', 'animate']);
  return gradient(v as Gradient);
}
function appearance(v: unknown): Style {
  fields(v, ['face', 'bold', 'motion', 'dim', 'colors', 'gradients']);
  const { face, bold, motion, dim, colors, gradients } = v;
  pair(colors);
  pair(gradients);
  if (
    typeof face !== 'string' ||
    !Object.hasOwn(typefaces, face) ||
    typeof bold !== 'boolean' ||
    typeof motion !== 'string' ||
    !motions.includes(motion) ||
    !unit(dim)
  )
    invalid();
  function color(raw: unknown) {
    if (typeof raw !== 'string' || (raw !== '' && !/^#[0-9a-f]{6}$/i.test(raw))) invalid();
    return raw;
  }
  return {
    face,
    bold,
    motion,
    dim,
    colors: [color(colors[0]), color(colors[1])],
    gradients: [validatedGradient(gradients[0]), validatedGradient(gradients[1])],
  };
}
function slots(v: unknown, kind: SceneName): Pair<number> | null {
  if (kind !== 'Gameplay' && kind !== 'Lobby') {
    if (v !== null) invalid();
    return null;
  }
  pair(v);
  function count(n: unknown) {
    if (typeof n !== 'number' || !Number.isInteger(n) || n < 1 || n > 10_000) invalid();
    return n;
  }
  return [count(v[0]), count(v[1])];
}

// Validate external files separately from the more permissive on-device
// migrations. Reconstruct an allowlisted result before touching any scene.
function decode(source: unknown): LayoutFile {
  fields(source, ['format', 'version', 'kind', 'counts', 'boxes', 'style']);
  if (source.format !== format || source.version !== 1)
    throw Error('Unsupported layout format. Choose a Toolbox stream layout version 1 file.');
  const kind = source.kind as SceneName;
  if (kind !== 'Title' && !scenes.includes(kind)) invalid();
  const counts = slots(source.counts, kind);
  const raw = source.boxes;
  object(raw);
  for (const key of Object.keys(defaults(kind))) if (!Object.hasOwn(raw, key)) invalid();
  const boxes: Record<string, Box> = {};
  for (const [key, value] of Object.entries(raw)) {
    const slot = /^slot-([01])-(0|[1-9]\d{0,3})$/.exec(key);
    if (slot) {
      if (!counts || Number(slot[2]) >= counts[slot[1] === '0' ? 0 : 1]) invalid();
    } else if (!Object.hasOwn(names, key) || !allowsLayer(kind, key)) invalid();
    boxes[key] = layer(value);
  }
  return { kind, counts, boxes, style: appearance(source.style) };
}

// Export the active template, never the profile, feed, names, text, media or pool.
export function exportLayout(
  kind: SceneName,
  counts: Pair<number>,
  layers: Record<string, Box>,
  brand: Branding,
) {
  const { face, bold, motion, dim, colors, gradients } = brand;
  const players = kind === 'Gameplay' || kind === 'Lobby';
  const boxes = Object.fromEntries(
    Object.entries(layers).filter(([key]) => {
      const slot = /^slot-([01])-(\d+)$/.exec(key);
      return !slot || (players && Number(slot[2]) < counts[slot[1] === '0' ? 0 : 1]);
    }),
  );
  const data = decode({
    format,
    version: 1,
    kind,
    counts: players ? counts : null,
    boxes,
    style: { face, bold, motion, dim, colors, gradients },
  });
  const blob = new Blob([JSON.stringify({ format, version: 1, ...data }, null, 2)], {
    type: 'application/json',
  });
  if (blob.size > limit) throw Error('This layout exceeds the 128 KiB file limit.');
  return blob;
}

export async function readLayout(file: File) {
  if (!file.size || file.size > limit) throw Error('Choose a non-empty layout file up to 128 KiB.');
  let parsed: unknown;
  try {
    const text = new TextDecoder('utf-8', { fatal: true }).decode(await file.arrayBuffer());
    parsed = JSON.parse(text);
  } catch {
    throw Error('Could not read the layout. Choose a UTF-8 JSON file.');
  }
  return decode(parsed);
}
