// Adapted from osu! Score Explorer d4c00c2 (GPL-3.0-only). See THIRD_PARTY_NOTICES.md.
import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { attemptKey, type Score } from '../src/model.ts';
import {
  buildRetryReport,
  emptyRetryList,
  pinRetry,
  readRetryLists,
  retryScope,
  type RetryOptions,
} from '../src/retry.ts';
import { ScoreStore } from '../src/scoreStore.ts';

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

const options: RetryOptions = {
  player: 'id:100',
  mode: '0',
  sample: false,
  now: testDate,
  list: emptyRetryList,
  goal: 'pp',
};
const scope = retryScope(options.player, options.mode, false);
const snapshot = (scores: Score[]) => new TextEncoder().encode(JSON.stringify({ scores })).buffer;

describe('goal-aware retry lists', () => {
  it('filters before choosing a representative even without six comparable maps', () => {
    const target = close('target', 5);
    const scores = [
      target,
      { ...target, id: 'a', pp: null, accuracy: 99.9 },
      close('missing-gain', 4, { fcPp: null }),
      close('infinite', 4, { fcPp: Infinity }),
      close('invalid', 4, { pp: NaN }),
      close('tied', 4, { fcPp: 100 }),
      close('lost', 4, { fcPp: 90 }),
      close('not-close', 4, { misses: 5 }),
      close('unavailable', 4, { status: 'Exact map file unavailable' }),
      close('sample', 4, { status: 'calculated' }),
      close('other', 4, { playerId: 101 }),
      close('taiko', 4, { mode: 1 }),
      play('fc', 4, { fcPp: 200 }),
    ];
    const result = buildRetryReport(scores, options);
    assert.deepEqual(
      result.suggestions.map((s) => [s.score.id, s.attempts, s.ceiling]),
      [['target', 1, null]],
    );
    assert.equal(buildRetryReport(scores, { ...options, sample: true }).suggestions.length, 2);
    assert.deepEqual(
      report(scores, { ...emptyRetryList, maxStars: 4.5 }, { goal: 'pp' }).suggestions,
      [],
    );
  });

  it('accepts imperfect FCs and near misses for SS with known ruleset-specific judgments', () => {
    const almost = play('almost', 4, { accuracy: 99.75, n100: 1, pp: null, fcPp: null });
    const scores = [
      almost,
      close('miss', 4, { accuracy: 99, n100: 0 }),
      { ...almost, id: 'unknown', mapHash: 'unknown', accuracy: null },
      { ...almost, id: 'empty', mapHash: 'empty', n100: 0 },
      { ...almost, id: 'lower', mapHash: 'lower', accuracy: 98.9 },
      { ...almost, id: 'perfect', mapHash: 'perfect', ss: true, accuracy: 100, n100: 0 },
    ];
    const ss = { ...options, goal: 'ss' as const };
    assert.deepEqual(
      buildRetryReport(scores, ss).suggestions.map((s) => s.score.id),
      ['almost', 'miss'],
    );
    const caught = { ...almost, mode: 2, n100: 40, n50: 50 };
    assert.equal(buildRetryReport([caught], { ...ss, mode: '2' }).suggestions.length, 0);
    assert.equal(
      buildRetryReport([{ ...caught, nKatu: 1 }], { ...ss, mode: '2' }).suggestions.length,
      1,
    );
    const perfect = { ...almost, id: 'ss', date: historical, ss: true, n100: 0, accuracy: 100 };
    assert.equal(buildRetryReport([almost, perfect], ss).suggestions.length, 0);
    assert.equal(buildRetryReport([almost, { ...perfect, mods: 8 }], ss).suggestions.length, 1);
  });

  it('preserves each original baseline and requires a later compatible play for the saved goal', () => {
    const pp = close('pp', 4);
    const ss = play('ss', 4, { date: historical, accuracy: 99.75, n100: 1 });
    const fc = close('fc', 4);
    const initial = pinRetry(pinRetry(pinRetry({}, pp, false, 'pp'), ss, false, 'ss'), fc, false);
    initial[scope]!.pins[2]!.note = 'Practice the ending';
    const list = readRetryLists({ getItem: () => JSON.stringify(initial) })[scope]!;
    assert.equal(list.pins[0]!.baseline, 100);
    assert.equal(list.pins[2]!.note, 'Practice the ending');
    const achieved = { ...pp, id: 'better', date: recent, pp: 101, stars: null };
    const perfect = { ...ss, id: 'perfect', date: recent, accuracy: 100, n100: 0, ss: true };
    const rows = [
      { ...pp, pp: 110 },
      ss,
      fc,
      { ...achieved, id: 'same', pp: 100, fc: true },
      { ...achieved, id: 'old', date: historical },
      { ...achieved, id: 'lazer', gameplayLazer: true },
      { ...achieved, id: 'other', playerId: 42 },
      { ...achieved, id: 'other-mode', mode: 1 },
      { ...achieved, id: 'custom', modsJson: '[{"acronym":"DT","settings":{"speed_change":1.2}}]' },
      { ...ss, id: 'imperfect', date: recent },
      { ...perfect, id: 'future', date: '2027-01-01' },
    ];
    assert.ok(report(rows, list, { goal: 'ss' }).pins.every((p) => !p.completion));
    const later = [...rows, achieved, perfect, { ...fc, id: 'cleared', date: recent, fc: true }];
    const resolved = report(later, list, { goal: 'pp' }).pins;
    assert.deepEqual(
      resolved.map((p) => p.target?.id),
      ['pp', 'ss', 'fc'],
    );
    assert.deepEqual(
      resolved.map((p) => p.completion?.id),
      ['better', 'perfect', 'cleared'],
    );
    assert.equal(resolved[2]!.fc?.id, 'cleared');
    assert.equal(buildRetryReport([pp, achieved], options).suggestions.length, 0);
    assert.equal(
      buildRetryReport([pp, { ...achieved, date: historical }], options).suggestions.length,
      1,
    );
  });

  it('resolves linked pins independently and never substitutes a different play for a missing ID', () => {
    const store = new ScoreStore();
    const original = close('original', 4);
    const alias = { ...original, id: 'former', player: 'Earlier', playerId: undefined, pp: 80 };
    const latest = { ...original, id: 'latest', date: recent, pp: 90 };
    const link = { from: 'name:earlier', to: options.player };
    store.load(snapshot([latest, alias, original]), undefined, [link]);
    const lists = pinRetry(pinRetry({}, alias, false, 'pp'), original, false, 'pp');
    const pins = Object.values(lists).flatMap((l) => l.pins);
    const query = { ...options, list: { ...emptyRetryList, pins } };
    const result = store.retry(query);
    assert.equal(result.total, 0);
    assert.deepEqual(
      result.pins.map((p) => p.key),
      pins.map((p) => p.key),
    );
    assert.deepEqual(
      result.pins.map((p) => p.target?.id),
      ['former', 'original'],
    );
    assert.deepEqual(
      result.pins.map((p) => p.completion?.id),
      ['latest', undefined],
    );
    store.load(
      snapshot([latest, original, { ...alias, id: 'unrelated', mapHash: 'unrelated' }]),
      undefined,
      [link],
    );
    assert.deepEqual(
      store.retry(query).pins.map((p) => p.target?.id),
      [undefined, 'original'],
    );
    store.setNameLinks([]);
    const stale = store.retry({ ...options, list: { ...emptyRetryList, pins: [pins[0]!] } });
    assert.equal(stale.pins[0]!.completion, undefined);
    assert.equal(stale.total, 1);
  });

  it('pages the complete ranked set after deduplication and invalidates it on a patch', () => {
    const store = new ScoreStore();
    const scores = Array.from({ length: 53 }, (_, i) => close('target-' + i, 4));
    const repeat = { ...scores[5]!, id: 'again', date: recent };
    store.load(snapshot([...scores, repeat]));
    const first = store.retry(options);
    assert.equal(first.total, 53);
    assert.equal(first.suggestions.length, 20);
    assert.equal(first.suggestions[0]!.score.id, 'again');
    assert.equal(first.suggestions[0]!.attempts, 2);
    const ranked = buildRetryReport([repeat, ...scores.reverse()], options).suggestions;
    assert.equal(ranked.length, 53);
    for (const size of [10, 20, 30, 40, 50]) {
      const last = store.retry({ ...options, page: 999, size });
      assert.equal(last.page, Math.floor(52 / size));
      assert.equal(last.bands, first.bands);
      assert.deepEqual(last.suggestions, ranked.slice(last.page * size));
    }
    store.patch([], [{ ...scores[0]!, fcPp: null }], 'lazer');
    assert.equal(store.retry(options).total, 52);
    const empty = store.retry({ ...options, goal: 'ss', page: 1 });
    assert.equal(empty.total, 0);
    assert.equal(empty.page, 0);
  });

  it('scopes suggestions to a collection while calibrating and checking pins across history', () => {
    const store = new ScoreStore();
    const hash = (n: number) => n.toString(16).padStart(32, '0');
    const history = Array.from({ length: 6 }, (_, i) => play('baseline-' + i, 4));
    const pinned = close('saved', 4);
    const list = pinRetry({}, pinned, false, 'pp')[scope]!;
    store.load(
      snapshot([
        ...history,
        pinned,
        { ...pinned, id: 'better', date: recent, pp: 101 },
        close(hash(1), 4),
        close(hash(2), 6),
        close(hash(3), 4),
      ]),
    );
    const collection = { id: 'practice', revision: 'r1', label: 'Practice', exclude: false };
    const bytes = Uint8Array.from(Buffer.from(hash(1) + hash(2), 'hex')).buffer;
    store.setCollection(bytes, collection.id, collection.revision, 2);
    const query = { ...options, list, collection };
    const result = store.retry(query);
    // Six recent baselines and the improvement on the saved map are all outside the collection.
    assert.equal(result.bands[0]!.maps, 7);
    assert.equal(result.pins[0]!.completion?.id, 'better');
    assert.deepEqual(
      result.suggestions.map((s) => s.score.id),
      [hash(1)],
    );
    const excluded = store.retry({ ...query, collection: { ...collection, exclude: true } });
    assert.deepEqual(
      excluded.suggestions.map((s) => s.score.id),
      [hash(3)],
    );
    assert.throws(
      () => store.retry({ ...query, collection: { ...collection, revision: 'old' } }),
      /unavailable/,
    );
  });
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
