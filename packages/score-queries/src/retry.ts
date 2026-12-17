// Adapted from osu! Score Explorer d4c00c2 (GPL-3.0-only). See THIRD_PARTY_NOTICES.md.
import { collectionMatch, type CollectionFilter, type CollectionIndex } from './collection.ts';
import {
  attemptKey,
  fcGain,
  importedPlayerKey,
  matchesPlayer,
  non300,
  playerKey,
  type Score,
} from './model.ts';
import type { NameLink } from './playerGroups.ts';

const storageKey = 'sx-retry-lists-v1';
const day = 86_400_000;
// The Retry help dialog uses these same thresholds.
export const retryRules = {
  recentDays: 120,
  currentDays: 30,
  minDistinctMaps: 6,
  defaultMargin: 0.15,
  ppAccuracy: 90,
  maxMisses: 3,
  comboPercent: 85,
  ssAccuracy: 99,
  strongAccuracy: 94,
  repeatCap: 4,
  gainCap: 40,
} as const;
const { recentDays, currentDays, minDistinctMaps, defaultMargin } = retryRules;

export type RetryGoal = 'pp' | 'ss';
export type RetryPin = {
  key: string;
  scoreId: string;
  title: string;
  titleRomanized?: string;
  difficulty: string;
  date: string;
  note: string;
  done: boolean;
  goal?: RetryGoal;
  baseline?: number;
};
export type RetryListState = {
  pins: RetryPin[];
  dismissed: string[];
  anyMods: boolean;
  maxStars: number | null;
};
export type RetryLists = Record<string, RetryListState>;
export const emptyRetryList: RetryListState = {
  pins: [],
  dismissed: [],
  anyMods: false,
  maxStars: null,
};

export function retryScope(player: string, mode: string, sample: boolean): string {
  const identity = /^(name|id):/.test(player) ? player : 'name:' + player.trim().toLowerCase();
  return JSON.stringify([sample, mode, identity]);
}

function validList(value: unknown): value is RetryListState {
  if (!value || typeof value !== 'object') return false;
  const list = value as Partial<RetryListState>;
  return (
    Array.isArray(list.dismissed) &&
    list.dismissed.every((key) => typeof key === 'string') &&
    typeof list.anyMods === 'boolean' &&
    (list.maxStars === null || Number.isFinite(list.maxStars)) &&
    Array.isArray(list.pins) &&
    list.pins.every(
      (pin) =>
        pin &&
        typeof pin.key === 'string' &&
        typeof pin.scoreId === 'string' &&
        typeof pin.title === 'string' &&
        typeof pin.difficulty === 'string' &&
        typeof pin.date === 'string' &&
        typeof pin.note === 'string' &&
        typeof pin.done === 'boolean' &&
        (pin.goal === undefined || pin.goal === 'pp' || pin.goal === 'ss') &&
        (pin.baseline === undefined || Number.isFinite(pin.baseline)) &&
        (pin.titleRomanized === undefined || typeof pin.titleRomanized === 'string'),
    )
  );
}

export function readRetryLists(storage: Pick<Storage, 'getItem'>): RetryLists {
  try {
    const saved: unknown = JSON.parse(storage.getItem(storageKey) ?? '{}');
    if (!saved || typeof saved !== 'object' || Array.isArray(saved)) return {};
    return Object.fromEntries(Object.entries(saved).filter(([, list]) => validList(list)));
  } catch {
    return {};
  }
}

export function writeRetryLists(lists: RetryLists, storage: Pick<Storage, 'setItem'>): boolean {
  try {
    storage.setItem(storageKey, JSON.stringify(lists));
    return true;
  } catch {
    return false;
  }
}

// Only move a goal when its original score is present on both sides of a
// manual link change. A shared alias alone never transfers a player's notes.
export function reassignRetryPins(lists: RetryLists, before: Score[], after: Score[]): RetryLists {
  const wanted = new Set(Object.values(lists).flatMap((l) => l.pins.map((p) => p.scoreId)));
  if (!wanted.size) return lists;
  const oldScores = new Map(before.filter((s) => wanted.has(s.id)).map((s) => [s.id, s]));
  const next = { ...lists };
  for (const score of after) {
    const old = oldScores.get(score.id);
    if (!old || playerKey(old) === playerKey(score) || old.mode !== score.mode) continue;
    const source = retryScope(playerKey(old), String(old.mode), false);
    const target = retryScope(playerKey(score), String(score.mode), false);
    const origin = next[source];
    if (!origin) continue;
    const pin = origin.pins.find((p) => p.scoreId === old.id && p.key === attemptKey(old));
    if (!pin) continue;
    const destination = next[target] ?? emptyRetryList;
    const key = attemptKey(score);
    // Preserve both original notes if the destination already has this goal.
    if (destination.pins.some((p) => p.key === key)) continue;
    next[source] = { ...origin, pins: origin.pins.filter((p) => p !== pin) };
    next[target] = { ...destination, pins: [...destination.pins, { ...pin, key }] };
  }
  return next;
}

