import assert from 'node:assert/strict';
import { test } from 'node:test';
import { demoScores } from '../src/demo.ts';
import { ScoreStore, type Score, type ScoreMapFilters } from '../src/index.ts';

const all: ScoreMapFilters = { search: '', player: '', mode: '', estimated: true };
const base = demoScores()[0]!;
const hash = 'a'.repeat(32);
const other = 'b'.repeat(32);
const play: Score = {
  ...base,
  id: 'first',
  mapHash: hash,
  date: '2026-02-01T12:00:00Z',
  player: 'Rin',
  playerId: 42,
  playerAliases: ['Rin', 'Snow'],
  sources: ['stable', 'lazer'],
  title: '謳',
  titleRomanized: 'Uta',
  artist: '鹿乃',
  artistRomanized: 'Kano',
  difficulty: 'Garden',
  mapper: 'Cloud',
  mods: 8,
};
const rows: Score[] = [
  play,
  { ...play, id: 'beta', mapHash: hash.toUpperCase(), mods: 0, sources: [], misses: 0, fc: true },
  {
    ...play,
    id: 'alpha',
    date: '2026-02-01T13:00:00+01:00',
    sources: ['lazer'],
    misses: 0,
    fc: true,
    ss: true,
  },
  { ...play, id: 'converted', date: '2026-03-01', mode: 1, sources: ['stable'] },
  { ...play, id: 'revision', mapHash: other, date: '2025-01-01', sources: ['lazer'] },
  {
    ...play,
    id: 'missing',
    mapHash: '',
    date: 'invalid',
    pp: null,
    stars: null,
    mode: 9,
    sources: ['stable'],
  },
];

function load(scores = rows) {
  const store = new ScoreStore();
  const playerAccounts = [{ id: 42, name: 'Ice', aliases: ['Winter'] }];
  store.load(new TextEncoder().encode(JSON.stringify({ scores, playerAccounts })).buffer);
  return store;
}

test('map indices refer to canonical input rows, with all modes, missing metadata and no tag analysis', () => {
  const store = load();
  const newest = Uint32Array.of(3, 2, 1, 0, 4, 5);
  assert.deepEqual(store.mapMatches(all), newest);
  assert.deepEqual(store.mapMatches({ ...all, tag: '__untagged' }), newest);
  assert.deepEqual(store.mapMatches({ ...all, tag: 'skillset/jumps' }), new Uint32Array());
  assert.deepEqual(store.mapMatches({ ...all, source: 'stable' }), Uint32Array.of(3, 1, 0, 5));
  assert.deepEqual(store.mapMatches({ ...all, source: 'lazer' }), Uint32Array.of(2, 0, 4));
  assert.deepEqual(store.mapMatches({ ...all, mode: '0', result: 'miss' }), Uint32Array.of(0, 4));
  assert.deepEqual(store.mapMatches({ ...all, result: 'fc' }), Uint32Array.of(2, 1));
  assert.deepEqual(store.mapMatches({ ...all, result: 'ss' }), Uint32Array.of(2));
  store.mapMatches(all).fill(0);
  assert.deepEqual(store.mapMatches(all), newest);
});

test('search combines normalized score fields, aliases and secondary tags only for the played mode', () => {
  const store = load();
  const secondary = 'jumps/stamina';
  store.setPatterns([
    { revision: hash, mode: 0, source: 'community', tags: ['skillset/jumps', secondary] },
    { revision: other, mode: 0, source: 'estimated', tags: [secondary] },
  ]);
  const filters = { ...all, tag: secondary };
  assert.deepEqual(store.mapMatches(filters), Uint32Array.of(2, 1, 0, 4));
  assert.deepEqual(store.mapMatches({ ...filters, estimated: false }), Uint32Array.of(2, 1, 0));
  const untagged = { ...all, tag: '__untagged' };
  assert.deepEqual(store.mapMatches(untagged), Uint32Array.of(3, 5));
  assert.deepEqual(store.mapMatches({ ...untagged, estimated: false }), Uint32Array.of(3, 4, 5));
  const search = ' 鹿乃 Uta 謳 KANO garden Cloud ＨＤ rin snow Winter ice JUMP stamina ';
  const mixed = { ...all, search, player: 'id:42', mode: '0', source: 'stable', result: 'miss' };
  assert.deepEqual(store.mapMatches(mixed), Uint32Array.of(0));
  assert.deepEqual(store.mapMatches({ ...all, search: secondary }), Uint32Array.of(2, 1, 0, 4));
  assert.deepEqual(store.mapMatches({ ...all, search, estimated: false }), Uint32Array.of(2, 0));
  store.setPatterns([]);
  assert.equal(store.mapMatches({ ...all, search }).length, 0);
  assert.equal(store.mapMatches(untagged).length, rows.length);
});

