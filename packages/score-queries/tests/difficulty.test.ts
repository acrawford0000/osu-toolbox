import { test } from 'node:test';
import assert from 'node:assert/strict';
import { playedDifficulty } from '../src/difficulty.ts';

const map = Object.freeze({ mode: 0, ar: 9, od: 8, hp: 5, cs: 4 });
test('per-play stats convert hit time and approach time, retaining precision and the base revision', () => {
  const play = (mods: number) => playedDifficulty(map, { mode: 0, mods })!;
  assert.ok(Math.abs(play(64).ar - (10 + 1 / 3)) < 1e-12);
  assert.equal(play(512).ar, play(64).ar);
  assert.equal(play(256).ar, 5 + (1200 - 800) / 150);
  assert.equal(play(16 | 64).ar, 11);
  assert.equal(play(16).od, 10);
  assert.equal(play(16).hp, 7);
  assert.equal(play(16).cs, 5.2);
  assert.equal(play(2).od, 4);
  assert.equal(play(2).cs, 2);
  assert.equal(play(2).hp, 2.5);
  assert.equal(play(0).ar, 9);
  assert.equal(playedDifficulty(map, { mode: 0, mods: 64, rate: null }), null);
});
test('lazer clock settings, DA and native mania keys are specific to the attempt', () => {
  const modsJson = JSON.stringify([
    { acronym: 'DT', settings: { speed_change: 1.2 } },
    { acronym: 'DA', settings: { approach_rate: 8.8, drain_rate: 4.6 } },
  ]);
  const stats = playedDifficulty(map, { mode: 0, mods: 0, modsJson })!;
  assert.equal(stats.ar.toFixed(1), '9.5');
  assert.equal(stats.hp, 4.6);
  assert.equal(playedDifficulty({ ...map, mode: 3 }, { mode: 3, mods: 2 })?.cs, 4);
  assert.equal(playedDifficulty(map, { mode: 0, mods: 64, modsJson: '[]' })?.ar, 9);
  assert.equal(playedDifficulty(map, { mode: 0, mods: 0, modsJson: '[{"acronym":"WU"}]' }), null);
});