// Keep each original goal and note intact. Linked attempts can find one
// another's pins, preferring the play's own list when both contain a goal.
export function findRetryPin(
  lists: RetryLists,
  score: Score,
  sample: boolean,
  links: (NameLink & { problem: string })[],
) {
  const display = playerKey(score);
  const members = new Set([importedPlayerKey(score), display]);
  for (const link of links) if (!link.problem && link.to === display) members.add(link.from);
  for (const member of members) {
    const scope = retryScope(member, String(score.mode), sample);
    const key = attemptKey(score, false, member);
    if (lists[scope]?.pins.some((p) => p.key === key)) return { scope, key };
  }
}

export function pinRetry(
  lists: RetryLists,
  score: Score,
  sample: boolean,
  goal?: RetryGoal,
): RetryLists {
  const player = importedPlayerKey(score);
  const scope = retryScope(player, String(score.mode), sample);
  const list = lists[scope] ?? emptyRetryList;
  const key = attemptKey(score, false, player);
  if (list.pins.some((pin) => pin.key === key)) return lists;
  const pin: RetryPin = {
    key,
    scoreId: score.id,
    title: score.title,
    titleRomanized: score.titleRomanized,
    difficulty: score.difficulty,
    date: score.date,
    note: '',
    done: false,
    ...(goal && { goal }),
    ...(goal === 'pp' && score.pp !== null && Number.isFinite(score.pp) && { baseline: score.pp }),
  };
  return { ...lists, [scope]: { ...list, pins: [...list.pins, pin] } };
}

export type RetryOptions = {
  player: string;
  mode: string;
  sample: boolean;
  now: number;
  list: RetryListState;
  goal?: RetryGoal;
  collection?: CollectionFilter | null;
};
type SkillBand = {
  label: string;
  maps: number;
  comfortable: number | null;
  ceiling: number | null;
};
export type RetrySuggestion = {
  score: Score;
  attempts: number;
  lastPlayed: string;
  ceiling: number | null;
  manualLimit: boolean;
};
type PinStatus = {
  key: string;
  target?: Score;
  completion?: Score;
  fc?: Score;
};
export type RetryReport = {
  bands: SkillBand[];
  suggestions: RetrySuggestion[];
  pins: PinStatus[];
};
export type RetryPage = RetryReport & { total: number; page: number };

const keyMods = [25, 26, 28, 27, 15, 16, 17, 18, 19, 24];

function skillGroup(score: Score): { key: string; label: string } {
  let speed = score.mods & (64 | 512) ? 1.5 : score.mods & 256 ? 0.75 : 1;
  const differences = new Set<string>();
  if (score.mods & 2) differences.add('EZ');
  if (score.mods & 16) differences.add('HR');
  if (score.mods & 1024) differences.add('FL');
  if (score.mode === 3) {
    for (const [keys, bit] of keyMods.entries())
      if (score.mods & (1 << bit)) differences.add(keys ? keys + 'K' : 'Co-op');
  }
  let details = '';
  if (score.modsJson) {
    try {
      const parsed: unknown = JSON.parse(score.modsJson);
      if (Array.isArray(parsed)) {
        const other: [string, string][] = [];
        for (const { acronym, settings } of parsed) {
          if (['DT', 'NC', 'HT', 'DC'].includes(acronym)) {
            const defaultSpeed = acronym === 'DT' || acronym === 'NC' ? 1.5 : 0.75;
            speed = Number.isFinite(settings?.speed_change) ? settings.speed_change : defaultSpeed;
          } else if (/^(?:[1-9]K|CO|EZ|HR|FL)$/.test(acronym)) {
            differences.add(acronym === 'CO' ? 'Co-op' : acronym);
          } else if (typeof acronym === 'string' && acronym !== 'CL' && acronym !== 'HD') {
            const changes = Object.entries(settings ?? {}).sort(([a], [b]) => a.localeCompare(b));
            if (changes.length || acronym === 'DA') {
              differences.add(acronym);
              other.push([acronym, JSON.stringify(changes)]);
            }
          }
        }
        details = JSON.stringify(other.sort(([a], [b]) => a.localeCompare(b)));
      }
    } catch {
      details = score.modsJson;
    }
  }
  const mods = [...differences].sort().join(' + ');
  return {
    key: JSON.stringify([speed, mods, details === '[]' ? '' : details]),
    label: [speed === 1 ? 'Normal speed' : speed + '× speed', mods].filter(Boolean).join(' · '),
  };
}

