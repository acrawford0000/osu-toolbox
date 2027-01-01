import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  defaultFilters,
  pinRetry,
  readRetryLists,
  ScoreStore,
  trends,
  writeRetryLists,
  type Query,
} from '@osu-toolbox/score-queries';
import { demoScores } from '../src/demo.ts';

test('worker title aliases survive calculations without changing originals or CSV', () => {
  const store = new ScoreStore();
  const song = { ...demoScores()[0]!, title: '夜の歌', titleRomanized: '夜の歌' };
  const snapshot = { scores: [song], titleReadings: { 夜の歌: 'yoru no uta' } };
  const { library } = store.load(new TextEncoder().encode(JSON.stringify(snapshot)).buffer);
  assert.ok(!('titleReadings' in library));
  const rank = (search: string) => store.rank({ ...defaultFilters, search }, song.id);
  for (const term of ['夜の歌', 'yorunouta', 'Yoru NO uta', '夜 uta']) assert.equal(rank(term), 0);
  assert.equal(store.lookup([song.id])[0]?.title, song.title);
  assert.match(store.export(defaultFilters, null, true).csv, /夜の歌/);
  store.patch([], [{ ...song, pp: 250 }], 'rosu');
  assert.equal(rank('yoru'), 0);
  store.patch([{ ...song, title: 'Another song', titleRomanized: undefined }], [], 'rosu');
  assert.equal(rank('yoru'), -1);
  assert.equal(rank('夜の歌'), -1);
});

test('page navigation reuses aggregates and a new selection invalidates them', () => {
  const store = new ScoreStore();
  store.sample(true);
  const query: Query = {
    requestId: 1,
    filters: { ...defaultFilters, player: 'Sample player' },
    page: 0,
    size: 10,
    metric: 'pp',
    bucket: 'year',
    unique: false,
    progression: true,
  };
  const first = store.query(query);
  const second = store.query({ ...query, requestId: 2, page: 1 });
  assert.equal(first.points, second.points);
  assert.equal(first.years, second.years);
  assert.notDeepEqual(first.ids, second.ids);
  const changed = store.query({ ...query, filters: { ...query.filters, includeStable: false } });
  assert.notEqual(changed.points, second.points);
  assert.ok(changed.total < second.total);
});

test('progression stops at the last valid calendar month and skips invalid periods', () => {
  const score = demoScores()[0]!;
  const rows = ['9999-12-31T23:59:59Z', 'invalid', '9999-13-01'].map((date) => ({
    ...score,
    date,
  }));
  assert.deepEqual(trends(rows, 'pp', 'month', false), [
    { period: '9999-12', count: 1, value: score.pp, missing: 0 },
  ]);
  assert.deepEqual(trends(rows.slice(1), 'pp', 'year', false), []);
});

test('retry persistence uses only caller-provided storage and isolates malformed entries', () => {
  const score = demoScores()[3]!;
  const lists = pinRetry({}, score, false);
  let raw = '';
  assert.equal(
    writeRetryLists(lists, {
      setItem: (key, value) => {
        assert.equal(key, 'sx-retry-lists-v1');
        raw = value;
      },
    }),
    true,
  );
  const storage = { getItem: () => raw };
  assert.deepEqual(readRetryLists(storage), lists);
  raw = JSON.stringify({ ...lists, broken: { pins: [null] } });
  assert.deepEqual(readRetryLists(storage), lists);
  raw = '{';
  assert.deepEqual(readRetryLists(storage), {});
  assert.equal(
    writeRetryLists(lists, {
      setItem: () => {
        throw Error('quota');
      },
    }),
    false,
  );
});

test('invalid imported account IDs do not merge players or displace an existing history', () => {
  const store = new ScoreStore();
  store.sample(true);
  const invalid = { ...demoScores()[0], playerId: Number.MAX_SAFE_INTEGER + 1 };
  const load = (data: unknown) => store.load(new TextEncoder().encode(JSON.stringify(data)).buffer);
  assert.throws(() => load({ scores: [invalid] }), /identity/);
  assert.throws(() => load({ library: null }), /history/);
  assert.throws(() => load('private'), /Expected a score library/);
  assert.equal(store.lookup(['demo-17'])[0]?.id, 'demo-17');
});
