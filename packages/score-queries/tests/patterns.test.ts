import assert from 'node:assert/strict';
import { test } from 'node:test';
import { demoScores } from '../src/demo.ts';
import {
  ScoreStore,
  criteria,
  defaultFilters,
  tagLabel,
  type Query,
  type PatternEntry,
} from '../src/index.ts';

const first = 'a'.repeat(32);
const second = 'b'.repeat(32);
const third = 'c'.repeat(32);
const unknown = 'd'.repeat(32);
const jumps = 'skillset/jumps';
const streams = 'skillset/streams';
const rows = [
  [first, 'Aki', 0],
  [first.toUpperCase(), 'Aki', 0],
  [second, 'Aki', 0],
  [third, 'Noa', 0],
  [first, 'Noa', 0],
  [first, 'Aki', 1],
  [unknown, 'Aki', 0],
  [second, 'Aki', 1],
  [third, 'Aki', 2],
  [third, 'Aki', 3],
] as const;
const play = demoScores()[0]!;
const scores = rows.map(([mapHash, player, mode], index) => ({
  ...play,
  id: String(index),
  pp: 10 - index,
  mapHash,
  player,
  mode,
}));
const items: PatternEntry[] = [
  { revision: first, mode: 0, source: 'community', tags: [jumps, jumps, streams] },
  { revision: first, mode: 0, source: 'estimated', tags: ['ignored'] },
  { revision: second, mode: 0, source: 'estimated', tags: [jumps, streams] },
  { revision: third, mode: 0, source: 'community', tags: [streams] },
  { revision: second, mode: 1, source: 'community', tags: ['skillset/tech'] },
  { revision: third, mode: 2, source: 'estimated', tags: ['skillset/precision'] },
  { revision: third, mode: 3, source: 'community', tags: [streams] },
];
function loaded() {
  const store = new ScoreStore();
  store.load(new TextEncoder().encode(JSON.stringify({ scores })).buffer);
  store.setPatterns(items);
  return store;
}

test('overlap counts distinct revisions once per player and mode, including linked names', () => {
  const store = loaded();
  const summary = store.patternSummary('name:aki', 0);
  assert.equal(summary.maps, 3);
  assert.equal(summary.community, 1);
  assert.equal(summary.estimated, 1);
  assert.equal(summary.nodes.size, 2);
  assert.deepEqual(summary.nodes.get(streams)?.related.get(jumps), { community: 1, estimated: 1 });
  assert.deepEqual(summary.nodes.get(jumps)?.related.get(streams), { community: 1, estimated: 1 });
  assert.equal(summary.nodes.get(jumps)?.related.has(jumps), false);
  assert.equal(store.patternSummary('name:noa', 0).community, 2);
  assert.equal(store.patternSummary('', 0).maps, 4);
  assert.equal(store.patternSummary('name:aki', 1).community, 1);
  assert.equal(store.patternFor('5'), undefined);
  assert.equal(store.patternFor('8')?.mode, 2);
  assert.equal(store.patternFor('9')?.mode, 3);
  assert.equal(store.patternSummary('', 3).nodes.get(streams)?.community, 1);
  store.setNameLinks([{ from: 'name:noa', to: 'name:aki' }]);
  assert.deepEqual(store.patternSummary('name:aki', 0), store.patternSummary('', 0));
  assert.notEqual(tagLabel('jumps/stamina'), tagLabel('streams/stamina'));
});

