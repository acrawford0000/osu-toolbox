// Adapted from osu! Score Explorer d4c00c2 (GPL-3.0-only). See THIRD_PARTY_NOTICES.md.
import { CollectionIndex, collectionMatch } from './collection.ts';
import { PatternIndex, type PatternEntry, type PatternGap } from './patterns.ts';
import { buildAtlas } from './atlas.ts';
import { ScoreMapIndex, type ScoreMapFilters } from './mapQueries.ts';
import { modConfiguration } from './searchText.ts';
import { indexImportedNames, updateLinkedSearches } from './accountLinks.ts';
import { groupPlayers, projectPlayers, type NameLink } from './playerGroups.ts';
import {
  attemptHistory,
  comparisonReferences,
  groupComparison,
  type pageComparison,
  prepareComparison,
  sliceComparison,
} from './comparison.ts';
import { demoScores } from './demo.ts';
import { csv } from './exploration.ts';
import {
  clampPage,
  modNames,
  playerChoices,
  playerKey,
  resultsFor,
  scoreMods,
  type Drill,
  type Filters,
  type Library,
  type PlayerAccount,
  type PlayerChoice,
  type Score,
} from './model.ts';
import { prepareQuery, queryPage, type Query } from './query.ts';
import {
  buildRetryReport,
  reassignRetryPins,
  type RetryLists,
  type RetryOptions,
  type RetryPage,
  type RetryReport,
} from './retry.ts';

export type LibraryInfo = Omit<Library, 'scores' | 'titleReadings'>;

/** Expand the bounded native alias table once when a worker decodes its own snapshot. */
export function applyTitleReadings({ scores, titleReadings }: Library) {
  if (!titleReadings) return;
  for (const score of scores) {
    const reading = titleReadings[score.title];
    if (typeof reading === 'string') score.titleReading = reading;
  }
}
export type ScanResult = {
  library: Library;
  completed: number;
  errors: string[];
  cancelled: boolean;
};
type Relink = { player: string; searches: string | null; lists: RetryLists };
type Identity = { accounts: PlayerAccount[]; assignments: [string, number | null][] };
type Comparison = Parameters<typeof pageComparison>[1] & {
  collection?: Filters['collection'];
  left: string;
  right: string;
  mode: string;
};

function relinkHistory(before: Score[], after: Score[], state: Relink) {
  let player = state.player;
  if (player && !after.some((s) => playerKey(s) === player)) {
    const ids = new Set(before.filter((s) => playerKey(s) === player).map((s) => s.id));
    const moved = new Set(after.filter((s) => ids.has(s.id)).map(playerKey));
    player = moved.size === 1 ? [...moved][0]! : '';
  }
  let searches: string | undefined;
  const saved = updateLinkedSearches(before, after, {
    getItem: () => state.searches,
    setItem: (_, raw) => {
      searches = raw;
    },
  });
  return { player, searches, saved, lists: reassignRetryPins(state.lists, before, after) };
}

// One store per desktop window. All page, history, comparison and retry
// queries run here. The UI receives aggregates and only the requested rows.
export class ScoreStore {
  private scores: Score[] = [];
  private positions = new Map<string, number>();
  private rated = 0;
  private importedPlayers?: PlayerChoice[];
  private nameLinks: ReturnType<typeof groupPlayers>['nameLinks'] = [];
  private collection?: CollectionIndex;
  private patterns?: PatternIndex;
  private mapIndex?: ScoreMapIndex;
  private view?: { key: string; result: ReturnType<typeof prepareQuery> };
  private comparison?: {
    key: string;
    rows: ReturnType<typeof groupComparison>;
    filtered?: { key: string; result: ReturnType<typeof prepareComparison> };
  };
  private retryView?: { key: string; report: RetryReport };

  private invalidate() {
    this.mapIndex = undefined;
    this.view = undefined;
    this.comparison = undefined;
    this.retryView = undefined;
  }

