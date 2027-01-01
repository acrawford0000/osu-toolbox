import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  ScoreStore,
  defaultFilters,
  findRetryPin,
  pinRetry,
  playerKey,
  retryScope,
  validNameLink,
  type Query,
  type Score,
} from '../src/index.ts';
import { demoScores } from '../src/demo.ts';

const base = demoScores()[0]!;
const rows: Score[] = [
  { ...base, id: 'a', player: 'Earlier', pp: 90 },
  { ...base, id: 'b', player: 'EARLIER', pp: 91 },
  { ...base, id: 'c', player: 'Rin', playerId: 42, pp: 60 },
  { ...base, id: 'd', player: 'Known', playerId: 42, pp: 70 },
  { ...base, id: 'e', player: 'Other', playerId: 99, pp: 50 },
  { ...base, id: 'f', player: 'First', pp: 80 },
];
const link = { from: 'name:earlier', to: 'id:42' };
const snapshot = (scores = rows) =>
  new TextEncoder().encode(
    JSON.stringify({
      scores,
      playerAccounts: [{ id: 42, name: 'Current', aliases: ['Known', 'Rin'] }],
    }),
  ).buffer;
const query: Query = {
  requestId: 1,
  filters: { ...defaultFilters, player: 'id:42' },
  metric: 'pp',
  page: 0,
  size: 12,
  bucket: 'month',
  unique: false,
  progression: true,
};

test('local links combine player filters, attempts, progression, search and comparisons without changing originals', () => {
  const store = new ScoreStore();
  const { summary } = store.load(snapshot());
  assert.equal(summary.players.length, 4);
  const compare = {
    left: 'id:42',
    right: 'id:99',
    mode: '0',
    search: '',
    includeUnmatched: false,
    page: 0,
    size: 10,
  };
  assert.equal(store.compare(compare).rows[0]!.a?.pp, 70);
  assert.equal(store.query(query).total, 2);
  const linked = store.setNameLinks([link, { from: 'name:first', to: 'id:42' }]);
  assert.deepEqual(
    linked.players.map((p) => [p.label, p.count]),
    [
      ['Current', 5],
      ['Other', 1],
    ],
  );
  assert.equal(store.compare(compare).rows[0]!.a?.pp, 91);
  assert.equal(store.attempts('a', false, 0, 10).total, 5);
  assert.equal(store.query(query).points[0]?.count, 5);
  for (const search of ['earlier', 'Current', 'Known']) {
    assert.equal(store.query({ ...query, filters: { ...query.filters, search } }).total, 5);
  }
  assert.equal(store.query({ ...query, unique: true }).points[0]?.count, 1);
  assert.deepEqual(store.query({ ...query, filters: { ...query.filters, bestPerMap: true } }).ids, [
    'b',
  ]);
  assert.equal(store.rank(query.filters, 'a'), 1);
  assert.match(store.export(query.filters, null, false).csv, /"Earlier",""/);
  const [legacy] = store.lookup(['a']);
  assert.equal(legacy?.playerId, undefined);
  assert.equal(legacy?.player, 'Earlier');
  assert.equal(playerKey(legacy!), 'id:42');
  store.patch([], [{ ...rows[0]!, pp: 105, player: 'Someone', playerId: 99 }], 'lazer');
  assert.equal(store.query(query).rows[0]?.pp, 105);
  store.setNameLinks([]);
  assert.deepEqual(store.lookup(['a'])[0], {
    ...rows[0],
    pp: 105,
    playerAliases: undefined,
    playerId: undefined,
    sources: undefined,
    artistRomanized: undefined,
    titleReading: undefined,
    titleRomanized: undefined,
  });
  assert.equal(store.query(query).total, 2);
  assert.equal(store.compare(compare).rows[0]!.a?.pp, 70);
  assert.equal(store.attempts('a', false, 0, 10).total, 2);
});

