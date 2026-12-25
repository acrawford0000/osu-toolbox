import { dateValue } from './comparison.ts';
import {
  attemptKey,
  matchesPlayer,
  parseScoreSearch,
  playerKey,
  scoreMods,
  type PlayerChoice,
  type Score,
} from './model.ts';
import { tagLabel, type PatternEntry, type PatternIndex } from './patterns.ts';
import { modConfiguration, searchableScore } from './searchText.ts';

export type ScoreMapFilters = {
  search: string;
  player: string;
  mode: string;
  estimated: boolean;
  source?: string;
  tag?: string;
  result?: string;
};

type Tags = Pick<PatternEntry, 'source' | 'tags'> & { text: string };

// Revisions often have the same set of tags. Store one search string per
// combination and reuse it for every matching play, including retries.
function indexTags(scores: readonly Score[], patterns: PatternIndex) {
  const groups = new Map<string, Tags>();
  return scores.map((score) => {
    const entry = patterns.get(score);
    if (!entry) return;
    const { source, tags } = entry;
    const key = source + JSON.stringify(tags);
    let group = groups.get(key);
    if (!group) {
      const text = tags
        .flatMap((tag) => [tag, tagLabel(tag)])
        .join(' ')
        .normalize('NFKC')
        .toLocaleLowerCase();
      group = { source, tags, text };
      groups.set(key, group);
    }
    return group;
  });
}

// Keyboard selection requests attempts for each play. Retain references to
// the shared, ordered groups so moving between plays never rescans the library.
function indexAttempts(scores: readonly Score[], newest: Uint32Array) {
  const groups = new Map<string, number[]>();
  const attempts: number[][] = [];
  for (const index of newest) {
    const score = scores[index]!;
    if (!score.mapHash) continue;
    const key = attemptKey(score, true);
    let group = groups.get(key);
    if (!group) {
      group = [];
      groups.set(key, group);
    }
    group.push(index);
    attempts[index] = group;
  }
  return attempts;
}

// The atlas and every query into it use the original history indices. Build the
// chronological order once and normalize searchable text only when requested.
export class ScoreMapIndex {
  private readonly scores: readonly Score[];
  private readonly newest: Uint32Array;
  private readonly names = new Map<string, string[]>();
  private readonly text: string[] = [];
  private readonly mods = new Map<string, string>();
  private readonly tags = new WeakMap<PatternIndex, ReturnType<typeof indexTags>>();
  private history?: number[][];

  constructor(scores: readonly Score[], players: readonly PlayerChoice[] = []) {
    this.scores = scores;
    for (const player of players)
      this.names.set(player.value, [...new Set([player.label, ...player.names])]);
    const dates = Float64Array.from(scores, dateValue);
    this.newest = Uint32Array.from(scores, (_, index) => index);
    this.newest.sort((a, b) => dates[b]! - dates[a]! || scores[a]!.id.localeCompare(scores[b]!.id));
  }

  private searchable(score: Score) {
    const names = score.playerGroup?.names ??
      this.names.get(playerKey(score)) ?? [score.player, ...(score.playerAliases ?? [])];
    const key = modConfiguration(score);
    let mods = this.mods.get(key);
    if (mods === undefined) {
      mods = scoreMods(score);
      this.mods.set(key, mods);
    }
    return searchableScore(score, names, mods);
  }

  private tagsFor(patterns: PatternIndex) {
    let tags = this.tags.get(patterns);
    if (!tags) {
      tags = indexTags(this.scores, patterns);
      this.tags.set(patterns, tags);
    }
    return tags;
  }

  matches(filters: ScoreMapFilters, patterns?: PatternIndex): Uint32Array {
    const { search, player, mode, estimated, source, tag, result } = filters;
    const { terms, numeric } = parseScoreSearch(search);
    if (!terms.length && !numeric.length && !player && !mode && !source && !tag && !result)
      return this.newest.slice();
    const tags = patterns && (tag || terms.length) ? this.tagsFor(patterns) : undefined;
    return this.newest.filter((index) => {
      const score = this.scores[index]!;
      if (!numeric.every((match) => match(score))) return false;
      if (mode && score.mode !== Number(mode)) return false;
      if (player && !matchesPlayer(score, player)) return false;
      if (
        source &&
        !(score.sources?.length ? score.sources.some((s) => s === source) : score.source === source)
      )
        return false;
      if (result === 'fc' && !score.fc) return false;
      if (result === 'ss' && !score.ss) return false;
      if (result === 'miss' && !score.misses) return false;
      if (!tag && !terms.length) return true;
      const pattern = tags?.[index];
      const visible = estimated || pattern?.source === 'community' ? pattern : undefined;
      if (tag && (tag === '__untagged' ? visible : !visible?.tags.includes(tag))) return false;
      if (!terms.length) return true;
      const text = (this.text[index] ??= this.searchable(score));
      const labels = visible?.text ?? 'untagged';
      return terms.every((term) => text.includes(term) || labels.includes(term));
    });
  }

  attempts(index: number): Uint32Array {
    if (!this.scores[index]!.mapHash) return Uint32Array.of(index);
    this.history ??= indexAttempts(this.scores, this.newest);
    return Uint32Array.from(this.history[index]!);
  }
}