  private replace(scores: Score[], accounts?: PlayerAccount[], links?: NameLink[]) {
    // Build the replacement first so a bad import leaves the previous queryable history intact.
    const positions = new Map<string, number>();
    let rated = 0;
    const mods = new Set<string>();
    const choices = new Set(['NM']);
    // Parse each distinct mod configuration once while building the menu.
    // Calling modNames on every row would fill the per-score WeakMap on startup.
    const seen = new Set<string>();
    for (const [index, score] of scores.entries()) {
      if (typeof score?.id !== 'string' || !score.id || positions.has(score.id)) {
        throw new Error('Missing or duplicate score ID. Rescan your sources.');
      }
      if (
        typeof score.player !== 'string' ||
        typeof score.mapHash !== 'string' ||
        typeof score.date !== 'string' ||
        (score.playerId != null && !Number.isSafeInteger(score.playerId))
      ) {
        throw new Error('Invalid score identity or date. Rescan your sources.');
      }
      positions.set(score.id, index);
      if (score.stars !== null) rated++;
      const key = modConfiguration(score);
      if (seen.has(key)) continue;
      seen.add(key);
      for (const mod of modNames(score)) mods.add(mod);
      choices.add(scoreMods(score));
    }
    const names = indexImportedNames(scores);
    const players = groupPlayers(playerChoices(scores, accounts), links ?? []);
    const projected =
      players.nameLinks.length || scores.some((s) => s.playerGroup)
        ? projectPlayers(scores, players)
        : scores;
    this.invalidate();
    this.collection = undefined;
    this.patterns = undefined;
    this.scores = projected;
    this.importedPlayers = links ? players.importedPlayers : undefined;
    this.nameLinks = players.nameLinks;
    this.positions = positions;
    this.rated = rated;
    return {
      count: scores.length,
      rated,
      allMods: [...mods].sort(),
      modChoices: [...new Set([...choices, ...mods])].sort(),
      names,
      ...players,
    };
  }