function rated(score: Score): score is Score & { stars: number } {
  return score.stars !== null && Number.isFinite(score.stars) && score.stars > 0;
}

function isClose(score: Score): boolean {
  const longCombo =
    score.maxCombo !== null &&
    score.maxCombo > 0 &&
    score.combo >= (retryRules.comboPercent / 100) * score.maxCombo;
  return (
    score.accuracy !== null &&
    score.accuracy >= retryRules.ppAccuracy &&
    score.misses <= retryRules.maxMisses &&
    (score.misses > 0 || longCombo)
  );
}

function strongPlay(score: Score): boolean {
  return (
    score.accuracy !== null &&
    score.accuracy >= retryRules.strongAccuracy &&
    (score.fc || isClose(score))
  );
}

function eligible(score: Score, goal?: RetryGoal): boolean {
  if (goal === 'ss') {
    const errors = non300(score);
    return (
      !score.ss &&
      score.accuracy !== null &&
      score.accuracy >= retryRules.ssAccuracy &&
      score.accuracy < 100 &&
      Number.isSafeInteger(errors) &&
      errors > 0
    );
  }
  if (score.fc || !isClose(score)) return false;
  const gain = fcGain(score);
  return !goal || (gain !== null && Number.isFinite(gain) && gain > 0);
}

function hasKnownMap(score: Score, sample: boolean): boolean {
  return (
    score.status === 'Ready' ||
    // Read-only libraries and the built-in preview have cached calculations.
    // We already require a map hash and a finite star rating for these rows.
    score.status === 'cached' ||
    (sample && ['Illustrative sample values', 'calculated', 'sample'].includes(score.status))
  );
}

function percentile(values: number[], rank: number): number {
  values.sort((a, b) => a - b);
  // Called only for nonempty groups with at least one attempt per map.
  return values[Math.floor((values.length - 1) * rank)]!;
}

// One vote per revision prevents farming a single map from raising the ceiling.
type SkillMaps = Map<string, Map<string, number[]>>;
function recordDifficulty(groups: SkillMaps, group: string, hash: string, stars: number) {
  let maps = groups.get(group);
  if (!maps) {
    maps = new Map();
    groups.set(group, maps);
  }
  const attempts = maps.get(hash);
  if (attempts) attempts.push(stars);
  else maps.set(hash, [stars]);
}
function comfort(maps: Map<string, number[]>) {
  return percentile(
    [...maps.values()].map((attempts) => percentile(attempts, 0.5)),
    0.7,
  );
}
type ScoredAttempt = {
  score: Score;
  date: number;
  exact: string;
  map: string;
  group: string;
  improved?: boolean;
};

// The workspace sends the selected player's linked lists together. Match the
// projected identity without replacing any stored key, note or original ID.
function projectedKey(raw: string, links: readonly NameLink[]) {
  try {
    const key: unknown = JSON.parse(raw);
    if (
      !Array.isArray(key) ||
      key.length !== 2 ||
      typeof key[0] !== 'string' ||
      typeof key[1] !== 'string'
    )
      return;
    const [mode, hash] = key[1].split(':', 2);
    if (!mode || !hash) return;
    const identity = links.find((link) => link.from === key[0])?.to ?? key[0];
    return {
      exact: JSON.stringify([identity, key[1]]),
      map: JSON.stringify([identity, mode + ':' + hash]),
    };
  } catch {
    return;
  }
}

function completes(score: Score, pin: RetryPin) {
  if (pin.goal === 'ss') return score.ss;
  if (pin.goal === 'pp')
    return (
      pin.baseline !== undefined &&
      score.pp !== null &&
      Number.isFinite(score.pp) &&
      score.pp > pin.baseline
    );
  return score.fc;
}

