// Adapted from osu! Score Explorer d4c00c2 (GPL-3.0-only). See THIRD_PARTY_NOTICES.md.
import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { attemptKey, type Score } from '../src/model.ts';
import {
  buildRetryReport,
  emptyRetryList,
  pinRetry,
  retryScope,
  type RetryOptions,
} from '../src/retry.ts';

const testDate = Date.parse('2026-12-14T00:00:00.000Z');
const recent = '2026-11-20T00:00:00.000Z';
const historical = '2020-01-01T00:00:00.000Z';

function play(id: string, stars: number, changes: Partial<Score> = {}): Score {
  return {
    id,
    mapHash: id,
    player: 'Player',
    playerId: 100,
    date: recent,
    mode: 0,
    title: id,
    artist: '',
    difficulty: 'Hard',
    mapper: '',
    mods: 0,
    n300: 400,
    n100: 5,
    n50: 0,
    misses: 0,
    combo: 405,
    maxCombo: 405,
    rawScore: 0,
    accuracy: 98.5,
    fc: true,
    ss: false,
    stars,
    pp: 100,
    fcPp: 100,
    source: 'stable',
    status: 'Ready',
    hasArtwork: false,
    ...changes,
  };
}

const close = (id: string, stars: number, changes: Partial<Score> = {}) =>
  play(id, stars, { date: historical, fc: false, misses: 1, combo: 370, fcPp: 119, ...changes });
const report = (scores: Score[], list = emptyRetryList, options: Partial<RetryOptions> = {}) =>
  buildRetryReport(scores, {
    player: 'id:100',
    mode: '0',
    sample: false,
    now: testDate,
    list,
    ...options,
  });

