/** A mode has its own tag graph. A revision contributes weight once, even when
 * it links several tags. No pairwise comparisons between difficulties. */
export type Region = {
  mode: string;
  tag: string;
  indices: number[];
  weight: number;
  links?: Map<string, number>;
};
export type Block = { members: Region[]; weight: number };

export function linkTags(group: Region, tags: readonly string[]) {
  if (tags.length < 2) return;
  const links = (group.links ??= new Map());
  for (const tag of tags) {
    if (tag && tag !== group.tag) links.set(tag, (links.get(tag) ?? 0) + 1);
  }
}

const byWeight = (a: Region, b: Region) =>
  b.weight - a.weight || (a.tag < b.tag ? -1 : a.tag > b.tag ? 1 : 0);

// Walk the strongest shared-tag edges first. The weighted spatial cuts keep
// consecutive groups near one another. Untagged has no similarity edges.
function neighbors(groups: Region[]) {
  const byTag = new Map(groups.map((g) => [g.tag, g]));
  const edges = new Map<Region, Map<Region, number>>();
  for (const g of groups) edges.set(g, new Map());
  for (const g of groups) {
    g.links?.forEach((n, tag) => {
      const other = byTag.get(tag);
      if (!other) return;
      const strength = (n + (other.links?.get(g.tag) ?? 0)) / Math.sqrt(g.weight * other.weight);
      edges.get(g)!.set(other, strength);
      edges.get(other)!.set(g, strength);
    });
  }
  const sequence: Region[] = [];
  const seen = new Set<Region>();
  const stack = [...groups].sort(byWeight).reverse();
  while (stack.length) {
    const g = stack.pop()!;
    if (seen.has(g)) continue;
    seen.add(g);
    sequence.push(g);
    const links = edges.get(g)!;
    const next = [...links.keys()].filter((other) => !seen.has(other));
    next.sort((a, b) => links.get(b)! - links.get(a)! || byWeight(a, b));
    for (let i = next.length - 1; i >= 0; i--) stack.push(next[i]!);
  }
  // Give a large unknown population a central space, so tagged regions
  // still have room on both sides. Avoid breaking a strong pair at the cut.
  const blank = byTag.get('');
  if (blank && sequence.length > 2 && sequence[0] === blank) {
    sequence.shift();
    const total = sequence.reduce((sum, g) => sum + g.weight, 0);
    let split = 1,
      best = Infinity,
      weight = 0;
    for (let i = 1; i < sequence.length; i++) {
      const prev = sequence[i - 1]!;
      weight += prev.weight;
      const cost = Math.abs(weight / total - 0.5) + (edges.get(prev)!.get(sequence[i]!) ?? 0);
      if (cost < best) {
        split = i;
        best = cost;
      }
    }
    sequence.splice(split, 0, blank);
  }
  return sequence;
}

type Box = { x: number; y: number; w: number; h: number };
type Weighted = { weight: number };

// Partition the available space along the long axis. Avoid skinny strips for
// infrequent modes. Within each mode the split follows the observed tag mix.
function partition<T extends Weighted>(items: T[], box: Box, visit: (item: T, area: Box) => void) {
  if (items.length === 1) return visit(items[0]!, box);
  const total = items.reduce((n, i) => n + i.weight, 0);
  let pivot = 1,
    left = items[0]!.weight;
  while (pivot < items.length - 1 && 2 * left + items[pivot]!.weight < total)
    left += items[pivot++]!.weight;
  const { x, y, w, h } = box;
  if (w > h) {
    const cut = (w * left) / total;
    partition(items.slice(0, pivot), { x, y, w: cut, h }, visit);
    partition(items.slice(pivot), { x: x + cut, y, w: w - cut, h }, visit);
  } else {
    const cut = (h * left) / total;
    partition(items.slice(0, pivot), { x, y, w, h: cut }, visit);
    partition(items.slice(pivot), { x, y: y + cut, w, h: h - cut }, visit);
  }
}

// Bound rasterization work independently of the number of maps and rare
// tags. Merge small neighbors and break up very large regions into lobes.
function lobes(block: Block, size: number) {
  const target = size / 52;
  const zones: Weighted[] = [];
  let pending = 0;
  for (const group of block.members) {
    const parts = Math.ceil(group.weight / (1.6 * target));
    for (let i = 0; i < parts; i++) {
      pending += group.weight / parts;
      if (pending < 0.6 * target) continue;
      zones.push({ weight: pending });
      pending = 0;
    }
  }
  if (!zones.length) return [{ weight: block.weight }];
  zones.at(-1)!.weight += pending;
  return zones;
}

export function orderByPopulation(blocks: Block[]) {
  blocks.sort((a, b) => b.weight - a.weight || (a.members[0]!.mode < b.members[0]!.mode ? -1 : 1));
  for (const block of blocks) block.members = neighbors(block.members);
}

export function continents(blocks: Block[], width: number, height: number) {
  const size = blocks.reduce((n, b) => n + b.weight, 0);
  // Keep sparse modes large enough to label, even in a single-mode-heavy catalog.
  const plots = blocks.map((block) => ({ block, weight: Math.max(size * 0.043, block.weight) }));
  const shores: { contains: (x: number, y: number) => boolean }[] = [];
  partition(plots, { x: 0, y: 0, w: width, h: height }, ({ block }, area) => {
    const cx = area.x + area.w / 2,
      cy = area.y + area.h / 2;
    const w = Math.min(area.w, area.h * 1.95),
      h = Math.min(area.h, area.w * 1.95);
    const spots: Box[] = [];
    let cumulative = 0;
    partition(lobes(block, size), { x: 0, y: 0, w, h }, (zone, part) => {
      const a = (2 * part.x + part.w) / w - 1;
      const b = (2 * part.y + part.h) / h - 1;
      // Wrap corners towards the center and vary coastal reach with each
      // district's position in the cumulative population of this mode.
      const phase = (2 * Math.PI * (cumulative + zone.weight / 2)) / block.weight;
      cumulative += zone.weight;
      const reach = 0.91 + 0.12 * Math.sin(5 * phase) + 0.08 * Math.cos(3 * phase);
      spots.push({
        x: a * Math.sqrt(1 - 0.55 * b * b) * reach,
        y: b * Math.sqrt(1 - 0.55 * a * a) * reach,
        w: (part.w / w) * 1.04,
        h: (part.h / h) * 1.04,
      });
    });
    shores.push({
      contains(x, y) {
        const a = (x - cx) / (w * 0.46),
          b = (y - cy) / (h * 0.46);
        if (Math.abs(a) > 1 || Math.abs(b) > 1) return false;
        for (const s of spots)
          if (Math.abs(a - s.x) < s.w && ((a - s.x) / s.w) ** 2 + ((b - s.y) / s.h) ** 2 < 1)
            return true;
        return false;
      },
    });
  });
  return shores;
}
