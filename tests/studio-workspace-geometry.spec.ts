import { test, expect } from '@playwright/test';
import type { Skin } from '../modules/replay-viewer/src/model.ts';
import { encodeSkinText } from '../modules/skin-studio/src/layout-text.ts';
import { addLayer, changeLayer, layers, newLazer } from '../modules/skin-studio/src/layout.ts';
import {
  movePatch,
  resizePatch,
  scenePlacements,
  snapOffset,
} from '../modules/skin-studio/src/layout-geometry.ts';

const emptySkin: Skin = {
  name: 'Test',
  colors: [],
  sounds: {},
  images: {},
  flat: false,
};

test('song select edits stay scene-local and use matching anchors at every preview ratio', () => {
  let skin = addLayer(
    newLazer('Sample'),
    0,
    'BoxElement',
    'osu.Game.Skinning.Components.BoxElement, osu.Game',
    undefined,
    { scene: 'song-select', x: -64, y: -40 },
  );
  const scene = 'song-select';
  skin = changeLayer(skin, 0, 'global:0', { anchor: 'BottomRight', origin: 'BottomRight' }, scene);
  expect(layers(skin, 0, 'hud').some((l) => l.name === 'BoxElement')).toBe(false);
  const nodes = layers(skin, 0, scene);
  const wide = scenePlacements(nodes, 21 / 9, scene, 0, emptySkin)[0]!;
  const narrow = scenePlacements(nodes, 4 / 3, scene, 0, emptySkin)[0]!;
  expect(wide.anchor).toEqual([1728, 728]);
  expect(narrow.anchor).toEqual([960, 728]);
  expect(wide.handle).toEqual([1568, 680]);
  expect(movePatch(wide, 12, -8)).toEqual({ x: -52, y: -48 });
  expect(resizePatch(wide, -24, -20)).toEqual({ width: 184, height: 68 });
});

test('nested layer transforms keep movement in parent space', () => {
  const skin = {
    'SongSelect.json': encodeSkinText(
      JSON.stringify({
        Version: 1,
        DrawableInfo: {
          global: [
            {
              Type: 'osu.Game.Skinning.SkinnableContainer, osu.Game',
              Width: 200,
              Height: 120,
              Rotation: 90,
              Position: { X: 200, Y: 150 },
              Scale: { X: 2, Y: 2 },
              Children: [
                {
                  Type: 'osu.Game.Skinning.Components.BoxElement, osu.Game',
                  Width: 64,
                  Height: 30,
                  Anchor: 18,
                  Origin: 18,
                  Position: { X: 10, Y: 0 },
                },
              ],
            },
          ],
        },
      }),
    ),
  };
  const nodes = layers(skin, 0, 'song-select');
  const child = scenePlacements(nodes, 16 / 9, 'song-select', 0, emptySkin)[1]!;
  expect(child.anchor[0]).toBeCloseTo(80);
  expect(child.anchor[1]).toBeCloseTo(370);
  expect(movePatch(child, -6, 20)).toEqual({ x: 20, y: 3 });
  expect(resizePatch(child, -20, 32)).toEqual({ width: 96, height: 50 });
});

test('alignment and grid snapping compute bounded logical movement', () => {
  let skin = addLayer(
    newLazer('Sample'),
    0,
    'BoxElement',
    'osu.Game.Skinning.Components.BoxElement, osu.Game',
    undefined,
    { scene: 'song-select' },
  );
  skin = changeLayer(
    skin,
    0,
    'global:0',
    { anchor: 'TopLeft', origin: 'TopLeft', x: 44, y: 44 },
    'song-select',
  );
  const nodes = layers(skin, 0, 'song-select');
  const layout = scenePlacements(nodes, 4 / 3, 'song-select', 0, emptySkin);
  expect(snapOffset(layout[0]!, layout, -40, -40, 4 / 3, 'align')).toEqual([-44, -44]);
  const grid = snapOffset(layout[0]!, layout, 4, -4, 4 / 3, 'grid');
  expect(grid[0]).toBeCloseTo(7.2);
  expect(grid[1]).toBeCloseTo(-5.6);
  expect(snapOffset(layout[0]!, layout, 7, -2, 4 / 3, 'off')).toEqual([7, -2]);
});
