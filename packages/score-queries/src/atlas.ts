import {
  continents,
  linkTags,
  orderByPopulation,
  type Region,
  type Block,
} from './beatmap-regions.ts';
import type { ScoreMapData } from './atlas-types.ts';
import type { Score } from './model.ts';
import { tagLabel, type PatternIndex } from './patterns.ts';

const modes = ['osu!standard', 'osu!taiko', 'osu!catch', 'osu!mania'];
const width = 1100,
  height = 620,
  cols = width / 2,
  rows = height / 2;

// Score Map only. A fixed coastline keeps the silhouette recognizable between libraries. The
// interior has no preset categories or example points. Its area is divided
// according to the number of points in this library, then subdivided by map.
const islands = [
  [341, 202, 91, 85],
  [415, 116, 74, 77],
  [510, 116, 92, 71],
  [581, 67, 72, 42],
  [308, 106, 52, 41],
  [267, 225, 60, 59],
  [461, 223, 110, 110],
  [577, 194, 82, 72],
  [700, 135, 84, 76],
  [722, 68, 45, 43],
  [811, 131, 60, 67],
  [623, 278, 116, 118],
  [764, 246, 83, 75],
  [705, 362, 84, 96],
  [532, 358, 115, 80],
  [410, 343, 83, 82],
  [326, 302, 82, 73],
  [282, 380, 59, 58],
  [396, 445, 70, 59],
  [499, 473, 82, 83],
  [580, 438, 66, 70],
  [552, 553, 56, 49],
  [643, 498, 48, 48],
  [511, 294, 54, 42],
  [854, 204, 54, 51],
  [891, 281, 105, 82],
  [983, 232, 64, 56],
  [985, 325, 82, 70],
  [830, 358, 90, 82],
  [923, 395, 69, 73],
  [786, 440, 59, 61],
  [832, 501, 70, 54],
  [947, 490, 51, 38],
  [1027, 430, 37, 28],
  [227, 419, 74, 77],
  [122, 404, 60, 53],
  [158, 494, 82, 69],
  [249, 517, 72, 54],
  [309, 488, 45, 47],
  [107, 550, 49, 34],
  [329, 554, 35, 30],
  [66, 475, 28, 29],
  [126, 229, 83, 61],
  [167, 163, 42, 47],
  [135, 302, 53, 46],
  [69, 275, 39, 41],
  [223, 103, 28, 25],
  [119, 117, 23, 20],
  [895, 105, 24, 23],
  [973, 135, 39, 28],
  [642, 34, 25, 22],
  [744, 561, 38, 28],
  [654, 578, 20, 18],
  [736, 511, 20, 21],
  [69, 341, 16, 15],
] as const;
const X = (cell: number) => (cell % cols) * 2 + 1;
const Y = (cell: number) => Math.floor(cell / cols) * 2 + 1;

function random(seed: number) {
  return () => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) / 4294967296;
}

// Hilbert order preserves locality when successive attempts occupy adjacent
// cells. It also avoids the long return jumps of a row-major traversal.
function hilbert(x: number, y: number) {
  let key = 0;
  for (let size = 512; size; size >>= 1) {
    const u = +!!(x & size),
      v = +!!(y & size);
    key += size * size * ((3 * u) ^ v);
    if (!v) {
      if (u) {
        x = size - 1 - x;
        y = size - 1 - y;
      }
      [x, y] = [y, x];
    }
  }
  return key;
}

function insideScoreMap(a: number, b: number) {
  for (const [cx, cy, w, h] of islands) {
    if (Math.abs(a - cx) < w && ((a - cx) / w) ** 2 + ((b - cy) / h) ** 2 < 1) return true;
  }
  return false;
}

