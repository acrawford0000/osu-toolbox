import assert from 'node:assert/strict';
import { test } from 'node:test';
import { demoScores } from '../src/demo.ts';
import {
  defaultFilters,
  criteria,
  filterScores,
  funModState,
  matchesRecordingMods,
  modOptions,
  modPatch,
  modSelection,
  scoreMods,
} from '../src/index.ts';

const plays = [0, 64, 576, 72, 578, 8].map((mods, i) => ({
  ...demoScores()[0]!,
  id: String(i),
  mods,
  modsDisplay: '',
  modsJson: '',
}));

test('score and recording filters share inclusive, strict and No Mod rules', () => {
  for (const [mod, mode, expected] of [
    ['DT', 'contains', [64, 576, 72, 578]],
    ['DT', 'exact', [64, 576]],
    ['NC', 'contains', [64, 576, 72, 578]],
    ['HDDT', 'exact', [72]],
    ['DTEZ', 'contains', [578]],
    ['NM', 'contains', [0]],
    ['', 'exact', [0, 64, 576, 72, 578, 8]],
  ] as const) {
    const selection = modSelection(mod, mode);
    const filtered = filterScores(plays, { ...defaultFilters, ...modPatch(selection) });
    assert.deepEqual(
      filtered.map((p) => p.mods),
      expected,
    );
    assert.deepEqual(
      plays.filter((p) => matchesRecordingMods(scoreMods(p), selection)).map((p) => p.mods),
      expected,
    );
  }
  assert.equal(matchesRecordingMods('Unknown', modSelection('NM', 'contains')), false);
  assert.equal(matchesRecordingMods('Unknown', modSelection('', 'contains')), true);
});

test('individual lazer fun mods form an exact subset in strict mode', () => {
  const candidates = ['BR', 'AD', 'BRAD', 'ADBRDT', 'BRZZ'].map((display, index) => ({
    ...plays[0]!,
    id: String(index),
    gameplayLazer: true,
    modsJson: JSON.stringify(display.match(/../g)!.map((acronym) => ({ acronym }))),
  }));
  for (const [query, mode, expected] of [
    ['BR', 'contains', ['BR', 'BRAD', 'ADBRDT', 'BRZZ']],
    ['BR', 'exact', ['BR']],
    ['ADBR', 'contains', ['BRAD', 'ADBRDT']],
    ['ADBR', 'exact', ['BRAD']],
  ] as const) {
    const selection = modSelection(query, mode);
    const filtered = filterScores(candidates, { ...defaultFilters, ...modPatch(selection) });
    assert.deepEqual(filtered.map(scoreMods), expected);
    assert.deepEqual(
      candidates.map(scoreMods).filter((display) => matchesRecordingMods(display, selection)),
      expected,
    );
    assert.equal(matchesRecordingMods('Unknown', selection), false);
  }
});