test('attempts use the grouped player, case-insensitive exact hash and played mode across mods', () => {
  const former = { ...play, id: 'former', player: 'Older', playerId: null, playerAliases: [] };
  const store = load([
    ...rows,
    former,
    { ...play, id: 'different-account', playerId: 99 },
    { ...play, id: 'other-missing', mapHash: '', mode: 9 },
    { ...play, id: 'from-cache', mapHash: 'missing', mode: 9 },
  ]);
  store.mapAttempts('beta').fill(0);
  assert.deepEqual(store.mapAttempts('first'), Uint32Array.of(2, 1, 0));
  assert.deepEqual(store.mapAttempts('converted'), Uint32Array.of(3));
  assert.deepEqual(store.mapAttempts('missing'), Uint32Array.of(5));
  assert.deepEqual(store.mapAttempts('from-cache'), Uint32Array.of(9));
  assert.deepEqual(store.mapAttempts('former'), Uint32Array.of(6));
  assert.throws(() => store.mapAttempts('stale'), /no longer in the library/);
  const filter = { ...all, search: 'older', player: 'id:42', mode: '0' };
  assert.equal(store.mapMatches(filter).length, 0);
  store.setNameLinks([{ from: 'name:older', to: 'id:42' }]);
  assert.deepEqual(store.mapAttempts('former'), Uint32Array.of(2, 1, 0, 6));
  assert.deepEqual(store.mapMatches(filter), Uint32Array.of(2, 1, 0, 6, 4));
  store.setNameLinks([]);
  assert.deepEqual(store.mapAttempts('former'), Uint32Array.of(6));
  assert.equal(store.mapMatches(filter).length, 0);
  store.identity({ accounts: [], assignments: [['former', 42]] }, 'id:42');
  assert.deepEqual(store.mapAttempts('former'), Uint32Array.of(2, 1, 0, 6));
});

test('mod search distinguishes stable bits, lazer display and JSON settings on the same revision', () => {
  const store = load([
    play,
    { ...play, id: 'display', modsDisplay: 'DT' },
    { ...play, id: 'json', modsDisplay: 'DT', modsJson: '[{"acronym":"K4"}]' },
  ]);
  assert.deepEqual(store.mapMatches({ ...all, search: 'HD' }), Uint32Array.of(0));
  assert.deepEqual(store.mapMatches({ ...all, search: 'DT' }), Uint32Array.of(1));
  assert.deepEqual(store.mapMatches({ ...all, search: '4k' }), Uint32Array.of(2));
});

test('map queries follow metadata, date and revision patches, sample switches and empty histories', () => {
  const store = load();
  const query = { ...all, search: 'restored' };
  assert.equal(store.mapMatches(query).length, 0);
  store.patch([{ ...play, mapHash: other, title: 'Restored', date: '2026-05-04' }], [], 'lazer');
  assert.deepEqual(store.mapMatches(query), Uint32Array.of(0));
  assert.equal(store.mapMatches(all)[0], 0);
  assert.deepEqual(store.mapAttempts('first'), Uint32Array.of(0, 4));
  store.sample(true);
  assert.equal(store.mapMatches(all).length, 96);
  assert.equal(store.mapAttempts('demo-0').length, 12);
  store.sample(false);
  assert.deepEqual(store.mapMatches(all), new Uint32Array());
});
