import assert from 'node:assert/strict';
import { test } from 'node:test';
import { demoScores } from '../src/demo.ts';
import { ScoreStore } from '../src/scoreStore.ts';

test('nearby matches exact account IDs even when linked in either direction', () => {
  const store = new ScoreStore();
  const center = Date.parse('2026-01-02T00:00:00Z');
  const times = [
    '2026-01-01T23:59:59Z',
    '2026-01-02T01:00:01+01:00',
    '2026-01-02T00:00:00',
    'bad',
    '2026-01-01T23:59:58.999Z',
    '2026-01-02T00:00:01.001Z',
  ];
  const scores = demoScores().map((s, i) => ({
    ...s,
    player: 'Same',
    playerId: i < 6 ? 42 : i % 2 ? 43 : null,
    date: times[i] ?? new Date(center).toISOString(),
  }));
  for (const [from, to] of [
    ['id:42', 'id:43'],
    ['id:43', 'id:42'],
  ] as const) {
    store.load(new TextEncoder().encode(JSON.stringify({ scores })).buffer, undefined, [
      { from, to },
    ]);
    const result = store.nearby(42, center - 1000, center + 1000, 0);
    assert.deepEqual(
      result.rows.map((s) => s.id),
      [scores[1]!.id, scores[0]!.id],
    );
    assert.equal(store.nearby(99, center, center, 0).known, false);
    assert.equal(store.nearby(42, center, center, 0).known, true);
    const page = store.nearby(43, center, center, 1);
    assert.equal(page.rows.length, 12);
    assert.equal(page.page, 1);
    assert.ok(page.rows.every((score) => score.playerId === 43));
  }
  assert.throws(() => store.nearby(1, center, center, 0));
  assert.throws(() => store.nearby(42, NaN, center, 0));
});

test('nearby ranks by absolute time across pages and keeps all closest ties', () => {
  const store = new ScoreStore();
  const center = Date.parse('2026-01-02T00:00:00Z');
  const load = (times: number[]) => {
    const scores = times.map((delta, i) => ({
      ...demoScores()[0]!,
      id: String(i),
      playerId: 42,
      date: new Date(center + delta).toISOString(),
    }));
    store.load(new TextEncoder().encode(JSON.stringify({ scores })).buffer);
  };
  const page = (p: number) => store.nearby(42, center - 60000, center + 60000, p);
  load([40000, -200, 201, 5000]);
  assert.deepEqual(
    page(0).rows.map((row) => row.id),
    ['1', '2', '3', '0'],
  );
  assert.equal(page(0).closest, 200);
  assert.equal(page(0).tied, false);
  load([30000, ...Array.from({ length: 13 }, (_, i) => (i % 2 ? 100 : -100))]);
  assert.equal(page(1).closest, 100);
  assert.equal(page(1).tied, true);
  assert.equal(page(1).rows[1]?.id, '0');
  assert.equal(new Set([...page(0).rows, ...page(1).rows].map((row) => row.id)).size, 14);
});
