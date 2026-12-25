import assert from 'node:assert/strict';
import { test } from 'node:test';
import { demoScores } from '../src/demo.ts';
import {
  defaultFilters,
  filterScores,
  numericSearchValue,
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