describe('retry list calibration', () => {
  it('accepts comfortable old goals without using an old peak or a farmed outlier as current skill', () => {
    const baselines = [4.1, 4.2, 4.3, 4.4, 4.5, 8.5].map((stars, index) =>
      play('recent-' + index, stars),
    );
    const farmed = Array.from({ length: 80 }, (_, index) => ({
      ...baselines[5]!,
      id: 'repeat-' + index,
    }));
    const formerPeak = play('old-peak', 7, { date: historical });
    const otherPlayers = Array.from({ length: 12 }, (_, index) =>
      play('other-' + index, 7, { playerId: 200 }),
    );
    const goals = [
      close('comfortable-favorite', 4.3),
      close('former-peak-choke', 7),
      close('unavailable-map', 4.1, { status: 'Cached calculation; local map missing' }),
    ];

    const result = report([...baselines, ...farmed, formerPeak, ...goals, ...otherPlayers]);

    assert.deepEqual(result.bands, [
      { label: 'Normal speed', maps: 6, comfortable: 4.4, ceiling: 4.55 },
    ]);
    assert.deepEqual(
      result.suggestions.map(({ score }) => score.id),
      ['comfortable-favorite'],
    );
    assert.equal(result.suggestions[0]!.manualLimit, false);
  });

  it('lets a quieter last month lower the ceiling even after a large strong season', () => {
    const season = Array.from({ length: 30 }, (_, i) =>
      play('season-' + i, 6.4, { date: '2026-10-01T00:00:00Z' }),
    );
    const now = [4, 4.2, 4.4, 4.5, 4.7, 4.8].map((stars, i) => play('current-' + i, stars));
    const result = report([...season, ...now, close('easy-favorite', 4.6), close('too-hard', 6.4)]);
    assert.equal(result.bands[0]!.ceiling, 4.65);
    assert.deepEqual(
      result.suggestions.map((s) => s.score.id),
      ['easy-favorite'],
    );
  });
  it('temporarily suppresses an old near miss after two recent rough runs on that map', () => {
    const favorite = close('old', 4);
    const rough = [1, 2].map((i) => ({
      ...favorite,
      id: 'rough-' + i,
      date: recent,
      misses: 14,
      accuracy: 85,
    }));
    const limit = { ...emptyRetryList, maxStars: 5 };
    assert.deepEqual(report([favorite, ...rough], limit).suggestions, []);
    const improved = { ...favorite, id: 'improved', date: '2026-12-10T00:00:00Z' };
    assert.equal(
      report([...rough, favorite, improved], limit).suggestions[0]!.score.id,
      'improved',
    );
  });
  it('requires a manual limit for sparse history in a comparable speed or difficulty group', () => {
    const standard = Array.from({ length: 8 }, (_, index) => play('standard-' + index, 5));
    const faster = close('faster', 4.8, { mods: 64 });
    const hardRock = close('hard', 4.6, { mods: 16 });
    const custom = close('custom', 4.6, {
      mods: 64,
      modsJson: '[{"acronym":"DT","settings":{"speed_change":1.2}}]',
    });
    const withinCap = close('easy', 4.2);
    const scores = [...standard, faster, hardRock, custom, withinCap];
    assert.deepEqual(
      report(scores).suggestions.map(({ score }) => score.id),
      ['easy'],
    );
    const limited = report(scores, { ...emptyRetryList, maxStars: 4.7 });
    assert.deepEqual(limited.suggestions.map(({ score }) => score.id).sort(), [
      'custom',
      'easy',
      'hard',
    ]);
    assert.equal(
      limited.suggestions.every(({ manualLimit, ceiling }) => manualLimit && ceiling === 4.7),
      true,
    );
    assert.deepEqual(report([withinCap]).suggestions, []);
    assert.equal(report([withinCap], { ...emptyRetryList, maxStars: 4.3 }).suggestions.length, 1);
  });

  it('shows why a repeated near miss is suggested and gives each map one slot', () => {
    const original = close('old', 4);
    const repeat = { ...original, id: 'new', date: recent };
    const oneOff = close('one-off', 4, { date: recent, fcPp: 999 });
    const result = report([original, repeat, oneOff], { ...emptyRetryList, maxStars: 4.5 });
    assert.deepEqual(
      result.suggestions.map((item) => [item.score.id, item.attempts]),
      [
        ['new', 2],
        ['one-off', 1],
      ],
    );
  });

  it('uses all comparable FCs for suggestions and only shows later FCs on saved goals', () => {
    const target = close('target', 4, { date: '2026-10-01T00:00:00.000Z' });
    const oldClear = { ...target, id: 'old-fc', fc: true, misses: 0, date: historical };
    const laterOtherMod = { ...oldClear, id: 'hd-fc', mods: 8, date: recent };
    const laterExact = { ...laterOtherMod, id: 'exact-fc', mods: 0 };
    const options = { ...emptyRetryList, maxStars: 5 };
    const pinned = pinRetry({}, target, false)[retryScope('id:100', '0', false)]!;

    assert.equal(report([target, oldClear], options).suggestions.length, 0);
    assert.equal(report([target, laterOtherMod], options).suggestions.length, 1);
    assert.equal(
      report([target, laterOtherMod], { ...options, anyMods: true }).suggestions.length,
      0,
    );
    assert.equal(report([target, oldClear, laterOtherMod], pinned).pins[0]!.fc, undefined);
    assert.equal(
      report([target, oldClear, laterOtherMod], { ...pinned, anyMods: true }).pins[0]!.fc?.id,
      'hd-fc',
    );
    assert.equal(report([target, oldClear, laterExact], pinned).pins[0]!.fc?.id, 'exact-fc');
  });

  it('keeps manual pins and dismissals per player and mode, with separate sample data', () => {
    const goal = close('goal', 4);
    const alternate = { ...goal, id: 'alternate', date: recent };
    const two = pinRetry(pinRetry({}, goal, false), goal, true);
    const realKey = retryScope('id:100', '0', false);
    const demoKey = retryScope('id:100', '0', true);
    assert.deepEqual(Object.keys(two), [realKey, demoKey]);
    assert.equal(pinRetry(two, alternate, false), two);
    assert.ok(
      Object.keys(pinRetry(two, { ...goal, mode: 3 }, false)).includes(
        retryScope('id:100', '3', false),
      ),
    );
    assert.equal(report([alternate], two[realKey]).pins[0]!.target?.id, 'alternate');
    assert.equal(
      report([goal], { ...emptyRetryList, maxStars: 5, dismissed: [attemptKey(goal, true)] })
        .suggestions.length,
      0,
    );
  });
});