test('manual groups can span account IDs without changing the identity of a play', () => {
  const store = new ScoreStore();
  const first = { from: 'id:42', to: 'name:first' };
  const links = [first, { from: 'id:99', to: 'name:first' }];
  const { summary } = store.load(snapshot(), undefined, links);
  assert.ok(summary.nameLinks.every((link) => !link.problem));
  assert.equal(
    store.query({ ...query, filters: { ...query.filters, player: 'name:first' } }).total,
    4,
  );
  const direct = [{ from: 'id:99', to: 'id:42' }];
  assert.equal(store.setNameLinks(direct).nameLinks[0]!.problem, '');
  assert.equal(store.query(query).total, 3);
  const [other] = store.lookup(['e']);
  assert.equal(playerKey(other!), 'id:42');
  assert.equal(other?.player, 'Other');
  assert.equal(other?.playerId, 99);
  assert.match(store.export(query.filters, null, false).csv, /"Other","99"/);
  assert.equal(store.attempts('e', false, 0, 10).total, 3);
  store.load(snapshot(), undefined, direct);
  assert.equal(store.query(query).total, 3);
  store.setNameLinks([]);
  assert.equal(playerKey(store.lookup(['e'])[0]!), 'id:99');
  assert.equal(store.attempts('e', false, 0, 10).total, 1);
});

test('a rescan never transfers a link to another key just because its name matches', () => {
  const store = new ScoreStore();
  store.load(snapshot());
  const first = { from: 'id:42', to: 'name:first' };
  store.setNameLinks([first]);
  const assigned = store.identity({ accounts: [], assignments: [['f', 99]] }, 'id:42');
  assert.match(assigned.nameLinks[0]!.problem, /no longer/);
  assert.equal(playerKey(store.lookup(['f'])[0]!), 'id:99');
  assert.equal(store.query(query).total, 2);
  const rescanned = rows.map((row) =>
    ['a', 'b'].includes(row.id) ? { ...row, playerId: 99 } : row,
  );
  const next = store.load(snapshot(rescanned), undefined, [link]);
  assert.ok(next.summary.nameLinks[0]?.problem);
  assert.equal(store.query(query).total, 2);
  assert.equal(store.attempts('a', false, 0, 10).total, 3);
});

test('links are reversible, keep retry goals scoped and never transfer to samples or read-only imports', () => {
  const store = new ScoreStore();
  const linked = store.load(snapshot(), undefined, [link]).summary;
  const [older, current] = store.lookup(['a', 'c']);
  const lists = pinRetry({}, older!, false);
  const original = retryScope('name:earlier', '0', false);
  assert.equal(findRetryPin(lists, current!, false, linked.nameLinks)?.scope, original);
  assert.equal(findRetryPin(lists, older!, true, linked.nameLinks), undefined);
  const both = pinRetry(lists, current!, false);
  assert.equal(
    findRetryPin(both, current!, false, linked.nameLinks)?.scope,
    retryScope('id:42', '0', false),
  );
  assert.equal(findRetryPin(both, older!, false, linked.nameLinks)?.scope, original);
  store.setNameLinks([]);
  assert.equal(findRetryPin(lists, rows[2]!, false, []), undefined);
  assert.equal(findRetryPin(lists, rows[0]!, false, [])?.scope, original);
  store.setNameLinks([link]);
  const projected = store.lookup(rows.map((s) => s.id));
  assert.equal(store.closed(projected).players.length, 4);
  assert.equal(playerKey(store.lookup(['a'])[0]!), 'name:earlier');
  assert.throws(() => store.setNameLinks([link]), /Open imported scores/);
  assert.equal(store.sample(true).nameLinks.length, 0);
  assert.throws(() => store.setNameLinks([link]), /Open imported scores/);
});

test('bad settings, duplicate links, chains and empty libraries cannot redirect scores', () => {
  const store = new ScoreStore();
  assert.equal(validNameLink({ from: 'name:', to: 'id:42' }), false);
  assert.equal(validNameLink({ from: 'name:earlier', to: 'name:earlier' }), false);
  const empty = store.load(snapshot([]), undefined, [link]).summary;
  assert.equal(empty.players.length, 0);
  assert.ok(empty.nameLinks[0]!.problem);
  const links = [
    link,
    link,
    { from: 'id:42', to: 'name:first' },
    { from: 'name:first', to: 'name:earlier' },
  ];
  const grouped = store.load(snapshot(), undefined, links).summary;
  assert.equal(grouped.nameLinks.filter((l) => !l.problem).length, 1);
  assert.equal(grouped.players.length, 3);
  assert.equal(store.query(query).total, 4);
});
