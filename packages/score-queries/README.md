# @osu-toolbox/score-queries

Headless TypeScript operations for the full Score Explorer engine output. This package has no runtime dependencies. It accepts trusted, typed `Library` and `ScanResult` objects or the corresponding UTF-8 JSON buffer from the native engine. The reduced cache viewer projection lacks fields these queries need, including map hashes, identity and map availability.

```ts
import { ScoreStore, defaultFilters } from '@osu-toolbox/score-queries';

const history = new ScoreStore();
history.sample(true); // Synthetic data. Use history.load(buffer) for a native snapshot.
const page = history.query({
  requestId: 1,
  filters: { ...defaultFilters, sort: 'date' },
  page: 0,
  size: 36,
  metric: 'pp',
  bucket: 'month',
  unique: false,
  progression: false,
});
```

## Ownership and reuse

- Use one `ScoreClient` per browser host for large histories. It starts a module worker. `await client.request('load', buffer)` transfers and detaches the buffer. `await client.request('query', query)` returns the requested rows and whole-result aggregates. Use `requestId` to discard stale results. Call `client.close()` when the host is finished.
- Use `ScoreStore` directly in a background thread or tests. It owns loaded objects and returns references. Treat them as read-only. Update through `load`, `identity` and `patch` so cached results and player indexes stay consistent. Failed decoding and duplicate IDs leave the previous history intact.
- Page changes reuse the latest filtered order and aggregates. The store indexes score IDs, caches comparison groups, parses each distinct mod configuration once at load, and memoizes score mod settings. It supplies attempt references across pages, period statistics, retry suggestions and CSV export.
- Request `scoreMap(estimated)` once per history, gameplay tag update or estimate setting. Its `ids` array maps every point to a canonical play. `mapMatches(filters)` and `mapAttempts(id)` return newest-first indices into that array. Use `lookup` with just the selected or visible IDs. Filters leave the point coordinates intact, and attempts cover all mods for the same player, revision and played mode.
- The host supplies storage to `readRetryLists`, `writeRetryLists` and `updateLinkedSearches`. Account preview and reassignment operate on supplied data. Native account writes, source selection and UI state belong to the host. Query results can include private data. Keep them local.

## Provenance and checks

Adapted from [Score Explorer d4c00c2](https://github.com/acrawford0000/osu-score-explorer/tree/d4c00c27cd1f25ef6381ce60372a4c1c0f4d4a8c/src/lib) under [GPL-3.0](../../licenses/GPL-3.0.txt). The migrated files cover model, query, comparison, exploration, account links, retry, worker, client, store and synthetic sample data. The corresponding [upstream tests](https://github.com/acrawford0000/osu-score-explorer/tree/d4c00c27cd1f25ef6381ce60372a4c1c0f4d4a8c/tests) and co-located player and retry tests use `node:test` here. Changes include explicit storage injection, type-safe paging results, worker method checks, failed-load recovery and calendar boundary handling.

Run `pnpm --filter @osu-toolbox/score-queries check` and `pnpm --filter @osu-toolbox/score-queries test` in the workspace with Node 24 or later. Tests include a real worker thread with a minimal message transport adapter. No installation or live data is required for the synthetic fixtures.
