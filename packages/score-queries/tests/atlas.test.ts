import assert from 'node:assert/strict';
import test from 'node:test';
import { buildAtlas } from '../src/atlas.ts';
import { PatternIndex } from '../src/patterns.ts';
import { demoScores } from '../src/demo.ts';
import type { Score } from '../src/model.ts';

const score = demoScores()[0]!;
const rows: Score[] = [
  { ...score, mode: 0, id: 'one', mapHash: 'Ab', sources: ['stable', 'lazer'] },
  { ...score, mode: 0, id: 'again', mapHash: 'ab', pp: null },
  { ...score, mode: 1, id: 'conversion', mapHash: 'ab' },
  { ...score, mode: 2, id: 'missing', mapHash: '', stars: null },
  { ...score, mode: 3, id: 'keys', mapHash: 'cd' },
];
const patterns = new PatternIndex([
  { mode: 0, revision: 'ab', source: 'community', tags: ['skillset/streams', 'skillset/speed'] },
  { mode: 3, revision: 'cd', source: 'estimated', tags: ['skillset/chordjack'] },
]);

test('a play occupies one region irrespective of copies, number of tags or missing metadata', () => {
  const atlas = buildAtlas(rows, patterns, true);
  assert.deepEqual(
    atlas.ids,
    rows.map((s) => s.id),
  );
  assert.deepEqual(atlas.tags, ['skillset/chordjack', 'skillset/speed', 'skillset/streams']);
  assert.deepEqual(
    Array.from(atlas.group, (g) => atlas.regions[g]!.label),
    ['Streams', 'Streams', 'Untagged', 'Untagged', 'Chordjack'],
  );
  assert.equal(
    atlas.regions.reduce((n, r) => n + r.count, 0),
    rows.length,
  );
  assert.equal(new Set(atlas.regions.map((r) => r.mode)).size, 4);
  assert.ok(
    atlas.districts.every(
      (d) => d.path.startsWith('M') && d.path.endsWith('Z') && !d.path.includes('NaN'),
    ),
  );
  const community = buildAtlas(rows, patterns, false);
  assert.deepEqual(community.ids, atlas.ids);
  assert.deepEqual(community.tags, ['skillset/speed', 'skillset/streams']);
  assert.equal(community.regions[community.group[4]!]!.label, 'Untagged');
  assert.equal(buildAtlas([], undefined, true).regions.length, 0);
});

test('placement is independent of the order of imported rows', () => {
  const positions = (batch: Score[]) => {
    const atlas = buildAtlas(batch, patterns, true);
    return new Map(atlas.ids.map((id, i) => [id, [atlas.x[i], atlas.y[i]]]));
  };
  assert.deepEqual(positions(rows), positions(rows.slice().reverse()));
});

test('very dense regions subdivide without sampling, clamping or dropping attempts', () => {
  const dense = Array.from({ length: 140_000 }, (_, i) => ({
    ...score,
    mode: 0,
    mapHash: 'ab',
    id: 'play' + i,
  }));
  dense.push({ ...score, mode: 2, mapHash: 'ab', id: 'converted' });
  const atlas = buildAtlas(dense, patterns, true);
  const seen = new Set<number>();
  for (let i = 0; i < dense.length; i++) {
    const x = atlas.x[i]!,
      y = atlas.y[i]!;
    assert.ok(x > 0 && x < atlas.width && y > 0 && y < atlas.height);
    seen.add(x * 100000 + y);
  }
  assert.equal(seen.size, dense.length);
  assert.deepEqual(
    atlas.regions.map((r) => r.count).sort((a, b) => a - b),
    [1, 140_000],
  );
  assert.equal(atlas.landmarks.length, 2);
});