function coastline(blocks?: Block[]) {
  const shores = blocks ? continents(blocks, width, height) : undefined;
  const plots = shores?.map(() => [] as number[]);
  const next = random(4210773);
  const table = Float32Array.from({ length: 65536 }, () => next() * 2 - 1);
  const smooth = (t: number) => t * t * (3 - 2 * t);
  function noise(x: number, y: number, k: number) {
    x = x / k + 74;
    y = y / k + 67;
    const i = Math.floor(x),
      j = Math.floor(y),
      a = smooth(x - i),
      b = smooth(y - j),
      n = (j * 256 + i) % 64512;
    return (
      (table[n]! * (1 - a) + table[n + 1]! * a) * (1 - b) +
      (table[n + 256]! * (1 - a) + table[n + 257]! * a) * b
    );
  }
  const warp = (x: number, y: number) =>
    noise(x, y, 70) * 28 +
    noise(x, y, 29) * 14 +
    noise(x, y, 11) * 6 +
    noise(x, y, 4) * 3 +
    noise(x, y, 2) * 1.6;
  const u = new Float32Array(rows * cols),
    v = new Float32Array(rows * cols),
    order = new Uint32Array(rows * cols);
  const cells: number[] = [];
  for (let cell = 0; cell < rows * cols; cell++) {
    const x = X(cell),
      y = Y(cell),
      a = x + warp(x, y),
      b = y + warp(1000 - y, x);
    if (shores && plots) {
      let zone = 0;
      while (zone < shores.length && !shores[zone]!.contains(a, b)) zone++;
      if (zone === shores.length) continue;
      plots[zone]!.push(cell);
    } else if (!insideScoreMap(a, b)) continue;
    u[cell] = a;
    v[cell] = b;
    order[cell] = hilbert(x >> 1, y >> 1);
    cells.push(cell);
  }
  const points = Uint32Array.from(cells);
  return { cells: points, plots, u, v, order, coast: contour(points, new Uint8Array(rows * cols)) };
}
type Terrain = ReturnType<typeof coastline>;
let scoreLand: Terrain | undefined;

type Zone = { weight: number };
function divide<T extends Zone>(
  land: Terrain,
  cells: Uint32Array,
  zones: T[],
  visit: (zone: T, cells: Uint32Array) => void,
) {
  if (zones.length === 1) {
    visit(zones[0]!, cells);
    return;
  }
  const total = zones.reduce((sum, z) => sum + z.weight, 0);
  let pivot = 1,
    weight = zones[0]!.weight;
  while (pivot < zones.length - 1 && weight * 2 + zones[pivot]!.weight < total)
    weight += zones[pivot++]!.weight;
  let left = width,
    top = height,
    right = 0,
    bottom = 0;
  for (const p of cells) {
    const x = X(p),
      y = Y(p);
    if (x < left) left = x;
    if (x > right) right = x;
    if (y < top) top = y;
    if (y > bottom) bottom = y;
  }
  const axis = right - left > bottom - top ? land.u : land.v;
  const count = Math.max(
    pivot,
    Math.min(cells.length - zones.length + pivot, Math.round((cells.length * weight) / total)),
  );
  // Linear expected time selection. Total work follows the depth of the
  // region tree, not plays × plays. Keep one cell even for a lone outlier.
  let lo = 0,
    hi = cells.length - 1;
  while (lo < hi) {
    const middle = axis[cells[(lo + hi) >>> 1]!]!;
    let i = lo,
      j = hi;
    while (i <= j) {
      while (axis[cells[i]!]! < middle) i++;
      while (axis[cells[j]!]! > middle) j--;
      if (i <= j) {
        const temp = cells[i]!;
        cells[i++] = cells[j]!;
        cells[j--] = temp;
      }
    }
    if (count <= j) hi = j;
    else if (count >= i) lo = i;
    else break;
  }
  divide(land, cells.subarray(0, count), zones.slice(0, pivot), visit);
  divide(land, cells.subarray(count), zones.slice(pivot), visit);
}