test('star bands count one rating per played revision and distinguish every tag gap', () => {
  const row = {
    ...play,
    player: 'Aki',
    mode: 0,
    mods: 0,
    modsDisplay: 'NM',
    modsJson: '[]',
    date: '2026-01-01',
  };
  const unavailable = 'e'.repeat(32);
  const unsupported = 'f'.repeat(32);
  const plays = [
    { ...row, mapHash: first, stars: 2.99 },
    { ...row, mapHash: first, stars: 3, date: '2026-01-02' },
    { ...row, mapHash: first, stars: 6, date: '2026-01-03', mods: 64, modsDisplay: 'DT' },
    { ...row, mapHash: first, stars: 5, mode: 3 },
    { ...row, mapHash: second, stars: 0 },
    { ...row, mapHash: third, stars: null },
    { ...row, mapHash: unknown, stars: 6.1 },
    { ...row, mapHash: unavailable, stars: null },
    { ...row, mapHash: unsupported, stars: 1.9 },
    { ...row, mapHash: 'e'.repeat(64), stars: null, source: 'lazer' as const },
    { ...row, mapHash: second, stars: 4, mode: 1 },
    { ...row, mapHash: third, stars: 2, player: 'Noa' },
  ].map((s, i) => ({ ...s, id: String(i) }));
  function summary(input: typeof plays, mode = 0) {
    const store = new ScoreStore();
    store.load(new TextEncoder().encode(JSON.stringify({ scores: input })).buffer);
    store.setPatterns(
      [{ revision: second, mode: 0, source: 'estimated', tags: [jumps] }],
      [
        [first, 0, 'lowConfidence'],
        [third, null, 'pending'],
        [unknown, 0, 'pending'],
        [unavailable, null, 'unavailable'],
        [unsupported, 0, 'unsupported'],
      ],
    );
    return store.patternSummary('name:aki', mode);
  }
  const result = summary(plays);
  assert.deepEqual(result, summary([...plays].reverse()));
  assert.deepEqual(result.total, {
    label: 'Total',
    played: 7,
    untagged: 6,
    lowConfidence: 1,
    pending: 2,
    unavailable: 1,
    unsupported: 1,
    unresolved: 1,
    converted: 0,
  });
  assert.deepEqual(
    result.bands.map((b) => [b.label, b.played, b.untagged]),
    [
      ['<1', 1, 0],
      ['1–<2', 1, 1],
      ['3–<4', 1, 1],
      ['6+', 1, 1],
      ['Unknown', 3, 3],
    ],
  );
  assert.equal(result.bands[2]?.lowConfidence, 1);
  assert.equal(summary(plays, 3).total.converted, 1);
  assert.equal(summary(plays, 1).total.converted, 1);
});

test('tag filtering composes with search, collections, paging, ranking, progress and export', () => {
  const store = loaded();
  const pattern = { tag: jumps, estimated: true };
  const filters = { ...defaultFilters, player: 'name:aki', pattern };
  const query: Query = {
    requestId: 1,
    filters,
    page: 0,
    size: 2,
    metric: 'pp',
    bucket: 'month',
    unique: false,
    progression: true,
  };
  assert.equal(store.query(query).total, 3);
  assert.equal(store.query(query).maps, 2);
  assert.equal(store.query(query).points[0]?.count, 3);
  assert.deepEqual(store.query({ ...query, page: 1 }).ids, ['2']);
  assert.equal(store.rank(filters, '2'), 2);
  assert.equal(store.export(filters, null, false).count, 3);
  assert.equal(store.query({ ...query, filters: { ...filters, search: 'no-match' } }).total, 0);
  assert.equal(
    store.query({ ...query, filters: { ...filters, pattern: { ...pattern, estimated: false } } })
      .total,
    2,
  );
  assert.equal(store.query({ ...query, filters: { ...filters, mode: '1' } }).total, 0);
  const collection = { id: 'first', revision: 'r1', label: 'First', exclude: false };
  store.setCollection(Uint8Array.from(Buffer.from(first, 'hex')).buffer, 'first', 'r1', 1);
  assert.equal(store.query({ ...query, filters: { ...filters, collection } }).total, 2);
  assert.deepEqual(criteria(filters, '')[0]?.patch, { pattern: null });
  store.setPatterns([]);
  assert.equal(store.query(query).total, 0);
  store.closed(scores);
  assert.throws(() => store.export(filters, null, false), /unavailable/);
});
