import assert from 'node:assert/strict';
import { test } from 'node:test';
import { ScoreStore, criteria, defaultFilters, type Query, type Score } from '../src/index.ts';
import { demoScores } from '../src/demo.ts';

const key = { id: 'collection-a', revision: 'r1', label: 'Practice · osu!stable', exclude: false };
const first = '00000000000000000000000000000001';
const second = '000000000000000000000000000000af';
const last = 'ffffffffffffffffffffffffffffffff';
const bytes = (...hashes: string[]) => Uint8Array.from(Buffer.from(hashes.join(''), 'hex')).buffer;
const base = demoScores()[0]!;
const score = (id: string, mapHash: string, pp: number, other?: Partial<Score>): Score => ({
  ...base,
  id,
  mapHash,
  pp,
  player: 'Rin',
  ...other,
});
const rows = [
  score('stable', first, 20),
  score('lazer', first, 40, { source: 'lazer' }),
  score('merged', second.toUpperCase(), 30, { sources: ['stable', 'lazer'] }),
  score('other-revision', '000000000000000000000000000000ae', 50),
  score('missing', '', 60),
  score('bad', '0000000000000000000000000000001z', 70),
  score('other-player', last, 80, { player: 'Noa' }),
];
const query: Query = {
  requestId: 1,
  filters: { ...defaultFilters, player: 'name:rin', collection: key },
  page: 0,
  size: 2,
  metric: 'pp',
  bucket: 'month',
  unique: false,
  progression: true,
};
const loaded = () => {
  const store = new ScoreStore();
  store.closed(rows);
  store.setCollection(bytes(first, second, last), key.id, key.revision, 3);
  return store;
};

test('exact revision membership precedes paging, best per map, progress and CSV export', () => {
  const store = loaded();
  const firstPage = store.query(query);
  assert.deepEqual(firstPage.ids, ['lazer', 'merged']);
  assert.equal(firstPage.total, 3);
  assert.equal(firstPage.maps, 2);
  assert.equal(firstPage.coverage[0]?.count, 3);
  assert.equal(firstPage.points[0]?.value, 30);
  const next = store.query({ ...query, page: 1 });
  assert.deepEqual(next.ids, ['stable']);
  assert.equal(next.points, firstPage.points);
  assert.equal(store.rank(query.filters, 'stable'), 2);
  assert.equal(store.rank(query.filters, 'other-revision'), -1);
  assert.equal(store.export(query.filters, null, false).count, 3);
  assert.doesNotMatch(store.export(query.filters, null, false).csv, /"other-revision"/);
  const filter = (overrides: Partial<Query['filters']>) =>
    store.query({ ...query, size: 10, filters: { ...query.filters, ...overrides } }).ids;
  assert.deepEqual(filter({ bestPerMap: true }), ['lazer', 'merged']);
  assert.deepEqual(filter({ includeStable: false }), ['lazer', 'merged']);
  assert.deepEqual(filter({ includeLazer: false }), ['merged', 'stable']);
  assert.deepEqual(filter({ player: '' }), ['other-player', 'lazer', 'merged', 'stable']);
  assert.deepEqual(filter({ minPp: 31 }), ['lazer']);
  assert.deepEqual(filter({ collection: { ...key, exclude: true } }), [
    'bad',
    'missing',
    'other-revision',
  ]);
  assert.deepEqual(criteria(query.filters, 'All plays'), [
    { label: 'In Practice · osu!stable', patch: { collection: null } },
  ]);
});

test('an absent, replaced or malformed collection cannot broaden saved filters, even exclusions', () => {
  const store = loaded();
  for (const collection of [
    { ...key, id: 'same-name' },
    { ...key, revision: 'r2', exclude: true },
  ]) {
    const filters = { ...query.filters, collection };
    assert.throws(() => store.query({ ...query, filters }), /unavailable/);
    assert.throws(() => store.export(filters, null, false), /unavailable/);
    assert.throws(() => store.rank(filters, 'stable'), /unavailable/);
  }
  for (const [data, count] of [
    [new ArrayBuffer(15), 1],
    [bytes(first), 0],
    [bytes(first, first), 2],
    [bytes(last, first), 2],
    [new ArrayBuffer(0), 2_000_001],
  ] as const) {
    assert.throws(() => store.setCollection(data, key.id, 'r2', count), /collection/);
  }
  assert.equal(store.query(query).total, 3);
  store.setCollection(bytes(), key.id, 'r2', 0);
  assert.throws(() => store.query(query), /unavailable/);
  const filters = { ...query.filters, collection: { ...key, revision: 'r2' } };
  assert.equal(store.query({ ...query, filters }).total, 0);
  assert.equal(
    store.query({
      ...query,
      filters: { ...filters, collection: { ...filters.collection, exclude: true } },
    }).total,
    6,
  );
  store.closed(rows);
  assert.throws(() => store.query({ ...query, filters }), /unavailable/);
});

test('membership follows corrected hashes and scopes both sides of a player comparison', () => {
  const store = loaded();
  const options = {
    left: 'name:rin',
    right: 'name:noa',
    mode: '0',
    page: 0,
    size: 10,
    search: '',
    includeUnmatched: true,
  };
  assert.equal(store.compare({ ...options, collection: key }).total, 3);
  assert.equal(store.compare({ ...options, collection: { ...key, exclude: true } }).total, 2);
  store.patch([], [score('other-player', first, 80, { player: 'Noa' })], 'lazer');
  assert.equal(store.compare({ ...options, collection: key }).shared, 1);
  store.patch([], [score('lazer', 'not-a-hash', 40)], 'lazer');
  assert.equal(store.query(query).total, 2);
});