function pinTracker(options: RetryOptions, links: readonly NameLink[]) {
  type Saved = { pin: RetryPin; status: PinStatus; exact: string; date: number };
  const targets = new Map<string, Saved[]>();
  const pinnedMaps = new Set<string>();
  const pins = options.list.pins.map((pin) => {
    const status: PinStatus = { key: pin.key };
    const key = projectedKey(pin.key, links);
    if (!key) return status;
    pinnedMaps.add(key.map);
    const completionKey = options.list.anyMods ? key.map : key.exact;
    const saved = { pin, status, exact: key.exact, date: Date.parse(pin.date) };
    const entries = targets.get(completionKey);
    if (entries) entries.push(saved);
    else targets.set(completionKey, [saved]);
    return status;
  });

  function record(key: string, { score, date, exact }: ScoredAttempt) {
    const entries = targets.get(key);
    if (!entries) return;
    for (const { pin, status, exact: original, date: pinned } of entries) {
      // Only the legacy FC report used another attempt when the original was missing.
      const previous = status.target;
      const fallback =
        !options.goal &&
        !pin.goal &&
        (!previous || (previous.id !== pin.scoreId && date > Date.parse(previous.date)));
      if (exact === original && (score.id === pin.scoreId || fallback)) status.target = score;
      if (
        date > pinned &&
        completes(score, pin) &&
        (!status.completion || date > Date.parse(status.completion.date))
      ) {
        status.completion = score;
        if (!pin.goal) status.fc = score;
      }
    }
  }
  return { pins, pinnedMaps, record };
}

