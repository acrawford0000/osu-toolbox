// Adapted from osu! Score Explorer d4c00c2 (GPL-3.0-only). See THIRD_PARTY_NOTICES.md.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { demoScores } from '../src/demo.ts';
import { defaultFilters, filterScores, playerChoices } from '../src/model.ts';
import { queryLibrary } from '../src/query.ts';
test('one account covers capitalization, historical names, scores, and progression', () => {
  const base = demoScores()[0]!;
  const scores = [
    { ...base, id: 'a', player: 'Old Name', playerId: 42, playerAliases: ['Old Name', 'current'] },
    { ...base, id: 'b', player: 'CURRENT', playerId: 42, playerAliases: ['Old Name', 'current'] },
    { ...base, id: 'c', player: 'Other', playerId: 99 },
  ];
  const choices = playerChoices(scores, [
    { id: 42, name: 'current', aliases: ['Old Name', 'current'] },
    { id: 99, name: 'Other', aliases: ['Other'] },
  ]);
  assert.equal(choices.length, 2);
  assert.equal(choices.find((c) => c.value === 'id:42')?.label, 'current');
  const filters = { ...defaultFilters, player: 'id:42', mode: '' };
  assert.deepEqual(
    filterScores(scores, filters)
      .map((s) => s.id)
      .sort(),
    ['a', 'b'],
  );
  const result = queryLibrary(scores, {
    requestId: 1,
    filters: { ...filters, mode: String(base.mode) },
    page: 0,
    size: 36,
    metric: 'stars',
    bucket: 'year',
    unique: false,
    progression: true,
  });
  assert.equal(result.total, 2);
  assert.equal(
    result.points.reduce((n, p) => n + p.count + p.missing, 0),
    2,
  );
});
test('unidentified names ignore case without merging distinct verified accounts', () => {
  const base = demoScores()[0]!;
  const scores = [
    { ...base, id: 'a', player: 'Mixed Name' },
    { ...base, id: 'b', player: 'mixed name' },
  ];
  assert.equal(playerChoices(scores).length, 1);
  assert.equal(
    filterScores(scores, { ...defaultFilters, mode: '', player: 'MIXED NAME' }).length,
    2,
  );
  assert.equal(playerChoices(scores.map((s, i) => ({ ...s, playerId: 40 + i }))).length, 2);
});

test('selecting an unlinked reused name does not include either known account', () => {
  const base = demoScores()[0]!;
  const scores = [
    { ...base, id: 'a', player: 'Old Name', playerId: 42 },
    { ...base, id: 'b', player: 'old name', playerId: 99 },
    { ...base, id: 'c', player: 'OLD NAME' },
  ];
  const choices = playerChoices(scores);
  assert.equal(choices.length, 3);
  assert.equal(new Set(choices.map((c) => c.label)).size, 3);
  assert.deepEqual(
    filterScores(scores, { ...defaultFilters, mode: '', player: 'name:old name' }).map((s) => s.id),
    ['c'],
  );
});
