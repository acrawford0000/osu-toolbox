import { matchesPlayer, type Score } from './model.ts';

export type PatternFilter = { tag: string; estimated: boolean };
export type PatternEntry = {
  revision: string;
  mode: number;
  tags: string[];
  source: 'community' | 'estimated';
};
export type PatternCount = { community: number; estimated: number };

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

  constructor(items: PatternEntry[]) {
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
    const seen = new Set<string>();
    const nodes = new Map<string, Node>();
    const tagged = counts();
    const entries = this.entries.get(mode);
    for (const score of scores) {
      if (score.mode !== mode || !score.mapHash || (player && !matchesPlayer(score, player)))
        continue;
      const hash = score.mapHash.toLowerCase();
      if (seen.has(hash)) continue;
      seen.add(hash);
      const entry = entries?.get(hash);
      if (!entry) continue;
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
    return { mode, maps: seen.size, ...tagged, nodes };
  }
}
