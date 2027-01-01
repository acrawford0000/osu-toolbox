import { matchesPlayer, scoreMods, type Score } from './model.ts';

export type PatternFilter = { tag: string; estimated: boolean };
export type PatternEntry = {
  revision: string;
  mode: number;
  tags: string[];
  source: 'community' | 'estimated';
};
export type PatternCount = { community: number; estimated: number };
export type PatternGap = [
  revision: string,
  native: number | null,
  reason: 'pending' | 'unavailable' | 'unsupported' | 'lowConfidence' | 'converted',
];

function band(label: string) {
  return {
    label,
    played: 0,
    untagged: 0,
    pending: 0,
    unavailable: 0,
    unsupported: 0,
    lowConfidence: 0,
    converted: 0,
    unresolved: 0,
  };
}

// Prefer a no-mod rating. Within each group, choose the latest known result
// with a stable tie-break, independent of row order and number of retries.
function preferredRating(next: Score, current: Score | null | undefined) {
  if (next.stars == null || !Number.isFinite(next.stars) || next.stars < 0) return current ?? null;
  if (!current) return next;
  const plain = scoreMods(next) === 'NM';
  if (plain !== (scoreMods(current) === 'NM')) return plain ? next : current;
  const time = (Date.parse(next.date) || 0) - (Date.parse(current.date) || 0);
  return time > 0 || (time === 0 && next.id > current.id) ? next : current;
}

const labels: Record<string, string> = {
  'jumps/stamina': 'Jump stamina',
  'streams/stamina': 'Stream stamina',
  'jumps/sharp': 'Sharp jumps',
  'jumps/linear': 'Linear jumps',
  'jumps/wide': 'Wide jumps',
};
export function tagLabel(tag: string) {
  const name = tag.slice(tag.indexOf('/') + 1);
  return labels[tag] ?? name.charAt(0).toUpperCase() + name.slice(1);
}

export function patternLabel(filter: PatternFilter) {
  return tagLabel(filter.tag) + (filter.estimated ? ' · incl. estimates' : ' · community only');
}

const counts = (): PatternCount => ({ community: 0, estimated: 0 });
type Node = PatternCount & { related: Map<string, PatternCount> };

// This index lives beside the scores in the search worker. Keep revisions out
// of saved filters and never infer a match from a title, difficulty or map ID.
export class PatternIndex {
  private readonly entries = new Map<number, Map<string, PatternEntry>>();
  private readonly gaps = new Map<string, PatternGap>();

  constructor(items: PatternEntry[], gaps: PatternGap[] = []) {
    for (const gap of gaps) this.gaps.set(gap[0].toLowerCase(), gap);
    for (const item of items) {
      const revision = item.revision.toLowerCase();
      const entries = this.entries.get(item.mode) ?? new Map<string, PatternEntry>();
      if (!revision || !item.tags.length || entries.get(revision)?.source === 'community') continue;
      entries.set(revision, { ...item, revision, tags: [...new Set(item.tags)] });
      this.entries.set(item.mode, entries);
    }
  }

  get(score: Score) {
    return this.entries.get(score.mode)?.get(score.mapHash.toLowerCase());
  }

  summary(scores: Score[], player: string, mode?: number) {
    // All modes in Explore opens on a mode this player has actually played.
    if (mode === undefined) {
      let fallback = 0;
      for (const score of scores) {
        if (!score.mapHash || (player && !matchesPlayer(score, player))) continue;
        fallback = score.mode;
        if (fallback === 0) break;
      }
      mode = fallback;
    }
    const seen = new Map<string, Score | null>();
    const nodes = new Map<string, Node>();
    const tagged = counts();
    const entries = this.entries.get(mode);
    for (const score of scores) {
      if (score.mode !== mode || !score.mapHash || (player && !matchesPlayer(score, player)))
        continue;
      const hash = score.mapHash.toLowerCase();
      seen.set(hash, preferredRating(score, seen.get(hash)));
    }
    const bands = ['<1', '1–<2', '2–<3', '3–<4', '4–<5', '5–<6', '6+', 'Unknown'].map(band);
    const total = band('Total');
    for (const [hash, rating] of seen) {
      const index = rating?.stars == null ? 7 : Math.min(6, Math.floor(rating.stars));
      const row = bands[index]!;
      row.played++;
      total.played++;
      const entry = entries?.get(hash);
      if (!entry) {
        const gap = this.gaps.get(hash);
        let reason: PatternGap[2] | 'unresolved' = gap?.[2] ?? 'pending';
        if (!/^[0-9a-f]{32}$/.test(hash)) reason = 'unresolved';
        else if (gap ? gap[1] != null && gap[1] !== mode : this.taggedInAnotherMode(hash))
          reason = 'converted';
        row.untagged++;
        row[reason]++;
        total.untagged++;
        total[reason]++;
        continue;
      }
      const { source, tags } = entry;
      tagged[source]++;
      for (const tag of tags) {
        let node = nodes.get(tag);
        if (!node) {
          node = { ...counts(), related: new Map() };
          nodes.set(tag, node);
        }
        node[source]++;
        for (const other of tags) {
          if (other === tag) continue;
          const pair = node.related.get(other) ?? counts();
          pair[source]++;
          node.related.set(other, pair);
        }
      }
    }
    return { mode, maps: seen.size, ...tagged, nodes, bands: bands.filter((b) => b.played), total };
  }

  private taggedInAnotherMode(hash: string) {
    for (const entries of this.entries.values()) if (entries.has(hash)) return true;
    return false;
  }
}