test('Fun is an additional any-of condition on each recorded ruleset, including saved filters', () => {
  const selected = modSelection('HD', 'contains', true);
  const only = modSelection('', 'contains', true);
  const inputs = [
    [0, 'HDBR'],
    [0, 'HDADDT'],
    [1, 'HDBR'],
    [1, 'HDAS'],
    [2, 'HDAS'],
    [2, 'HDFF'],
    [2, 'HDSY'],
    [3, 'HDSY'],
    [3, 'HDWU'],
    [0, 'BR'],
    [1, 'HD'],
    [0, 'NM'],
    [0, 'HDZZ'],
  ] as const;
  const rows = inputs.map(([mode, display], index) => ({
    ...plays[0]!,
    id: String(index),
    mode,
    source: 'lazer' as const,
    gameplayLazer: true,
    modsJson: JSON.stringify(
      display === 'NM' ? [] : display.match(/../g)!.map((acronym) => ({ acronym })),
    ),
  }));
  const saved = JSON.parse(JSON.stringify({ ...defaultFilters, mode: '', ...modPatch(selected) }));
  assert.deepEqual(modSelection(saved.mod, saved.modMatch, saved.anyFun), selected);
  const ids = (filters: typeof defaultFilters) =>
    filterScores(rows, filters).map((row) => Number(row.id));
  assert.deepEqual(ids(saved), [0, 1, 3, 5, 6, 8]);
  assert.deepEqual(ids({ ...saved, mode: '2' }), [5, 6]);
  assert.deepEqual(ids({ ...saved, excludedMods: ['DT'] }), [0, 3, 5, 6, 8]);
  assert.deepEqual(ids({ ...saved, modMatch: 'exclude' }), [9]);
  assert.deepEqual(ids({ ...saved, ...modPatch(only) }), [0, 1, 3, 5, 6, 8, 9]);
  const summary = criteria(saved, '');
  assert.deepEqual(summary.find((item) => item.label === 'Any Fun mod')?.patch, { anyFun: false });
  assert.deepEqual(summary.find((item) => item.label === 'Includes HD')?.patch, { mod: '' });
  for (const choice of [selected, only]) {
    assert.deepEqual(
      rows
        .filter((row) => matchesRecordingMods(scoreMods(row), choice, row.mode))
        .map((row) => Number(row.id)),
      ids({ ...saved, ...modPatch(choice) }),
    );
    assert.equal(matchesRecordingMods('Unknown', choice, 0), false);
    assert.equal(matchesRecordingMods('HDBR', choice, 4), false);
    assert.equal(funModState(choice, ''), 'checked');
    assert.throws(() => modPatch({ ...choice, strict: true }), /individual mods/);
    assert.throws(() => modPatch({ ...choice, values: ['NM'] }), /No Mod/);
  }
});

test('explicit Fun subsets stay separate from group activation across rulesets and Strict', () => {
  const subset = modSelection('HDADBR', 'contains');
  assert.equal(funModState(subset, ''), 'mixed');
  assert.equal(funModState(subset, '0'), 'mixed');
  assert.equal(funModState(subset, '1'), 'unchecked');
  const strict = modPatch({ ...subset, strict: true });
  const restored = modSelection(strict.mod, strict.modMatch, strict.anyFun);
  assert.equal(funModState(restored, '0'), 'mixed');
  assert.deepEqual(restored, { values: ['HD', 'AD', 'BR'], strict: true });
  assert.equal(matchesRecordingMods('BRHDAD', restored, 0), true);
  assert.equal(matchesRecordingMods('BRHD', restored, 0), false);
  const options = modOptions().options;
  for (const code of 'TR WG SI GR DF WU WD BR AD MU NS MG RP AS FR BU SY DP BM FF MF'.split(' ')) {
    assert.ok(options.find((option) => option.value === code && option.title !== code));
  }
});

test('lazer acronyms, custom settings and existing exclusions retain the original play', () => {
  const lazer = {
    ...plays[0]!,
    modsJson: JSON.stringify([
      { acronym: 'NC', settings: { speed_change: 1.3 } },
      { acronym: 'EZ' },
    ]),
  };
  assert.equal(scoreMods(lazer), 'NCEZ');
  assert.deepEqual(filterScores([lazer], { ...defaultFilters, mod: 'DT' }), [lazer]);
  assert.deepEqual(filterScores([lazer], { ...defaultFilters, mod: 'DT', modMatch: 'exact' }), []);
  assert.deepEqual(filterScores([lazer], { ...defaultFilters, excludedMods: ['DT'] }), []);
  assert.deepEqual(
    filterScores([lazer], { ...defaultFilters, mod: 'NC', modMatch: 'exclude' }),
    [],
  );
  assert.equal(scoreMods(lazer), 'NCEZ');
  assert.equal(
    modOptions(['NC', 'DT']).options.filter((o) => o.value === 'DT' || o.value === 'NC').length,
    1,
  );
});
