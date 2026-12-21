import { expect, test } from '@playwright/test';
import { readLazer } from '../modules/replay-viewer/src/skin-layout.ts';
import { pressesPerSecond, skinInput } from '../modules/replay-viewer/src/skin-input.ts';
import type { Beatmap, Frame, Replay } from '../modules/replay-viewer/src/model.ts';

test('native fallback HUD follows absent scopes and respects configured empty scopes', () => {
  const warnings = new Set<string>();
  const legacy = readLazer(null, null, null, warnings);
  expect(legacy.hud[0]?.map((item) => item.name)).toEqual([
    'LegacyScoreCounter',
    'LegacyAccuracyCounter',
    'LegacySongProgress',
    'LegacyHealthDisplay',
    'LegacyDefaultComboCounter',
    'LegacyKeyCounterDisplay',
    'LegacyBarHitErrorMeter',
  ]);
  const scoped = readLazer(
    { InstantiationInfo: 'osu.Game.Skinning.ArgonSkin, osu.Game' },
    { Version: 1, DrawableInfo: { global: [], osu: [], taiko: [{ Type: 'BoxElement' }] } },
    { Version: 1, DrawableInfo: { global: [], fruits: [], mania: [{ Type: 'SkinnableSprite' }] } },
    warnings,
  );
  expect(scoped.hud[0]).toEqual([]);
  expect(scoped.hudVisible[0]).toBe(true);
  expect(scoped.hud[1]?.map((item) => item.name)).toEqual(['BoxElement']);
  expect(scoped.hud[3]?.map((item) => item.name)).toContain('ArgonComboCounter');
  expect(scoped.overlays[2]).toEqual([]);
  expect(scoped.overlays[3]?.map((item) => item.name)).toEqual(['SkinnableSprite']);
});

test('legacy HUD migration preserves supported descendants without instantiating unknown classes', () => {
  const warnings = new Set<string>();
  const skin = readLazer(
    { InstantiationInfo: 'DefaultSkin' },
    [
      { Type: 'LegacyComboCounter' },
      { Type: 'ExtensionContainer', Children: [{ Type: 'BoxElement', Width: 0, Height: 20 }] },
    ],
    null,
    warnings,
  );
  expect(skin.base).toBe('triangles');
  expect(skin.hud[0]?.map((item) => item.name)).toEqual([
    'SkinnableContainer',
    'LegacyComboCounter',
  ]);
  expect(skin.hud[0]?.[0]?.children[0]).toMatchObject({ name: 'BoxElement', height: 20 });
  expect(skin.hud[0]?.[0]?.children[0]?.width).toBeUndefined();
  expect(warnings).toContain('Unsupported lazer component · ExtensionContainer');
});

test('HUD input counts are deterministic for legacy and lazer standard, mania, taiko and catch', () => {
  const map: Beatmap = {
    mode: 0,
    title: '',
    artist: '',
    creator: '',
    version: '',
    objects: [],
    cs: 4,
    od: 5,
    ar: 5,
    offset: 0,
    stackLeniency: 0,
  };
  function replay(mode: number, frames: Frame[], version = 0): Replay {
    return {
      hash: '',
      player: '',
      mode,
      mods: 0,
      rate: 1.5,
      date: '',
      version,
      accuracy: null,
      misses: 0,
      combo: 0,
      score: 0,
      frames,
    };
  }
  const standardFrames: Frame[] = [
    [0, 100, 100, 1],
    [500, 100, 100, 0],
    [1000, 100, 100, 5],
    [2000, 100, 100, 10],
  ];
  const legacy = replay(0, standardFrames);
  expect(skinInput({ map, replay: legacy, time: 2000 }).map(({ count }) => count)).toEqual([
    1, 1, 1, 0,
  ]);
  expect(skinInput({ map, replay: legacy, time: 550 })[2]).toEqual({
    label: 'M1',
    count: 1,
    active: false,
  });
  expect(pressesPerSecond(legacy, 2000)).toBe(2);
  const lazer = replay(0, standardFrames, 30_000_012);
  expect(skinInput({ map, replay: lazer, time: 2000 }).map(({ count }) => count)).toEqual([2, 1]);
  const mana = replay(3, [
    [0, 5, 0, 0],
    [2000, 8, 0, 0],
  ]);
  expect(
    skinInput({ map: { ...map, mode: 3 }, replay: mana, time: 2000 }).map(({ count }) => count),
  ).toEqual([1, 0, 1, 1]);
  // With a standard source map this is a conversion. Its key count is
  // independent of CS, and the extra recorded keys must stay visible.
  const converted = replay(3, [[0, 24, 0, 0]]);
  expect(skinInput({ map, replay: converted, time: 0 }).map((k) => k.count)).toEqual([
    0, 0, 0, 1, 1, 0,
  ]);
  const taiko = replay(1, [
    [0, 0, 0, 1 | 8],
    [1100, 0, 0, 2],
  ]);
  expect(skinInput({ map, replay: taiko, time: 1100 })[0]).toEqual({
    label: 'Rim L',
    count: 1,
    active: true,
  });
  expect(pressesPerSecond(taiko, 1100)).toBe(3);
  const fruit = replay(2, [
    [0, 0, 0, 1],
    [2000, 0, 0, 0],
  ]);
  expect(skinInput({ map, replay: fruit, time: 2000 })[0]).toEqual({
    label: 'Dash',
    count: 1,
    active: false,
  });
});
