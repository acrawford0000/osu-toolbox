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
