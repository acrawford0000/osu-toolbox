// Contract test for the native writer and the headless query package.
// The fixture program cannot read a real library or any command-line paths.
import { execFileSync } from 'node:child_process';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ScoreStore, defaultFilters } from '../packages/score-queries/src/index.ts';

test('the real Rust import feeds one complete, searchable worker history', () => {
  const bytes = execFileSync('cargo', [
    'run',
    '--locked',
    '--quiet',
    '-p',
    'score-engine',
    '--example',
    'worker_fixture',
  ]);
  const store = new ScoreStore();
  store.load(Uint8Array.from(bytes).buffer);
  const request = {
    requestId: 1,
    filters: { ...defaultFilters, search: 'Shared song' },
    page: 0,
    size: 7,
    metric: 'pp',
    bucket: 'year',
    unique: false,
    progression: false,
  };
  const page = store.query(request);
  assert.equal(page.total, 180);
  assert.equal(page.rows.length, 7);
  for (const play of page.rows) {
    assert.equal(play.playerId, 42000);
    assert.equal(play.combo, 16);
    assert.equal(play.source, 'stable');
    assert.equal(play.hasArtwork, true);
    assert.ok(Number.isFinite(play.pp) && Number.isFinite(play.fcPp));
    assert.match(play.mapHash, /^[a-f0-9]{32}$/);
  }
  const next = store.query({ ...request, page: 1, requestId: 2 });
  assert.equal(new Set([...page.rows, ...next.rows].map((row) => row.id)).size, 14);
  assert.equal(
    store.query({ ...request, filters: { ...request.filters, search: 'absent' } }).total,
    0,
  );
});
