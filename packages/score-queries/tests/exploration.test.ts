// Adapted from osu! Score Explorer d4c00c2 (GPL-3.0-only). See THIRD_PARTY_NOTICES.md.
import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import {
  defaultFilters as base,
  filterScores,
  resultsFor,
  trends,
  scoreMods,
  modLabel,
  attemptKey,
  gainLabel,
  displaySongName,
  type Score,
} from '../src/model.ts';
import { conflicts, fullHistory, csv } from '../src/exploration.ts';
import { demoScores } from '../src/demo.ts';

const demo = demoScores();
const play = (id: string, fields: Partial<Score> = {}): Score => ({
  ...demo[0]!,
  playerId: 42,
  id,
  pp: 100,
  date: '2026-01-01T03:30:00Z',
  ...fields,
});

describe('search completeness', () => {
  it('finds either song spelling and exports the selected spelling', () => {
    const row = play('song', {
      title: '夜の歌',
      titleRomanized: 'Yoru no Uta',
      artist: '花',
      artistRomanized: 'Hana',
    });
    for (const search of ['夜の歌', 'yoru no uta', '花 uta', 'hana 夜の歌'])
      assert.deepEqual(filterScores([row], { ...base, search }), [row]);
    assert.ok(csv([row]).includes('"Hana","Yoru no Uta"'));
    assert.ok(csv([row], false).includes('"花","夜の歌"'));
    assert.equal(displaySongName('夜の歌', undefined, true), '夜の歌');
    assert.equal(displaySongName('', 'Hana', false), 'Hana');
  });
  it('reserves No Mod for scores without flags and groups implied stable mods', () => {
    assert.equal(modLabel(0), 'NM');
    for (let bit = 0; bit < 32; bit++) assert.notEqual(modLabel(2 ** bit), 'NM');
    assert.equal(modLabel(32768 | 1048576 | 2097152 | 1073741824), '4KFIRDMR');
    assert.equal(modLabel(576 | 16416), 'NCPF');
    assert.equal(scoreMods(play('a', { mods: 32768, modsDisplay: 'NM' })), '4K');
    assert.deepEqual(
      filterScores([play('mania', { mods: 32768, mode: 3 })], { ...base, mode: '3', mod: 'NM' }),
      [],
    );
  });
  it('keeps exact mod matching by default and combines required and excluded mods on each play', () => {
    assert.equal(filterScores(demo, { ...base, mod: 'HD' }).length, 19);
    assert.equal(filterScores(demo, { ...base, mod: 'HD', modMatch: 'contains' }).length, 38);
    assert.equal(
      filterScores(demo, { ...base, mod: 'HD', modMatch: 'contains', excludedMods: ['HR'] }).length,
      19,
    );
    assert.equal(filterScores(demo, { ...base, mod: 'HD', modMatch: 'exclude' }).length, 58);
    const rows = [play('hd', { mods: 8 }), play('dt', { mods: 64 }), play('all', { mods: 88 })];
    assert.deepEqual(
      filterScores(rows, { ...base, mod: 'HDDT', modMatch: 'contains' }).map((s) => s.id),
      ['all'],
    );
  });
  it('uses mod settings in comparison even when the displayed acronym is the same', () => {
    const dt = play('a', { modsJson: '[{"acronym":"DT","settings":{"speed_change":1.3}}]' });
    assert.equal(scoreMods(dt), 'DT');
    assert.notEqual(attemptKey(dt), attemptKey(play('b', { mods: 64 })));
    assert.equal(attemptKey(dt, true), attemptKey(play('b', { mods: 64 }), true));
  });
  it('explains targeted corrections and preserves player, mode and unrelated limits', () => {
    const f = { ...base, player: 'id:42', mode: '3', minPp: 55, preset: 'fc', maxMisses: 2 };
    assert.equal(conflicts(f).length, 1);
    assert.deepEqual({ ...f, ...conflicts(f)[0]!.patch }, { ...f, maxMisses: null });
    assert.equal(
      conflicts({
        ...base,
        from: '2026-03-01',
        to: '2026-01-01',
        minStars: 5,
        maxStars: 4,
        includeLazer: false,
        includeStable: false,
      }).length,
      3,
    );
    assert.equal(conflicts({ ...base, preset: 'fc', maxNon300: 2 }).length, 0);
    assert.deepEqual(fullHistory(f), { ...base, player: 'id:42', mode: '3' });
  });
  it('sorts oldest first, preserves nulls last, and selects a player’s best before reversing', () => {
    const rows = [
      play('first', { pp: 75, date: '2020-05-01T00:00:00Z' }),
      play('second'),
      play('friend', { playerId: 52, pp: 50 }),
      play('missing', { mapHash: 'other', pp: null }),
    ];
    assert.equal(filterScores(rows, { ...base, ascending: true, sort: 'date' })[0]!.id, 'first');
    assert.deepEqual(
      filterScores(rows, { ...base, ascending: true, bestPerMap: true }).map((s) => s.id),
      ['friend', 'second', 'missing'],
    );
    assert.equal(
      filterScores(rows, { ...base, minPp: 75, maxPp: 100, minAccuracy: 90, maxAccuracy: 100 })
        .length,
      2,
    );
    assert.equal(gainLabel(play('gain', { fcPp: 122.5 })), '+22.5');
  });
  it('looks for later FCs outside the current date range, without leaking another player or mode', () => {
    const target = play('goal');
    const fc = play('fc', { date: '2026-02-04T00:00:00Z', fc: true, misses: 0 });
    const filters = {
      ...base,
      player: 'id:42',
      preset: 'oneMiss',
      to: '2026-01-31',
      hideCleared: 'same' as const,
    };
    const hd = { ...fc, mods: 8 };
    const retained = [
      target,
      hd,
      { ...fc, playerId: 43 },
      { ...fc, mode: 1 },
      { ...fc, date: '2024-01-01T00:00:00Z' },
    ];
    assert.deepEqual(filterScores(retained, filters), [target]);
    assert.equal(filterScores(retained, { ...filters, hideCleared: 'any' }).length, 0);
    assert.equal(filterScores([...retained, fc], filters).length, 0);
    assert.deepEqual(filterScores([fc], { ...base, hideCleared: 'same' }), [fc]);
  });
  it('aligns UTC periods, drill-down and unavailable values including a Chicago New Year boundary', () => {
    const rows = [
      play('best'),
      play('lower', { pp: 50 }),
      play('unknown', { mapHash: 'missing', pp: null }),
      play('prev', { date: '2025-12-31T23:59:59Z' }),
    ];
    const f = { ...base, from: '2026-01-01', to: '2026-01-01' };
    const points = trends(filterScores(rows, f), 'pp', 'month', true);
    assert.deepEqual(points, [{ period: '2026-01', value: 100, count: 1, missing: 1 }]);
    assert.deepEqual(
      resultsFor(rows, f, { metric: 'pp', unique: true, period: '2026-01' }).map((s) => s.id),
      ['best'],
    );
  });
  it('exports every supplied row with safe spreadsheet text, escaped quotes, sources and gain', () => {
    const result = csv([
      ...demo,
      play('custom', { title: ' =1,"quoted"', sources: ['stable', 'lazer'], fcPp: 123 }),
    ]);
    assert.equal(result.trim().split('\r\n').length, 98);
    assert.ok(result.includes('"stable + lazer"'));
    assert.ok(result.includes('"\' =1,""quoted"""'));
    assert.ok(result.includes('"23.00","2026-01-01T03:30:00Z"'));
  });
});
