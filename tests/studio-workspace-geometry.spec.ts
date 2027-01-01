import { test, expect } from '@playwright/test';
import type { Skin } from '../modules/replay-viewer/src/model.ts';
import { encodeSkinText } from '../modules/skin-studio/src/layout-text.ts';
import { addLayer, changeLayer, layers, newLazer } from '../modules/skin-studio/src/layout.ts';
import {
  previewBounds,
  movePatch,
  resizePatch,
  scenePlacements,
  snapOffset,
} from '../modules/skin-studio/src/layout-geometry.ts';

// SongSelect's 768-unit layout is fitted between the toolbar and footer.
const unit = (768 - 40 - 50) / 768;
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
  expect(wide.anchor).toEqual([1792 - 64 * unit, 718 - 40 * unit]);
  expect(narrow.anchor).toEqual([1024 - 64 * unit, 718 - 40 * unit]);
  expect(wide.handle).toEqual([1792 - 224 * unit, 718 - 88 * unit]);
  expect(movePatch(wide, 12 * unit, -8 * unit)).toEqual({ x: -52, y: -48 });
  expect(resizePatch(wide, -24 * unit, -20 * unit)).toEqual({ width: 184, height: 68 });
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
  expect(child.anchor[0]).toBeCloseTo(80 * unit);
  expect(child.anchor[1]).toBeCloseTo(40 + 370 * unit);
  const point = previewBounds(child, 16 / 9);
  expect(point.matrix[1]).toBeCloseTo(2 * unit);
  expect(point.matrix[2]).toBeCloseTo(-2 * unit);
  expect(movePatch(child, 1, 0).y).toBeCloseTo(-1 / (2 * unit), 4);
  // Centre origin moves both edges, doubling the width delta.
  expect(resizePatch(child, 0, 1).width).toBeCloseTo(64 + 1 / unit, 4);
  expect(movePatch(child, -6 * unit, 20 * unit)).toEqual({ x: 20, y: 3 });
  expect(resizePatch(child, -20 * unit, 32 * unit)).toEqual({ width: 96, height: 50 });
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
  expect(snapOffset(layout[0]!, layout, -40, -40, 4 / 3, 'align')).toEqual([
    -44 * unit,
    -44 * unit,
  ]);
  const grid = snapOffset(layout[0]!, layout, 4, -4, 4 / 3, 'grid');
  expect(grid[0]).toBeCloseTo(51.2 - 44 * unit);
  expect(grid[1]).toBeCloseTo(76.8 - 40 - 44 * unit);
  expect(snapOffset(layout[0]!, layout, 7, -2, 4 / 3, 'off')).toEqual([7, -2]);
});

test('real screen proportions, field templates and layer edits share one anchor model', () => {
  const scene = 'song-select';
  const skin = {
    'SongSelect.json': encodeSkinText(
      JSON.stringify({
        Version: 1,
        DrawableInfo: {
          global: [
            {
              Type: 'osu.Game.Skinning.Components.BeatmapAttributeText, osu.Game',
              Anchor: 17,
              Origin: 9,
              Position: { x: -196, y: 16 },
              Scale: { x: 0.6, y: 0.6 },
              Settings: { attribute: 4, template: '{Label}: {Value}' },
            },
          ],
        },
      }),
    ),
  };
  const placement = (files: Record<string, string>, title = 'Paper Skies') =>
    scenePlacements(layers(files, 0, scene), 16 / 9, scene, 0, emptySkin, undefined, title)[0]!;
  const p = placement(skin);
  expect(p.text).toBe('Star Rating: 4.35');
  expect((p.anchor[0] * 1080) / 768).toBeCloseTo(716.7, 0);
  expect((p.anchor[1] * 1080) / 768).toBeCloseTo(76.1, 0);
  const moved = changeLayer(
    skin,
    0,
    'global:0',
    {
      ...movePatch(p, 16 * unit, 4 * unit),
      attribute: 13,
      template: '{Label}: {Value} · {BPM} BPM',
    },
    scene,
  );
  expect(placement(moved).text).toBe('Max PP: 192 · 172 BPM');
  expect(placement(moved, 'Moonlit Station').text).toBe('Max PP: 48 · 138 BPM');
  expect(placement(moved).anchor[1]).toBeCloseTo(p.anchor[1] + 4 * unit);
});

test('every catalog Results layer has preview geometry and stays in the global scene', async () => {
  const { hudCatalog } = await import('../modules/skin-studio/src/catalog.ts');
  const { resultSize, scoreText } = await import('../modules/skin-studio/src/result-components.ts');
  let files = newLazer('Results');
  const entries = hudCatalog.filter((entry) => entry.scene === 'results');
  expect(entries).toHaveLength(15);
  const { recording } = await import('./replay-recording');
  expect(scoreText({ attribute: 6, template: '{Label} {Value}' }, 'XH', recording().replay)).toBe(
    'Rank SS',
  );
  for (const entry of entries) {
    expect(entry.addable).toBe(true);
    if (entry.id !== 'ScoreAttributeText') expect(resultSize(entry.id, 1024)).toBeDefined();
    files = addLayer(files, 0, entry.id, entry.type, undefined, 'results');
  }
  const placements = scenePlacements(layers(files, 3, 'results'), 4 / 3, 'results', 3, emptySkin);
  expect(placements.map((item) => item.layer.name)).toEqual(entries.map((entry) => entry.id));
  const footer = placements.find((item) => item.layer.name === 'ArgonResultsFooter')!;
  expect(footer.layer.movable).toBe(false);
  expect(footer.bottomRight).toEqual([1024, 768]);
  expect(files['MainHUDComponents.json']).toBeUndefined();
});
