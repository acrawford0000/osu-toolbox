// Adapted from osu! Score Explorer d4c00c2 (GPL-3.0-only). See THIRD_PARTY_NOTICES.md.
import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import {
  accountIdFromInput,
  distinctNames,
  indexImportedNames,
  previewLink,
  updateLinkedSearches,
} from '../src/accountLinks.ts';
import type { PlayerAccount, Score } from '../src/model.ts';

import { demoScores } from '../src/demo.ts';
import { pinRetry, reassignRetryPins, retryScope } from '../src/retry.ts';

describe('account linking form', () => {
  it('accepts account IDs and osu! profile links with a game mode', () => {
    assert.equal(accountIdFromInput(' 42 '), 42);
    assert.equal(accountIdFromInput('https://osu.ppy.sh/users/42/mania#scores'), 42);
    assert.equal(accountIdFromInput('1'), null);
    assert.equal(accountIdFromInput('1e4'), null);
    assert.equal(accountIdFromInput('9007199254740993'), null);
    assert.equal(accountIdFromInput('https://example.com/users/42'), null);
  });

  it('trims and deduplicates aliases without adding the display name to them', () => {
    assert.deepEqual(
      distinctNames([' OLD Name  ', 'old name', 'current name', '', ' Other'], 'Current Name'),
      ['OLD Name', 'Other'],
    );
  });

  it('reports unlinked scores and other currently associated accounts for a name', () => {
    const friend: PlayerAccount = { id: 99, name: 'Current holder', aliases: ['Old name'] };
    const rows = [
      { player: 'Old name', playerId: 99 },
      { player: 'OLD NAME', playerId: 42 },
      { player: ' Old name ' },
      { player: 'old name', playerId: 1 },
      { player: 'unrelated', playerId: 42 },
    ] as Score[];
    const names = indexImportedNames(rows);

    assert.deepEqual(
      previewLink({ id: 42, name: 'Current', aliases: ['old NAME'] }, names, [friend]),
      [
        { name: 'Current', matching: 0, unlinked: 0, linkedHere: 0, otherAccounts: [] },
        { name: 'old NAME', matching: 4, unlinked: 2, linkedHere: 1, otherAccounts: [friend] },
      ],
    );
  });
});

it('moves pinned notes with exact score IDs and restores them on unlink', () => {
  const row = { ...demoScores()[0]!, player: 'Old', playerId: undefined };
  const linked = { ...row, playerId: 42 };
  const a = retryScope('name:old', String(row.mode), false);
  const b = retryScope('id:42', String(row.mode), false);
  const initial = pinRetry({}, row, false);
  initial[a]!.pins[0]!.note = 'speed practice';
  const updated = reassignRetryPins(initial, [row], [linked]);
  assert.equal(updated[b]!.pins[0]!.note, 'speed practice');
  assert.equal(updated[a]!.pins.length, 0);
  assert.deepEqual(reassignRetryPins(updated, [linked], [row])[a], initial[a]);
  assert.deepEqual(reassignRetryPins(initial, [row], [{ ...linked, id: 'different' }]), initial);
  const both = pinRetry(initial, linked, false);
  assert.deepEqual(reassignRetryPins(both, [row], [linked]), both);
});

it('moves a saved name search reversibly and leaves shared names and explicit IDs alone', () => {
  const old = { ...demoScores()[0]!, player: 'Old', playerId: undefined };
  const linked = { ...old, playerId: 42 };
  const other = { ...old, id: 'another', playerId: 71 };
  const original = JSON.stringify([
    { name: 'mine', filters: { player: 'name:old', maxStars: 6 } },
    { name: 'all', filters: { player: 'id:42' } },
  ]);
  let raw = original;
  const store = {
    getItem: () => raw,
    setItem: (_key: string, v: string) => {
      raw = v;
    },
  };
  assert.equal(updateLinkedSearches([old, other], [linked, other], store), true);
  assert.equal(raw, original);
  assert.equal(updateLinkedSearches([old], [linked], store), true);
  assert.deepEqual(JSON.parse(raw)[0]!.filters, { player: 'id:42', maxStars: 6 });
  assert.equal(updateLinkedSearches([linked], [old], store), true);
  assert.equal(raw, original);
  raw = 'invalid';
  assert.equal(updateLinkedSearches([old], [linked], store), false);
  assert.equal(raw, 'invalid');
});
