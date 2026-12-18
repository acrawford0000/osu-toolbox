// Adapted from osu! Score Explorer d4c00c2 (GPL-3.0-only). See THIRD_PARTY_NOTICES.md.
import type { CollectionIndex } from './collection.ts';
import type { PatternIndex } from './patterns.ts';
import {
  resultsFor,
  type Drill,
  trends,
  type Filters,
  type Score,
  type TrendPoint,
} from './model.ts';

export type Query = {
  requestId: number;
  filters: Filters;
  page: number;
  size: number;
  metric: 'stars' | 'pp' | 'accuracy';
  bucket: 'month' | 'year';
  unique: boolean;
  progression: boolean;
  drill?: Drill | null;
};
export type QueryResult = {
  requestId: number;
  total: number;
  ids: string[];
  rows: Score[];
  maps: number;
  fcs: number;
  years: string[];
  points: TrendPoint[];
  coverage: ReturnType<typeof periodCoverage>;
};
// Keep the saved-library summary alongside the per-metric trends. Group only
// actual periods, including plays where both accuracy and PP are unavailable.
export function periodCoverage(scores: Score[], bucket: Query['bucket']) {
  const groups = new Map<
    string,
    {
      period: string;
      count: number;
      known: number;
      ppKnown: number;
      best: number | null;
      sum: number;
      fc: number;
    }
  >();
  for (const score of scores) {
    const period = score.date.slice(0, bucket === 'month' ? 7 : 4);
    let item = groups.get(period);
    if (!item) {
      item = { period, count: 0, known: 0, ppKnown: 0, best: null, sum: 0, fc: 0 };
      groups.set(period, item);
    }
    item.count++;
    if (score.accuracy !== null) {
      item.known++;
      item.sum += score.accuracy;
    }
    if (score.fc) item.fc++;
    if (score.pp !== null) {
      item.ppKnown++;
      item.best = Math.max(item.best ?? 0, score.pp);
    }
  }
  return [...groups.values()]
    .sort((a, b) => b.period.localeCompare(a.period))
    .map(({ sum, ...row }) => ({ ...row, average: row.known ? sum / row.known : null }));
}
// Keep just the latest filtered order. The array points into worker-owned
// scores, so changing pages doesn't filter, sort or recalculate totals.
export function prepareQuery(
  scores: Score[],
  query: Query,
  collection?: CollectionIndex,
  patterns?: PatternIndex,
) {
  const filtered = resultsFor(scores, query.filters, query.drill, collection, patterns);
  return {
    filtered,
    total: filtered.length,
    maps: new Set(filtered.map((s) => s.mapHash.toLowerCase())).size,
    fcs: filtered.reduce((n, s) => n + Number(s.fc), 0),
    years: [...new Set(filtered.map((s) => s.date.slice(0, 4)))].sort(),
    coverage: query.progression ? periodCoverage(filtered, query.bucket) : [],
    points:
      query.progression && query.filters.player && query.filters.mode !== ''
        ? trends(filtered, query.metric, query.bucket, query.unique)
        : [],
  };
}

export function queryPage(view: ReturnType<typeof prepareQuery>, query: Query) {
  const { filtered, ...summary } = view;
  const rows = filtered.slice(query.page * query.size, (query.page + 1) * query.size);
  return { ...summary, requestId: query.requestId, ids: rows.map((s) => s.id), rows };
}

export function queryLibrary(
  scores: Score[],
  query: Query,
  collection?: CollectionIndex,
  patterns?: PatternIndex,
): QueryResult {
  return queryPage(prepareQuery(scores, query, collection, patterns), query);
}