export function buildRetryReport(
  scores: readonly Score[],
  options: RetryOptions,
  collection?: CollectionIndex,
  activeLinks: readonly NameLink[] = [],
): RetryReport {
  const matches = collectionMatch(options.collection, collection);
  const bands = new Map<string, SkillBand>();
  const skillMaps: SkillMaps = new Map(),
    currentMaps: SkillMaps = new Map();
  const currentCutoff = options.now - currentDays * day;
  const recentAttempts = new Map<string, { lastClose: number; struggles: number[] }>();
  const families = new Map<string, ReturnType<typeof skillGroup>>();
  const completed = new Set<string>();
  const ppHistory = new Map<string, ScoredAttempt[]>();
  const { pins, pinnedMaps, record } = pinTracker(options, activeLinks);
  const closePlays: ScoredAttempt[] = [];
  const activeCutoff = options.now - recentDays * day;

  if (!options.player || options.mode === '') return { bands: [], suggestions: [], pins: [] };
  for (const [index, score] of scores.entries()) {
    if (score.mode !== Number(options.mode) || !matchesPlayer(score, options.player)) continue;
    const date = Date.parse(score.date);
    if (!Number.isFinite(date) || date > options.now) continue;
    const rawMods = String(score.mods) + '|' + (score.modsJson ?? '');
    let family = families.get(rawMods);
    if (!family) {
      family = skillGroup(score);
      families.set(rawMods, family);
    }
    const exact = attemptKey(score);
    const map = attemptKey(score, true);
    const completionKey = options.list.anyMods ? map : exact;
    const row = { score, date, exact, map, group: family.key };
    record(completionKey, row);
    if (!score.mapHash) continue;
    const included = !matches || matches(index);
    if (options.goal === 'pp') {
      if (included && Number.isFinite(score.pp)) {
        const history = ppHistory.get(completionKey);
        if (history) history.push(row);
        else ppHistory.set(completionKey, [row]);
      }
    } else if (options.goal === 'ss' ? score.ss : score.fc) completed.add(completionKey);
    if (!rated(score)) continue;
    if (!bands.has(family.key))
      bands.set(family.key, { label: family.label, maps: 0, comfortable: null, ceiling: null });
    if (date >= activeCutoff && hasKnownMap(score, options.sample)) {
      if (strongPlay(score)) {
        recordDifficulty(skillMaps, family.key, map, score.stars);
        if (date >= currentCutoff) recordDifficulty(currentMaps, family.key, map, score.stars);
      }
      // Repeated difficult runs on this specific target outweigh an old near miss.
      if (date >= currentCutoff) {
        const recent = recentAttempts.get(exact) ?? {
          lastClose: -Infinity,
          struggles: [] as number[],
        };
        if (isClose(score)) recent.lastClose = Math.max(recent.lastClose, date);
        else if ((score.accuracy != null && score.accuracy < 90) || score.misses > 6)
          recent.struggles.push(date);
        recentAttempts.set(exact, recent);
      }
    }
    if (included && hasKnownMap(score, options.sample) && eligible(score, options.goal))
      closePlays.push(row);
  }

  for (const [group, band] of bands) {
    const maps = skillMaps.get(group);
    band.maps = maps?.size ?? 0;
    if (maps && maps.size >= minDistinctMaps) {
      const current = currentMaps.get(group);
      band.comfortable = comfort(maps);
      if (current && current.size >= minDistinctMaps)
        band.comfortable = Math.min(band.comfortable, comfort(current));
      band.ceiling = Math.round((band.comfortable + defaultMargin) * 100) / 100;
    }
  }

  // Preserve repeat counts, but never recommend a baseline already beaten by
  // a later play. For simultaneous scores visit the smaller value first.
  for (const history of ppHistory.values()) {
    if (history.length < 2) continue;
    history.sort((a, b) => b.date - a.date || a.score.pp! - b.score.pp!);
    let best = -Infinity;
    for (const row of history) {
      row.improved = best > row.score.pp!;
      best = Math.max(best, row.score.pp!);
    }
  }
  const dismissedMaps = new Set(
    options.list.dismissed.map((key) => projectedKey(key, activeLinks)?.map),
  );
  const attemptsByMap = new Map<string, { rows: ScoredAttempt[]; latest: number }>();
  const manual = options.list.maxStars;
  const manualLimit = manual !== null && Number.isFinite(manual) && manual > 0 ? manual : null;
  const struggling = new Set<string>();
  for (const [key, recent] of recentAttempts)
    if (recent.struggles.filter((date) => date > recent.lastClose).length >= 2) struggling.add(key);
  for (const row of closePlays) {
    if (
      struggling.has(row.exact) ||
      pinnedMaps.has(row.map) ||
      dismissedMaps.has(row.map) ||
      completed.has(options.list.anyMods ? row.map : row.exact)
    )
      continue;
    const band = bands.get(row.group)!;
    const ceiling = Math.min(band.ceiling ?? Infinity, manualLimit ?? Infinity);
    // A goal can rank sparse histories using observed play quality alone.
    // Keep the legacy FC report's requirement for a measured or manual limit.
    if ((!options.goal && !Number.isFinite(ceiling)) || row.score.stars! > ceiling) continue;
    const entry = attemptsByMap.get(row.map);
    if (entry) {
      entry.rows.push(row);
      entry.latest = Math.max(entry.latest, row.date);
    } else {
      attemptsByMap.set(row.map, { rows: [row], latest: row.date });
    }
  }

  const available: (RetrySuggestion & { rank: number })[] = [];
  for (const { rows, latest } of attemptsByMap.values()) {
    const attempts = new Map<string, number>();
    for (const row of rows) attempts.set(row.exact, (attempts.get(row.exact) ?? 0) + 1);
    let best: (RetrySuggestion & { rank: number }) | undefined;
    for (const { score, date, group, exact, improved } of rows) {
      if (improved) continue;
      const band = bands.get(group)!;
      const ceiling = Math.min(band.ceiling ?? Infinity, manualLimit ?? Infinity);
      const repeat = attempts.get(exact)!;
      const freshness = Math.max(0, 1 - (options.now - date) / (365 * day));
      const gain =
        options.goal !== 'ss' && score.fcPp !== null && score.pp !== null
          ? Math.min(Math.max(score.fcPp - score.pp, 0), retryRules.gainCap) / retryRules.gainCap
          : 0;
      const fit = Math.max(0, 1 - (ceiling - score.stars!) / 1.5);
      const precision = Math.max(0, ((score.accuracy ?? 90) - 90) / 10);
      const combo = score.maxCombo ? Math.min(1, score.combo / score.maxCombo) : 0;
      const rank =
        Math.min(repeat, retryRules.repeatCap) +
        (3 - score.misses) * 0.75 +
        freshness +
        gain * 0.4 +
        fit +
        precision +
        combo * 0.5;
      if (!best || rank > best.rank || (rank === best.rank && score.id < best.score.id)) {
        best = {
          score,
          attempts: repeat,
          lastPlayed: new Date(latest).toISOString(),
          ceiling: Number.isFinite(ceiling) ? ceiling : null,
          manualLimit:
            manualLimit !== null && (band.ceiling === null || manualLimit <= band.ceiling),
          rank,
        };
      }
    }
    if (best) available.push(best);
  }

  return {
    bands: [...bands.values()].sort((a, b) => b.maps - a.maps || a.label.localeCompare(b.label)),
    suggestions: available
      .sort(
        (a, b) =>
          b.rank - a.rank ||
          b.lastPlayed.localeCompare(a.lastPlayed) ||
          a.score.id.localeCompare(b.score.id),
      )
      .map(({ rank: _, ...suggestion }) => suggestion),
    pins,
  };
}
