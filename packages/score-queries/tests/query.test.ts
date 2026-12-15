// Adapted from osu! Score Explorer d4c00c2 (GPL-3.0-only). See THIRD_PARTY_NOTICES.md.
import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { queryLibrary, type Query } from '../src/query.ts';
import { defaultFilters, filterScores } from '../src/model.ts';
import { demoScores } from '../src/demo.ts';

const query: Query = {
  requestId: 7,
  filters: { ...defaultFilters, mode: '' },
  page: 0,
  size: 3,
  metric: 'stars',
  bucket: 'year',
  unique: false,
  progression: false,
};
describe('background search queries', () => {
  it('returns only the requested page with correct whole-result summaries', () => {
    const scores = demoScores();
    const expected = filterScores(scores, query.filters);
    const result = queryLibrary(scores, { ...query, page: 1 });
    assert.deepEqual(
      result.ids,
      expected.slice(3, 6).map((s) => s.id),
    );
    assert.equal(result.requestId, 7);
    assert.equal(result.total, expected.length);
    assert.equal(result.maps, new Set(expected.map((s) => s.mapHash)).size);
    assert.equal(result.fcs, expected.filter((s) => s.fc).length);
    assert.deepEqual(result.points, []);
  });
  it('applies player isolation to statistics and progression as well as the page', () => {
    const base = demoScores()[0]!;
    const scores = [
      { ...base, id: 'mine', player: 'Mine', stars: 4 },
      { ...base, id: 'other', player: 'Other', stars: 10 },
    ];
    const result = queryLibrary(scores, {
      ...query,
      filters: { ...defaultFilters, player: 'Mine', mode: String(base.mode) },
      progression: true,
    });
    assert.deepEqual(result.ids, ['mine']);
    assert.equal(result.total, 1);
    assert.deepEqual(
      result.points.filter((p) => p.count).map((p) => p.value),
      [4],
    );
  });
  it('handles rapid successive searches without mutating the library', () => {
    const scores = demoScores();
    const before = scores.map((s) => s.id);
    const earlier = queryLibrary(scores, {
      ...query,
      requestId: 1,
      filters: { ...query.filters, search: 'no such map' },
    });
    const latest = queryLibrary(scores, { ...query, requestId: 2 });
    assert.equal(earlier.total, 0);
    assert.equal(latest.total, scores.length);
    assert.equal(latest.requestId, 2);
    assert.deepEqual(
      scores.map((s) => s.id),
      before,
    );
  });
});