  load(input: ArrayBuffer | Library | ScanResult, links?: Relink, nameLinks: NameLink[] = []) {
    // Only the worker decodes the transferred native response. Plain objects
    // are supported by the in-browser fixture.
    let decoded: Library | ScanResult;
    try {
      decoded =
        input instanceof ArrayBuffer
          ? JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(input))
          : input;
    } catch {
      // A parser error can include private data from the transferred buffer.
      throw new Error('The score history could not be decoded. Rescan your sources.');
    }
    if (!decoded || typeof decoded !== 'object') {
      throw new Error('Expected a score library. Rescan your sources.');
    }
    const outcome =
      'library' in decoded
        ? decoded
        : { library: decoded, completed: 0, cancelled: false, errors: [] };
    if (!Array.isArray(outcome.library?.scores))
      throw new Error(
        'Could not read the score history. Reopen Score Explorer or rescan your sources.',
      );
    applyTitleReadings(outcome.library);
    const { scores, titleReadings: _readings, ...library } = outcome.library;
    const linked = links && relinkHistory(this.scores, scores, links);
    const summary = this.replace(scores, library.playerAccounts, nameLinks);
    return {
      library,
      summary,
      linked,
      completed: outcome.completed,
      errors: outcome.errors,
      cancelled: outcome.cancelled,
    };
  }

  // Import the portable, read-only score-cache projection on the worker.
  // A closed profile cannot grant access to assets on the user's disk.
  closed(
    rows: (Omit<
      Score,
      'mapHash' | 'status' | 'hasArtwork' | 'artistRomanized' | 'titleRomanized'
    > & {
      artistRomanized?: string | null;
      titleRomanized?: string | null;
      mapHash?: string;
    })[],
  ) {
    return this.replace(
      rows.map((s) => ({
        ...s,
        date: new Date(s.date).toISOString(),
        artistRomanized: s.artistRomanized ?? undefined,
        titleRomanized: s.titleRomanized ?? undefined,
        mapHash: s.mapHash ?? '',
        status: 'cached',
        hasArtwork: false,
      })),
    );
  }

  sample(enabled: boolean) {
    return this.replace(enabled ? demoScores() : []);
  }

  setNameLinks(links: NameLink[]) {
    if (!this.importedPlayers) throw Error('Open imported scores to link names.');
    const summary = groupPlayers(this.importedPlayers, links);
    this.scores = projectPlayers(this.scores, summary);
    this.nameLinks = summary.nameLinks;
    this.invalidate();
    return summary;
  }

  identity(identity: Identity, player: string) {
    const ids = new Map(identity.assignments);
    const aliases = new Map(identity.accounts.map((a) => [a.id, a.aliases]));
    const reassigned = new Set<number | null | undefined>();
    const selected = player.startsWith('id:') ? Number(player.slice(3)) : 0;
    const scores = this.scores.map((row) => {
      const playerId = ids.has(row.id) ? (ids.get(row.id) ?? undefined) : row.playerId;
      if (selected && row.playerId === selected) reassigned.add(playerId);
      const playerAliases = playerId ? (aliases.get(playerId) ?? [row.player]) : [row.player];
      return { ...row, playerId, playerAliases };
    });
    const players = groupPlayers(playerChoices(scores, identity.accounts), this.nameLinks);
    this.scores = projectPlayers(scores, players);
    if (this.importedPlayers) this.importedPlayers = players.importedPlayers;
    this.nameLinks = players.nameLinks;
    this.invalidate();
    const newId = reassigned.size === 1 ? [...reassigned][0] : undefined;
    return {
      ...players,
      names: indexImportedNames(scores),
      player: newId ? 'id:' + newId : player,
    };
  }

  patch(downloaded: Score[], calculated: Score[], calculator: string) {
    const metadata = new Map(downloaded.map((s) => [s.id, s]));
    const patches = new Map([...downloaded, ...calculated].map((s) => [s.id, s]));
    let changed = false;
    for (const [id, patch] of patches) {
      const index = this.positions.get(id);
      if (index === undefined) continue;
      const s = this.scores[index]!;
      const sameEngine =
        !patch.calculationVersion ||
        patch.calculationVersion.startsWith('lazer-2026') === (calculator === 'lazer');
      const map = metadata.get(id) ?? s;
      const updated = {
        ...s,
        ...(sameEngine ? patch : {}),
        title: map.title,
        titleReading: map.titleReading ?? (map.title === s.title ? s.titleReading : undefined),
        artist: map.artist,
        difficulty: map.difficulty,
        mapper: map.mapper,
        mapStats: map.mapStats ?? patch.mapStats ?? s.mapStats,
        titleRomanized:
          map.titleRomanized ?? (map.title === s.title ? s.titleRomanized : undefined),
        artistRomanized: map.artistRomanized ?? s.artistRomanized,
        hasArtwork: map.hasArtwork,
        sources: s.sources,
        player: s.player,
        playerGroup: s.playerGroup,
        playerAliases: s.playerAliases,
        playerId: s.playerId,
      };
      this.rated += Number(updated.stars !== null) - Number(s.stars !== null);
      if (updated.mapHash !== s.mapHash) this.collection?.update(index, updated.mapHash);
      this.scores[index] = updated;
      changed = true;
    }
    if (changed) this.invalidate();
    return { changed, rated: this.rated };
  }

  // ScoreClient transfers an ArrayBuffer in the first argument.
  setCollection(bytes: ArrayBuffer, id: string, revision: string, count: number) {
    this.collection = new CollectionIndex(bytes, id, revision, count, this.scores);
    this.invalidate();
  }

  setPatterns(items: PatternEntry[], gaps?: PatternGap[]) {
    this.patterns = new PatternIndex(items, gaps);
    this.view = undefined;
  }

  patternSummary(player: string, mode?: number) {
    if (!this.patterns) throw new Error('Gameplay tags are unavailable.');
    return this.patterns.summary(this.scores, player, mode);
  }

  patternFor(id: string) {
    const [score] = this.lookup([id]);
    if (score) return this.patterns?.get(score);
  }

  scoreMap(estimated: boolean) {
    return buildAtlas(this.scores, this.patterns, estimated);
  }

  private mapQueries() {
    return (this.mapIndex ??= new ScoreMapIndex(this.scores, this.importedPlayers));
  }

  mapMatches(filters: ScoreMapFilters) {
    return this.mapQueries().matches(filters, this.patterns);
  }

  mapAttempts(id: string) {
    const index = this.positions.get(id);
    if (index === undefined) throw Error('This score is no longer in the library.');
    return this.mapQueries().attempts(index);
  }

  query(query: Query) {
    const key = JSON.stringify([
      query.filters,
      query.drill,
      query.progression,
      query.metric,
      query.bucket,
      query.unique,
    ]);
    if (this.view?.key !== key)
      this.view = { key, result: prepareQuery(this.scores, query, this.collection, this.patterns) };
    return queryPage(this.view.result, query);
  }

  rank(filters: Filters, id: string) {
    return resultsFor(this.scores, filters, null, this.collection, this.patterns).findIndex(
      (row) => row.id === id,
    );
  }

  // Display groups can combine different accounts. Match the local account assignment only.
  nearby(playerId: number, from: number, to: number, page: number) {
    if (
      !Number.isSafeInteger(playerId) ||
      playerId <= 1 ||
      !Number.isFinite(from) ||
      !Number.isFinite(to) ||
      from > to
    )
      throw new Error('Invalid account or time range.');
    const matches: { score: Score; time: number }[] = [];
    let known = false;
    for (const score of this.scores) {
      if (score.playerId !== playerId) continue;
      known = true;
      if (!/(?:Z|[+-]\d\d:\d\d)$/i.test(score.date)) continue;
      const time = Date.parse(score.date);
      if (time >= from && time <= to) matches.push({ score, time });
    }
    const center = from + (to - from) / 2;
    const distance = (time: number) => Math.abs(time - center);
    matches.sort(
      (a, b) =>
        distance(a.time) - distance(b.time) ||
        b.time - a.time ||
        a.score.id.localeCompare(b.score.id),
    );
    const closest = matches.length ? distance(matches[0]!.time) : null;
    const tied = matches.length > 1 && distance(matches[1]!.time) === closest;
    const size = 12;
    const total = matches.length;
    page = clampPage(page, total, size);
    return {
      known,
      total,
      page,
      size,
      closest,
      tied,
      playerId,
      from,
      to,
      rows: matches.slice(page * size, (page + 1) * size).map(({ score }) => score),
    };
  }

  lookup(ids: string[]) {
    return ids.flatMap((id) => {
      const index = this.positions.get(id);
      return index === undefined ? [] : [this.scores[index]!];
    });
  }

  attempts(id: string, anyMods: boolean, page: number, size: number, chosen?: string) {
    const [current] = this.lookup([id]);
    if (!current) throw Error('This score is no longer in the library.');
    const rows = attemptHistory(this.scores, current, anyMods);
    const references = comparisonReferences(rows, current);
    const other = rows.find((s) => s.id !== id);
    const selected = chosen && chosen !== id ? rows.find((s) => s.id === chosen) : undefined;
    const reference =
      selected ?? references.previous ?? references.bestPP ?? references.bestAccuracy ?? other;
    const last = Math.max(0, Math.ceil(rows.length / size) - 1);
    const start = Math.min(page, last) * size;
    return { references, reference, total: rows.length, rows: rows.slice(start, start + size) };
  }

  compare(query: Comparison) {
    const key = JSON.stringify([query.left, query.right, query.mode, query.collection]);
    if (this.comparison?.key !== key) {
      const matches = collectionMatch(query.collection, this.collection);
      const scores = matches ? this.scores.filter((_, i) => matches(i)) : this.scores;
      this.comparison = {
        key,
        rows: groupComparison(scores, query.left, query.right, query.mode),
      };
    }
    // Only retain the current filter's ordered references. Page changes
    // should neither sort the collection again nor clone the score records.
    const filter = JSON.stringify([query.search, query.includeUnmatched]);
    if (this.comparison.filtered?.key !== filter) {
      this.comparison.filtered = {
        key: filter,
        result: prepareComparison(this.comparison.rows, query),
      };
    }
    return sliceComparison(this.comparison.filtered.result, query);
  }

  clearComparison() {
    this.comparison = undefined;
  }

  retry({
    page = 0,
    size = 20,
    ...options
  }: RetryOptions & { page?: number; size?: number }): RetryPage {
    const key = JSON.stringify(options);
    if (this.retryView?.key !== key) {
      const activeLinks = this.nameLinks.filter(
        (link) => !link.problem && link.to === options.player,
      );
      this.retryView = {
        key,
        report: buildRetryReport(this.scores, options, this.collection, activeLinks),
      };
    }
    const { suggestions, ...report } = this.retryView.report;
    const total = suggestions.length;
    page = clampPage(page, total, size);
    return {
      ...report,
      total,
      page,
      suggestions: suggestions.slice(page * size, (page + 1) * size),
    };
  }

  export(filters: Filters, drill: Drill | null, romanized: boolean) {
    const rows = resultsFor(this.scores, filters, drill, this.collection, this.patterns);
    return { csv: csv(rows, romanized), count: rows.length };
  }
}

export type LibrarySummary = ReturnType<ScoreStore['sample']>;
export type ScoreMethod = keyof ScoreStore;
export type ScoreRequest = {
  [K in ScoreMethod]: { id: number; method: K; args: Parameters<ScoreStore[K]> };
}[ScoreMethod];
export type ScoreReply = { id: number; value: unknown } | { id: number; error: string };