// Trace just exposed edges. Join successive edge midpoints so shorelines
// have diagonal segments and the same boundary on either side of a split.
function contour(cells: Uint32Array, owned: Uint8Array) {
  const stride = cols + 1;
  const edges = new Map<number, number[]>();
  function add(a: number, b: number) {
    const existing = edges.get(a);
    if (existing) existing.push(b);
    else edges.set(a, [b]);
  }
  for (const p of cells) owned[p] = 1;
  for (const p of cells) {
    const a = p + Math.floor(p / cols),
      b = a + 1,
      c = b + stride,
      d = a + stride;
    if (!owned[p - cols]) add(a, b);
    if (p % cols === cols - 1 || !owned[p + 1]) add(b, c);
    if (!owned[p + cols]) add(c, d);
    if (p % cols === 0 || !owned[p - 1]) add(d, a);
  }
  for (const p of cells) owned[p] = 0;
  let path = '';
  for (const start of edges.keys()) {
    while (edges.get(start)?.length) {
      let p = start;
      // Round adjoining corners with the same control point on each side.
      const first = edges.get(start)!.at(-1)!;
      const midpoint = (p: number, q: number) =>
        (p % stride) + (q % stride) + ' ' + (Math.floor(p / stride) + Math.floor(q / stride));
      path += 'M' + midpoint(start, first) + 'Q';
      do {
        const q = edges.get(p)!.pop()!;
        const after = q === start ? first : edges.get(q)!.at(-1)!;
        path +=
          (q % stride) * 2 + ' ' + Math.floor(q / stride) * 2 + ' ' + midpoint(q, after) + ' ';
        p = q;
      } while (p !== start);
      path += 'Z';
    }
  }
  return path;
}
function regionIndex() {
  // Look up the original tag in its mode, avoiding a composite string per point.
  const byMode = new Map<string, Map<string, Region>>();
  const groups: Region[] = [];
  function add(index: number, mode: string, tag: string) {
    let regions = byMode.get(mode);
    if (!regions) {
      regions = new Map();
      byMode.set(mode, regions);
    }
    let region = regions.get(tag);
    if (!region) {
      region = { mode, tag, indices: [], weight: 0 };
      regions.set(tag, region);
      groups.push(region);
    }
    region.indices.push(index);
    region.weight++;
    return region;
  }
  return { groups, add };
}

function compare(a: string, b: string) {
  return a === b ? 0 : a < b ? -1 : 1;
}

export function buildAtlas(
  scores: readonly Score[],
  patterns: PatternIndex | undefined,
  estimated: boolean,
): ScoreMapData {
  const { groups, add } = regionIndex();
  const tags = new Set<string>();
  scores.forEach((score, index) => {
    const entry = patterns?.get(score);
    const visible = entry && (estimated || entry.source === 'community') ? entry.tags : [];
    for (const tag of visible) tags.add(tag);
    add(index, modes[score.mode] ?? 'Other', visible[0] ?? '');
  });
  return layout(scores.length, groups, tags, {
    ids: scores.map((s) => s.id),
    hashes: scores.map((s) => s.mapHash.toLowerCase() || s.id),
    labelAt(index) {
      const score = scores[index]!;
      const label = score.title || score.titleRomanized || score.difficulty;
      const landmark: ScoreMapData['landmarks'][number] = { index, label };
      if (score.titleReading) landmark.titleReading = score.titleReading;
      if (score.titleRomanized) landmark.titleRomanized = score.titleRomanized;
      return landmark;
    },
  });
}

/** One point per revision, already in catalog order. Identities stay in the caller's buffer. */
export function buildBeatmapAtlas(
  size: number,
  modeAt: (index: number) => number,
  tagsAt: (index: number) => readonly string[],
): ScoreMapData {
  const { groups, add } = regionIndex();
  const tags = new Set<string>();
  for (let i = 0; i < size; i++) {
    const labels = tagsAt(i);
    for (const tag of labels) tags.add(tag);
    const group = add(i, modes[modeAt(i)] ?? 'Unknown', labels[0] ?? '');
    linkTags(group, labels);
  }
  return layout(size, groups, tags);
}

