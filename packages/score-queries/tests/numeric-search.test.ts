import assert from 'node:assert/strict';
import { test } from 'node:test';
import { demoScores } from '../src/demo.ts';
import {
  defaultFilters,
  filterScores,
  numericSearchValue,
  parsePlayedSearch,
  matchesPlayed,
  setNumericSearchValue,
  validNumericSearchValue,
  ScoreStore,
  type Score,
} from '../src/index.ts';
import { prepareComparison } from '../src/comparison.ts';

const play: Score = {
  ...demoScores()[0]!,
  artist: 'Twilight',
  stars: 5.25,
  mapStats: { ar: 10, od: 9, cs: 4, hp: 6 },
  pp: 200,
  accuracy: 98.5,
  misses: 0,
  n100: 2,
  n50: 1,
};

test('text, numeric ranges and menu limits must all match the same play', () => {
  const rows = [
    play,
    { ...play, id: 'lower', stars: 5 },
    { ...play, id: 'upper', stars: 6 },
    { ...play, id: 'other map', mapStats: { ...play.mapStats!, ar: 9 } },
    { ...play, id: 'other artist', artist: 'Morning' },
    { ...play, id: 'over budget', pp: 201 },
  ];
  const search = 'TWILIGHT stars>5 stars<6 OD=9 ar=10 cs!=5 hp>=6 acc>=98.5 misses=0 non300<=3';
  assert.deepEqual(filterScores(rows, { ...defaultFilters, search, maxPp: 200 }), [play]);
  assert.deepEqual(filterScores(rows, { ...defaultFilters, search, maxStars: 5 }), []);
  assert.deepEqual(filterScores(rows, { ...defaultFilters, search: 'stars>=6' }), [rows[2]]);
});

test('unknown metadata never satisfies a numeric comparison, including inequality', () => {
  const missing = { ...play, mapStats: undefined, pp: null, stars: null, accuracy: null };
  for (const search of ['od!=0', 'ar<10', 'stars<=5', 'pp=0', 'acc>=0']) {
    assert.deepEqual(filterScores([missing], { ...defaultFilters, search }), [], search);
  }
  const literal = { ...missing, title: 'OD=abc original=42 stars>' };
  assert.deepEqual(filterScores([literal], { ...defaultFilters, search: literal.title }), [
    literal,
  ]);
});

test('editing a numeric menu field preserves unrelated words and comparisons', () => {
  const initial = 'Rain AR>=8 od=9 ar<10';
  assert.equal(numericSearchValue(initial, 'ar'), '>=8');
  assert.equal(setNumericSearchValue(initial, 'ar', '9.5'), 'Rain od=9 ar=9.5');
  assert.equal(setNumericSearchValue(initial, 'ar', ''), 'Rain od=9');
  for (const invalid of ['>=', '1e500', '0x10', '9 pp>1', 'Infinity', '3.5.2']) {
    assert.equal(validNumericSearchValue(invalid), false);
    assert.equal(setNumericSearchValue(initial, 'ar', invalid), initial);
  }
});

test('score map and comparison use the same predicates on one attempt at a time', () => {
  const other = { ...play, id: 'other', stars: 3, pp: 400 };
  const store = new ScoreStore();
  store.load(new TextEncoder().encode(JSON.stringify({ scores: [play, other] })).buffer);
  const search = 'twilight ar=10 stars>5';
  assert.deepEqual(
    store.mapMatches({ search, mode: '', player: '', estimated: true }),
    Uint32Array.of(0),
  );
  const rows = [{ key: 'map', a: play, b: other }];
  assert.equal(
    prepareComparison(rows, { search: 'stars>5 pp>300', includeUnmatched: true }).rows.length,
    0,
  );
});

test('AR and OD use the recorded speed and difficulty settings, stars stay calculator-owned', () => {
  const base = { ...play, mapStats: { ar: 9, od: 8, cs: 4, hp: 6 }, mods: 0 };
  const rows = [
    base,
    { ...base, mods: 64 },
    { ...base, mods: 512 | 64 },
    { ...base, mods: 16 },
    { ...base, mods: 2 },
    {
      ...base,
      mods: 0,
      modsJson:
        '[{"acronym":"DT","settings":{"speed_change":1.25}},{"acronym":"DA","settings":{"approach_rate":10}}]',
    },
    { ...base, mods: 64, modsJson: '[{"acronym":"WU"}]' },
    { ...base, mapStats: undefined },
    { ...base, mods: 64, stars: null },
    { ...base, mods: 64, modsJson: '[]' },
  ];
  const search = (search: string) => filterScores(rows, { ...defaultFilters, search });
  assert.deepEqual(search('ar>10 stars>5'), [rows[1], rows[2], rows[5]]);
  assert.deepEqual(search('ar>10.3 AR<10.34 od>9.5'), [rows[1], rows[2], rows[8]]);
  assert.deepEqual(search('cs>5 ar=10 hp>8'), [rows[3]]);
  assert.deepEqual(search('cs=2 od=4 hp=3'), [rows[4]]);
  assert.deepEqual(search('ar>10.5'), [rows[5]]);
  assert.equal(search('sr=5.25').length, rows.length - 1);
  assert.equal(search('ar!=9').length, 6);
  assert.equal(base.mapStats.ar, 9);
});

test('replay comparisons split from words, canonicalize aliases and reject missing values', () => {
  const { query, comparisons } = parsePlayedSearch(
    'Blue HD ＡＲ＞１０ sr>=6 star<7 stars!=6.25 od=abc pp>200',
  );
  assert.equal(query, 'Blue HD od=abc pp>200');
  assert.equal(numericSearchValue('sr>=6', 'stars'), '>=6');
  assert.equal(setNumericSearchValue('Blue sr>=6 star<7', 'stars', '==6'), 'Blue stars==6');
  const played = { ar: 10.333, od: 9, hp: 5, cs: 4 };
  assert.equal(matchesPlayed({ stars: 6, played }, comparisons), true);
  assert.equal(matchesPlayed({ stars: 7, played }, comparisons), false);
  assert.equal(matchesPlayed({ stars: 6.25, played }, comparisons), false);
  assert.equal(matchesPlayed({ stars: 6, played: { ...played, ar: 10 } }, comparisons), false);
  assert.equal(matchesPlayed({ stars: null, played }, comparisons), false);
  assert.equal(matchesPlayed({ stars: 6 }, comparisons), false);
});

test('decimal boundaries and invalid recorded settings agree with native replay search', () => {
  const base = { ...play, mapStats: { ar: 9.1, od: 8.3, cs: 4.2, hp: 6.1 } };
  const invalid = [
    'bad',
    '[{"acronym":"NC"},{"acronym":"DT"}]',
    '[{"acronym":"DT","settings":1}]',
    JSON.stringify(Array(65).fill({ acronym: 'HD' })),
  ];
  const rows = [base, ...invalid.map((modsJson) => ({ ...base, modsJson }))];
  assert.deepEqual(
    filterScores(rows, { ...defaultFilters, search: 'ar=9.1 od=8.3 cs=4.2 hp=6.1' }),
    [base],
  );
  assert.deepEqual(filterScores(rows, { ...defaultFilters, search: 'ar>9.1' }), []);
});
