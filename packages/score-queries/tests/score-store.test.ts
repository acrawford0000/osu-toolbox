// Adapted from osu! Score Explorer d4c00c2 (GPL-3.0-only). See THIRD_PARTY_NOTICES.md.
import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { demoScores } from '../src/demo.ts';
import { defaultFilters, playerKey, resultsFor, type Score } from '../src/model.ts';
import { type Query } from '../src/query.ts';
import { emptyRetryList, pinRetry, retryScope } from '../src/retry.ts';
import { ScoreStore } from '../src/scoreStore.ts';
import { ScoreClient } from '../src/scoreClient.ts';

const query: Query = {
  requestId: 1,
  filters: { ...defaultFilters },
  page: 0,
  size: 5,
  metric: 'pp',
  bucket: 'year',
  unique: false,
  progression: false,
};
function encode(scores: Score[], scan = false) {
  const library = { scores, engine: 'test', warnings: [], playerAccounts: [] };
  return new TextEncoder().encode(
    JSON.stringify(scan ? { library, completed: 2, errors: [], cancelled: false } : library),
  ).buffer;
}

describe('one background history per window', () => {
  it('transfers the raw buffer, correlates out-of-order replies and cleans up pending work', async () => {
    const messages: { id: number; args: unknown[] }[] = [];
    class FakeWorker {
      onmessage?: (event: { data: unknown }) => void;

      postMessage(value: (typeof messages)[number], transfer: Transferable[]) {
        messages.push(structuredClone(value, { transfer }));
      }
      terminate() {}
    }
    const instance = new FakeWorker();
    const client = new ScoreClient(instance as unknown as Worker);
    const bytes = encode(demoScores());
    const load = client.request('load', bytes);
    assert.equal(bytes.byteLength, 0);
    const page = client.request('query', query);
    assert.ok(messages[0]!.args[0] instanceof ArrayBuffer);
    assert.deepEqual(messages[1]!.args, [query]);
    instance.onmessage!({ data: { id: messages[1]!.id, value: 'page' } });
    instance.onmessage!({ data: { id: messages[0]!.id, value: 'summary' } });
    assert.equal(await load, 'summary');
    assert.equal(await page, 'page');
    const pending = client.request('lookup', ['unknown']);
    client.close();
    await assert.rejects(pending, /worker stopped/);
  });

  it('keeps the full snapshot out of replies and returns only the requested rows', () => {
    const store = new ScoreStore();
    const scores = demoScores();
    const initial = store.load(encode(scores));
    assert.ok(!('scores' in initial.library));
    assert.equal(initial.summary.count, scores.length);
    assert.equal(initial.summary.names.get('sample player')?.count, scores.length);
    assert.deepEqual(initial.summary.players[0]!.names, ['Sample player']);
    assert.ok(!JSON.stringify(initial).includes('demo-'));
    const expected = resultsFor(scores, query.filters);
    for (const page of [0, 4, 19]) {
      const result = store.query({ ...query, page, requestId: page + 1 });
      assert.deepEqual(result.rows, expected.slice(page * 5, page * 5 + 5));
      assert.equal(result.total, scores.length);
      assert.equal(result.requestId, page + 1);
    }
    assert.deepEqual(store.lookup(['demo-94', 'unknown', 'demo-1']), [scores[94], scores[1]]);
    assert.equal(store.export(query.filters, null, true).count, scores.length);
    const byName = (search: string) =>
      store.query({ ...query, filters: { ...query.filters, search } }).ids;
    assert.deepEqual(byName('謳'), byName('uta'));
    assert.ok(byName('uta').length > 0);
    const trend = store.query({
      ...query,
      progression: true,
      filters: { ...query.filters, player: playerKey(scores[0]!) },
    });
    assert.ok(trend.points.length > 1);
    const drill = { period: trend.points[0]!.period, metric: query.metric, unique: false };
    assert.equal(
      store.query({ ...query, drill }).rows.every((s) => s.date.startsWith(drill.period)),
      true,
    );
    assert.deepEqual(store.query(query).points, []);
  });

  it('invalidates sorted results, grouping and counts after patches, scans and sample switches', () => {
    const store = new ScoreStore();
    const first = {
      ...demoScores()[0]!,
      pp: null,
      stars: null,
      playerId: 42,
      sources: ['stable', 'lazer'] as Score['sources'],
    };
    const second = { ...first, id: 'other', playerId: 99, pp: 123 };
    store.load(encode([first, second]));
    const comparison = {
      left: 'id:42',
      right: 'id:99',
      mode: '0',
      search: '',
      includeUnmatched: false,
      page: 0,
      size: 1,
    };
    assert.equal(store.compare(comparison).rows[0]!.a?.pp, null);
    assert.equal(store.query(query).rows[0]!.id, 'other');
    const update = { ...first, stars: 6, pp: 200, playerId: 999, calculationVersion: 'lazer-2026' };
    const name = { ...first, title: 'Restored metadata' };
    assert.deepEqual(store.patch([name], [update], 'lazer'), { changed: true, rated: 1 });
    assert.partialDeepStrictEqual(store.query(query).rows[0], {
      id: first.id,
      title: name.title,
      pp: 200,
      playerId: 42,
      sources: first.sources,
    });
    assert.equal(store.compare(comparison).rows[0]!.a?.pp, 200);
    assert.equal(store.patch([], [{ ...update, pp: 1 }], 'rosu').rated, 1);
    assert.equal(store.lookup([first.id])[0]!.pp, 200);
    store.identity({ accounts: [], assignments: [[first.id, 88]] }, 'id:42');
    assert.equal(store.compare(comparison).total, 0);
    const scan = store.load(encode([second], true));
    assert.equal(scan.completed, 2);
    assert.deepEqual(store.query(query).ids, ['other']);
    assert.deepEqual(store.lookup([first.id]), []);
    store.sample(true);
    assert.deepEqual(store.lookup(['other']), []);
    store.sample(false);
    assert.equal(store.query(query).total, 0);
  });

  it('keeps attempt references beyond the current page and follows account changes', () => {
    const store = new ScoreStore();
    const source = demoScores()[0]!;
    const rows = Array.from({ length: 40 }, (_, i) => ({
      ...source,
      id: 'score-' + i,
      date: new Date(i * 86400000).toISOString(),
      pp: i,
    }));
    store.load(encode(rows));
    const history = store.attempts('score-39', false, 1, 10, 'score-0');
    assert.equal(history.reference?.id, 'score-0');
    assert.equal(history.references.previous?.id, 'score-38');
    assert.equal(history.rows.length, 10);
    assert.equal(history.total, 40);
    const linked = store.load(encode(rows.map((row) => ({ ...row, playerId: 42 }))), {
      player: playerKey(source),
      lists: pinRetry({}, rows[0]!, false),
      searches: JSON.stringify([{ filters: { player: playerKey(source) } }]),
    }).linked!;
    assert.equal(linked.player, 'id:42');
    assert.equal(JSON.parse(linked.searches!)[0]!.filters.player, 'id:42');
    const list = linked.lists[retryScope('id:42', '0', false)]!;
    assert.equal(list.pins[0]!.scoreId, 'score-0');
    assert.equal(
      store.retry({
        player: 'id:42',
        mode: '0',
        sample: false,
        list: { ...emptyRetryList, pins: list.pins },
        now: Date.now(),
      }).pins.length,
      1,
    );
  });
});
