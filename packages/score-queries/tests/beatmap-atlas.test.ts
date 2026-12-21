import assert from 'node:assert/strict';
import test from 'node:test';
import { buildBeatmapAtlas } from '@osu-toolbox/score-queries';
import { buildAtlas } from '../src/atlas.ts';
import { demoScores } from '../src/demo.ts';
import { PatternIndex } from '../src/patterns.ts';

test('a catalog needs no scores, IDs or titles and keeps every native or unknown mode', () => {
  const modes = Uint8Array.of(0, 1, 2, 3, 4, 255, 1);
  const tags = ['', 'jumps/stamina', 'skillset/streams', '', '', '', 'jumps/stamina'];
  const map = buildBeatmapAtlas(
    modes.length,
    (i) => modes[i]!,
    (i) => (tags[i] ? [tags[i]!] : []),
  );
  assert.deepEqual(map.ids, []);
  assert.deepEqual(map.landmarks, []);
  assert.deepEqual(map.tags, ['jumps/stamina', 'skillset/streams']);
  assert.deepEqual(
    Array.from(map.group, (g) => {
      const { mode, label, count } = map.regions[g]!;
      return [mode, label, count];
    }),
    [
      ['osu!standard', 'Untagged', 1],
      ['osu!taiko', 'Jump stamina', 2],
      ['osu!catch', 'Streams', 1],
      ['osu!mania', 'Untagged', 1],
      ['Unknown', 'Untagged', 2],
      ['Unknown', 'Untagged', 2],
      ['osu!taiko', 'Jump stamina', 2],
    ],
  );
  const unexpectedRead = () => assert.fail('Empty catalog read');
  const empty = buildBeatmapAtlas(0, unexpectedRead, unexpectedRead);
  assert.equal(empty.x.length, 0);
  assert.deepEqual(empty.regions, []);
});

test('Explorer builds its own terrain even with one score per installed revision', () => {
  const sample = demoScores()[0]!;
  const scores = Array.from({ length: 256 }, (_, i) => ({
    ...sample,
    id: String(i),
    mode: i % 4,
    mapHash: i.toString(16).padStart(32, '0'),
  }));
  const tagAt = (i: number) => (i % 3 ? 'jumps/linear' : '');
  const patterns = new PatternIndex(
    scores.map((s, i) => ({
      revision: s.mapHash,
      mode: s.mode,
      tags: tagAt(i) ? [tagAt(i)] : [],
      source: 'community',
    })),
  );
  const scoreMap = buildAtlas(scores, patterns, false);
  const catalog = buildBeatmapAtlas(
    scores.length,
    (i) => scores[i]!.mode,
    (i) => (tagAt(i) ? [tagAt(i)] : []),
  );
  assert.equal(scoreMap.landmarks.length, scores.length);
  assert.notEqual(catalog.coast, scoreMap.coast);
  assert.notDeepEqual(catalog.x, scoreMap.x);
  assert.deepEqual(buildAtlas(scores, patterns, false), scoreMap);
});

test('mode and tag populations drive coastlines, and identical inputs retain exact positions', () => {
  const all = 5000;
  function library(standard: number, streams: number) {
    return buildBeatmapAtlas(
      all,
      (i) => (i < standard ? 0 : 3),
      (i) => (i < streams ? ['skillset/streams'] : i % 3 ? ['skillset/jumps'] : []),
    );
  }
  const first = library(3900, 400);
  const centroid = (data: typeof first, mode: string) => {
    const regions = data.regions.filter((r) => r.mode === mode);
    return (
      regions.reduce((sum, r) => sum + r.x * r.count, 0) /
      regions.reduce((sum, r) => sum + r.count, 0)
    );
  };
  const swapped = library(1100, 400);
  assert.notEqual(first.coast, swapped.coast);
  assert.ok(
    Math.abs(centroid(first, 'osu!standard') - centroid(swapped, 'osu!standard')) >
      first.width * 0.25,
  );
  const otherTags = library(3900, 3000);
  assert.notEqual(first.coast, otherTags.coast);
  assert.notDeepEqual(first.regions, otherTags.regions);
  assert.deepEqual(first, library(3900, 400));
});

test('shared secondary tags influence neighborhood order without double-counting maps', () => {
  const labels = ['a', 'b', 'c', 'd'];
  const layout = (sibling: string) =>
    buildBeatmapAtlas(
      400,
      () => 0,
      (i) => (i < 100 ? ['a', sibling] : [labels[Math.floor(i / 100)]!]),
    );
  const first = layout('b'),
    second = layout('d');
  assert.deepEqual(
    first.regions.map((r) => r.label),
    ['A', 'B', 'C', 'D'],
  );
  assert.deepEqual(
    second.regions.map((r) => r.label),
    ['A', 'D', 'B', 'C'],
  );
  assert.equal(
    second.regions.reduce((sum, r) => sum + r.count, 0),
    400,
  );
  assert.notDeepEqual(first.x, second.x);
});

test('an untagged 250k catalog retains a distinct position per revision', () => {
  const size = 250_000;
  const map = buildBeatmapAtlas(
    size,
    () => 0,
    () => [],
  );
  assert.equal(map.regions.length, 1);
  assert.equal(map.regions[0]?.count, size);
  assert.equal(map.regions[0]?.label, 'Untagged');
  assert.equal(map.ids.length + map.landmarks.length, 0);
  const seen = new Set<number>();
  for (let i = 0; i < size; i++) {
    const x = map.x[i]!,
      y = map.y[i]!;
    assert.ok(x > 0 && x < map.width && y > 0 && y < map.height);
    seen.add(x * 100000 + y);
  }
  assert.equal(seen.size, size);
});