function layout(
  size: number,
  groups: Region[],
  tags: Set<string>,
  attempts?: {
    ids: string[];
    hashes: string[];
    labelAt: (index: number) => ScoreMapData['landmarks'][number];
  },
): ScoreMapData {
  if (attempts) {
    const modeOrder = [modes[2], modes[1], modes[0], modes[3]];
    groups.sort(
      (a, b) => modeOrder.indexOf(a.mode) - modeOrder.indexOf(b.mode) || compare(a.tag, b.tag),
    );
  } else {
    groups.sort((a, b) => compare(a.mode, b.mode));
  }
  const result: ScoreMapData = {
    ids: attempts?.ids ?? [],
    width,
    height,
    tags: [...tags].sort(),
    x: new Float32Array(size),
    y: new Float32Array(size),
    group: new Uint16Array(size),
    tone: new Uint8Array(size),
    regions: [],
    districts: [],
    landmarks: [],
  };
  if (!size) return result;
  const owned = new Uint8Array(rows * cols);
  const next = random(5231);
  const hashes = attempts?.hashes;
  // Avoid splitting a mode solely because it straddles a median weight.
  const blocks: Block[] = [];
  for (const group of groups) {
    const last = blocks.at(-1);
    if (last?.members[0]?.mode === group.mode) {
      last.members.push(group);
      last.weight += group.weight;
    } else blocks.push({ members: [group], weight: group.weight });
  }
  if (!attempts) orderByPopulation(blocks);
  const land = attempts ? (scoreLand ??= coastline()) : coastline(blocks);
  const { cells, order } = land;
  result.coast = land.coast;
  const populate = (block: Block, area: Uint32Array) =>
    divide(land, area, block.members, (group, part) => {
      const region = result.regions.length;
      const { indices, mode, weight: count, tag } = group;
      if (hashes)
        indices.sort(
          (a, b) => compare(hashes[a]!, hashes[b]!) || compare(result.ids[a]!, result.ids[b]!),
        );
      let sx = 0,
        sy = 0,
        left = width,
        top = height,
        right = 0,
        bottom = 0;
      for (const cell of part) {
        const x = X(cell),
          y = Y(cell);
        sx += x;
        sy += y;
        left = Math.min(left, x);
        top = Math.min(top, y);
        right = Math.max(right, x);
        bottom = Math.max(bottom, y);
      }
      sx /= part.length;
      sy /= part.length;
      let center = part[0]!,
        dist = Infinity;
      for (const cell of part) {
        const d = (X(cell) - sx) ** 2 + (Y(cell) - sy) ** 2;
        if (d < dist) {
          dist = d;
          center = cell;
        }
      }
      result.regions.push({
        mode,
        label: tag ? tagLabel(tag) : 'Untagged',
        count,
        x: X(center),
        y: Y(center),
        width: right - left + 2,
        height: bottom - top + 2,
      });
      const zones = [];
      // Adjacent districts of large regions use different ink. Split between
      // revisions only, so even a very frequent retry spans just one district.
      const target = Math.max(1, Math.ceil(size / 32));
      for (let i = 0; i < count;) {
        let end = Math.min(count, i + target);
        while (hashes && end < count && hashes[indices[end - 1]!] === hashes[indices[end]!]) end++;
        zones.push({ start: i, weight: end - i });
        i = end;
      }
      divide(land, part, zones, ({ start, weight }, local) => {
        const tone = (result.districts.length * 5 + 1) % 8;
        result.districts.push({ path: contour(local, owned), tone, region });
        local.sort((a, b) => order[a]! - order[b]!);
        // Stratify over the available footprint. If the library is larger
        // than the grid, subdivide each occupied cell into distinct slots.
        let revisionX = 0,
          revisionY = 0;
        for (let i = 0; i < weight;) {
          const at = Math.floor(((i + 0.5) * local.length) / weight);
          const cell = local[at]!;
          let end = i + 1;
          while (end < weight && Math.floor(((end + 0.5) * local.length) / weight) === at) end++;
          const side = Math.ceil(Math.sqrt(end - i));
          for (let k = i; k < end; k++) {
            const index = indices[start + k]!;
            const col = (k - i) % side,
              row = Math.floor((k - i) / side);
            // Shift a revision together. Independent full-cell jitter could
            // put consecutive attempts almost exactly on top of each other.
            const first = !hashes || k === 0 || hashes[indices[start + k - 1]!] !== hashes[index];
            if (first) {
              revisionX = next() * 0.7 + 0.07;
              revisionY = next() * 0.7 + 0.07;
            }
            result.x[index] = X(cell) - 1 + ((col + revisionX + next() * 0.16) * 2) / side;
            result.y[index] = Y(cell) - 1 + ((row + revisionY + next() * 0.16) * 2) / side;
            result.group[index] = region;
            result.tone[index] = tone;
            if (first && attempts) result.landmarks.push(attempts.labelAt(index));
          }
          i = end;
        }
      });
    });
  if (land.plots) {
    land.plots.forEach((plot, i) => populate(blocks[i]!, Uint32Array.from(plot)));
  } else {
    divide(land, cells.slice(), blocks, populate);
  }
  return result;
}
