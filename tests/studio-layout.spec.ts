import { counterGroups } from '../modules/pp-counter/src/lazer.mjs';
import { test, expect } from '@playwright/test';
import {
  addGroup,
  addCounterGroup,
  exportHud,
  addLayer,
  anchorPoint,
  changeLayer,
  copyLayer,
  layers,
  newLazer,
  previewLayout,
} from '../modules/skin-studio/src/layout.ts';
import { decodeSkinText, encodeSkinText } from '../modules/skin-studio/src/layout-text.ts';

const hudFile = 'MainHUDComponents.json';
const spriteType = 'osu.Game.Skinning.SkinnableSprite, osu.Game';

function nativeLayout(files: Record<string, string>, key = hudFile) {
  return JSON.parse(decodeSkinText(files[key]!));
}

test('new lazer skin retains editable base HUD and saves independently scoped user art', () => {
  const skin = newLazer('Morning 雪');
  expect(decodeSkinText(skin['skin.ini']!)).toContain('Name: Morning 雪');
  const original = layers(skin, 0);
  const health = original.find((layer) => layer.name === 'LegacyHealthDisplay');
  expect(health?.inherited).toBe(true);
  const changed = changeLayer(skin, 0, health!.id, { x: 42, y: -5 });
  expect(layers(changed, 0).find((layer) => layer.id === health!.id)).toMatchObject({
    x: 42,
    y: -5,
    inherited: false,
  });
  expect(nativeLayout(changed).DrawableInfo.osu).toBeUndefined();
  expect(changed['skin.ini']).toBe(skin['skin.ini']);

  const files = { ...changed, 'images/雪.png': 'AQID' };
  const next = addLayer(files, 3, 'SkinnableSprite', spriteType, 'images/雪.png', {
    scope: 'mania',
    x: -70,
  });
  const art = layers(next, 3).find((layer) => layer.image === 'images/雪.png')!;
  expect(art).toMatchObject({ x: -70, scope: 'mania', anchor: 'Centre' });
  expect(layers(next, 0).some((layer) => layer.image)).toBe(false);
  expect(nativeLayout(next).DrawableInfo.mania.at(-1).Settings.sprite_name).toBe('images/雪.png');
  expect(anchorPoint(art.anchor)).toEqual([0.5, 0.5]);
});

test('editing a native layer preserves its unknown fields, surrounding nodes and original path', () => {
  const entry = {
    Type: spriteType,
    Position: { x: -10, y: 30, ExtraComponent: 0 },
    Outline: { Level: 3 },
    Anchor: 'BottomRight',
    Origin: 33,
    Scale: { X: -1, Y: 2 },
    Settings: { sprite_name: 'snow.png', opacity: 0.7, reserved_setting: ['kept'] },
    Children: [
      {
        Type: 'Future.Widget, Future',
        Position: { X: 1 },
        Settings: { Extra: null },
        FutureData: 62,
      },
    ],
  };
  const other = { Type: 'Unknown.Component, Unknown', TestProperty: 'kept' };
  const source = {
    Version: 99,
    Extra: { Keep: true },
    DrawableInfo: { global: [other, entry], taiko: [other], unknown_mode: [other] },
  };
  const files = {
    'mainHUDcomponents.JSON': encodeSkinText(JSON.stringify(source)),
    'snow.png': 'AQID',
  };
  const layersBefore = layers(files, 0);
  expect(layersBefore[1]).toMatchObject({
    x: -10,
    y: 30,
    scaleX: -1,
    scaleY: 2,
    anchor: 'BottomRight',
    origin: 'TopRight',
  });
  expect(layersBefore[2]).toMatchObject({ id: 'global:1.0', parentId: 'global:1' });
  const moved = changeLayer(files, 0, 'global:1', { x: 20, opacity: 0.25 });
  const value = nativeLayout(moved, 'mainHUDcomponents.JSON');
  expect(value).toEqual({
    ...source,
    DrawableInfo: {
      ...source.DrawableInfo,
      global: [
        other,
        {
          ...entry,
          Position: { x: 20, y: 30, ExtraComponent: 0 },
          Settings: { ...entry.Settings, opacity: 0.25 },
        },
      ],
    },
  });
  expect(moved['snow.png']).toBe(files['snow.png']);
  const reordered = changeLayer(moved, 0, 'global:1', 'up');
  expect(nativeLayout(reordered, 'mainHUDcomponents.JSON').DrawableInfo.global[1]).toEqual(other);
  const removed = changeLayer(reordered, 0, 'global:0.0', 'delete');
  expect(nativeLayout(removed, 'mainHUDcomponents.JSON').DrawableInfo.global[0].Children).toEqual(
    [],
  );
});

test('a legacy array keeps its migration version and invalid layout remains untouched', () => {
  const old = { [hudFile]: encodeSkinText(JSON.stringify([{ Type: spriteType }])) };
  const edited = changeLayer(old, 0, 'global:0', { x: 2 });
  expect(nativeLayout(edited)).toMatchObject({
    Version: 0,
    DrawableInfo: { global: [{ Position: { X: 2, Y: 0 } }] },
  });
  const invalid = { [hudFile]: encodeSkinText('{ malformed') };
  expect(layers(invalid, 0)).toEqual([]);
  expect(() => addLayer(invalid, 0, 'SkinnableSprite', spriteType, 'snow.png')).toThrow(
    /layout could not be read/,
  );
  expect(decodeSkinText(invalid[hudFile]!)).toBe('{ malformed');
});

test('playfield and global HUD save to separate native targets', () => {
  const files = addLayer(
    newLazer('Practice'),
    2,
    'SkinnableSprite',
    spriteType,
    'badge.png',
    'playfield',
  );
  expect(nativeLayout(files, 'Playfield.json').DrawableInfo.fruits[0].Type).toBe(spriteType);
  expect(layers(files, 2, 'playfield')[0]).toMatchObject({ image: 'badge.png', scope: 'fruits' });
  expect(layers(files, 1, 'playfield')).toEqual([]);
  expect(layers(files, 2).some((layer) => layer.image)).toBe(false);
});

test('the inherited Triangles preview reflects native attachments without materializing draft', () => {
  const skin = {
    'skininfo.json': encodeSkinText(
      JSON.stringify({ InstantiationInfo: 'osu.Game.Skinning.TrianglesSkin, osu.Game' }),
    ),
  };
  const preview = previewLayout(skin, 1);
  expect(skin).not.toHaveProperty(hudFile);
  const projected = nativeLayout(preview).DrawableInfo;
  expect(layers(skin, 1).map((layer) => layer.name)).toContain('DefaultScoreCounter');
  expect(
    projected.global.some((entry: { Type: string }) => entry.Type.includes('LegacyScoreCounter')),
  ).toBe(false);
  expect(
    projected.taiko.some((entry: { Type: string }) => entry.Type.includes('SpectatorList')),
  ).toBe(true);
  const exact = previewLayout(preview, 1);
  expect(exact).toBe(preview);
});

test('copying a native HUD layer preserves its scope, descendants, settings and image family', () => {
  const container = {
    Type: 'osu.Game.Skinning.SkinnableContainer, osu.Game',
    Position: { X: 240, Y: -24 },
    Anchor: 36,
    Future: { GroupName: 'Scene art' },
    Children: [
      {
        Type: spriteType,
        Settings: { sprite_name: 'Paint/Moon.png', opacity: 0.5, FutureOption: ['opaque data'] },
        FutureShape: [0, 1, 2],
      },
      {
        Type: 'Unknown.Component, Unknown',
        Settings: { FutureSetting: { engine: 3 } },
      },
    ],
  };
  const donor = {
    [hudFile]: encodeSkinText(JSON.stringify({ Version: 1, DrawableInfo: { mania: [container] } })),
    'Paint/Moon.png': 'AQID',
    'Paint/Moon@2x.png': 'BAUG',
    'Paint/Moon-0.png': 'BwgJ',
    'Different/Moon.png': 'CgsM',
  };
  const saved = {
    Version: 1,
    Future: ['kept'],
    DrawableInfo: { mania: [], taiko: [], global: [] },
  };
  const files = { [hudFile]: encodeSkinText(JSON.stringify(saved)), 'stable.png': 'DQ4P' };
  const combined = copyLayer(files, donor, 3, 'mania:0');
  expect(nativeLayout(combined)).toEqual({
    ...saved,
    DrawableInfo: { mania: [container], taiko: [], global: [] },
  });
  expect(combined).toMatchObject({
    'Paint/Moon.png': 'AQID',
    'Paint/Moon@2x.png': 'BAUG',
    'Paint/Moon-0.png': 'BwgJ',
    'stable.png': 'DQ4P',
  });
  expect(combined['Different/Moon.png']).toBeUndefined();
  expect(nativeLayout(files)).toEqual(saved);
  expect(() => copyLayer(files, donor, 0, 'mania:0')).toThrow(/game mode/);
});

test('a conflicting sprite family is isolated and copying a nested layer keeps its ancestors', () => {
  const sprite = {
    Type: spriteType,
    Position: { X: 15, Y: 30 },
    Settings: { sprite_name: 'ART/Glow.PNG', future_setting: true },
  };
  const donorRoot = {
    Type: 'osu.Game.Skinning.SkinnableContainer, osu.Game',
    Position: { X: 320, Y: -48 },
    Children: [{ Type: 'Unknown.Component, Unknown', Settings: { unused: 'neighbor' } }, sprite],
  };
  const donor = {
    [hudFile]: encodeSkinText(
      JSON.stringify({ Version: 1, DrawableInfo: { global: [donorRoot] } }),
    ),
    'ART/Glow.PNG': 'AQID',
    'ART/Glow@2x.PNG': 'BAUG',
  };
  const files = {
    [hudFile]: encodeSkinText(JSON.stringify({ Version: 1, DrawableInfo: { global: [] } })),
    'art/glow@2x.png': 'BwgJ',
    'studio art 1/Reserved.png': 'CgsM',
  };
  const combined = copyLayer(files, donor, 2, 'global:0.1');
  expect(nativeLayout(combined).DrawableInfo.global).toEqual([
    {
      ...donorRoot,
      Children: [
        { ...sprite, Settings: { ...sprite.Settings, sprite_name: 'Studio Art 2/ART/Glow.PNG' } },
      ],
    },
  ]);
  expect(combined).toMatchObject({
    'art/glow@2x.png': 'BwgJ',
    'studio art 1/Reserved.png': 'CgsM',
    'Studio Art 2/ART/Glow.PNG': 'AQID',
    'Studio Art 2/ART/Glow@2x.PNG': 'BAUG',
  });
  expect(combined['ART/Glow.PNG']).toBeUndefined();
});

test('HUD groups preserve siblings and flatten only at export with composed transforms', () => {
  const original = { global: [{ Type: 'Existing', Custom: true }], mania: [{ Type: 'Other' }] };
  const files = {
    [hudFile]: encodeSkinText(JSON.stringify({ Version: 1, DrawableInfo: original })),
  };
  const player = addGroup(files, 'Player Info');
  const map = addGroup(player.files, 'Current Map Info');
  const edited = changeLayer(map.files, 0, player.id, {
    anchor: 'BottomRight',
    origin: 'Centre',
    x: -320,
    y: -160,
    scale: 2,
    rotation: 90,
  });
  const native = nativeLayout(exportHud(edited)).DrawableInfo;
  expect(native.mania).toEqual(original.mania);
  expect(native.global[0]).toEqual(original.global[0]);
  const exported = layers(exportHud(edited), 0).filter((l) => l.scope === 'global');
  expect(exported.map((l) => l.name)).toEqual([
    'Existing',
    'BoxElement',
    'PlayerFlag',
    'PlayerName',
    'PlayerTeamFlag',
    'BoxElement',
    ...Array(5).fill('BeatmapAttributeText'),
  ]);
  expect(exported[1]).toMatchObject({
    anchor: 'BottomRight',
    scale: 2,
    rotation: 90,
    opacity: 0.86,
    width: 340,
    height: 64,
  });
  expect(exported[1]!.x).toBeCloseTo(-256);
  expect(exported[1]!.y).toBeCloseTo(-500);
  expect(exported[2]!.x).toBeCloseTo(-290);
  expect(exported[2]!.y).toBeCloseTo(-472);
  expect(exported[3]!.width).toBeUndefined();
  expect(exported[6]!.width).toBeUndefined();
  expect(exported.slice(-5).map((l) => l.attribute)).toEqual([5, 7, 4, 9, 2]);
  expect(layers(edited, 3).filter((l) => l.group)).toHaveLength(2);
  const removed = changeLayer(edited, 0, player.id, 'delete');
  expect(layers(removed, 0).some((l) => l.name === 'PlayerName')).toBe(false);
  expect(layers(removed, 0).filter((l) => l.name === 'BeatmapAttributeText')).toHaveLength(5);
  expect(nativeLayout(files).DrawableInfo).toEqual(original);
});

test('repeat HUD groups are independent and invalid HUD data cannot be overwritten', () => {
  const one = addGroup(newLazer('Test'), 'Current Map Info');
  const two = addGroup(one.files, 'Current Map Info');
  const changed = changeLayer(two.files, 0, two.id, { x: 300 });
  expect(
    layers(changed, 0)
      .filter((l) => l.group)
      .map((l) => l.x),
  ).toEqual([24, 300]);
  expect(() =>
    addGroup({ [hudFile]: encodeSkinText('{"DrawableInfo":{"global":{}}}') }, 'Player Info'),
  ).toThrow(/Repair/);
});

test('all PP groups flatten to native counters without replacing other scopes or siblings', () => {
  const sibling = { Type: 'Future.Widget', Extra: true };
  const data = {
    Version: 1,
    Custom: 12,
    DrawableInfo: {
      global: [sibling],
      osu: [],
      taiko: [sibling],
      catch: [],
      mania: [],
      other: [sibling],
    },
  };
  const files = { [hudFile]: encodeSkinText(JSON.stringify(data)) };
  expect(counterGroups).toHaveLength(6);
  for (const group of counterGroups) {
    const added = addCounterGroup(files, group);
    expect(layers(added.files, 0).find((l) => l.id === added.id)).toMatchObject({
      group: true,
      name: group.name + ' PP',
    });
    const moved = changeLayer(added.files, 0, added.id, { x: 200, y: 300 });
    const output = nativeLayout(exportHud(moved));
    expect(output.Custom).toBe(12);
    expect(JSON.stringify(output)).not.toContain('Studio.');
    const hud = output.DrawableInfo;
    expect(hud.global[0]).toEqual(sibling);
    expect(hud.other).toEqual([sibling]);
    expect(hud.fruits).toBeUndefined();
    expect(hud.taiko[0]).toEqual(sibling);
    const pp = hud.global.find((item: { Type: string }) =>
      item.Type.includes('PerformancePointsCounter'),
    );
    expect(pp).toBeTruthy();
    if (group.id === 'needle') expect(pp.Position).toEqual({ X: 278, Y: 335 });
    for (const mode of ['osu', 'taiko', 'catch', 'mania']) {
      const combos = hud[mode].filter((item: { Type: string }) =>
        item.Type.includes('ComboCounter'),
      );
      expect(combos).toHaveLength(group.id === 'mono' ? 0 : 1);
      if (group.id === 'needle') expect(combos[0].Position).toEqual({ X: 502, Y: 335 });
    }
  }
  expect(nativeLayout(files)).toEqual(data);
});

test('PP exports retain legacy migration, inherited defaults and independent transforms', () => {
  const needle = counterGroups.find((g) => g.id === 'needle')!;
  const old = addCounterGroup({ [hudFile]: encodeSkinText('[]') }, needle);
  const legacy = nativeLayout(exportHud(old.files));
  expect(legacy.Version).toBe(0);
  expect(legacy.DrawableInfo.global.at(-1).Type).toContain('ComboCounter');
  expect(legacy.DrawableInfo.osu).toBeUndefined();
  const first = addCounterGroup(newLazer('Counters'), needle);
  const second = addCounterGroup(first.files, needle);
  const moved = changeLayer(second.files, 0, second.id, { x: 400 });
  const native = nativeLayout(exportHud(moved)).DrawableInfo;
  expect(native.global.length).toBeGreaterThan(12);
  expect(native.fruits.slice(-2).map((l: { Position: { X: number } }) => l.Position.X)).toEqual([
    342, 702,
  ]);
});

test('PP groups refuse malformed or over-budget layouts before changing a skin', () => {
  const orbit = counterGroups.find((g) => g.id === 'orbit')!;
  const insert = (DrawableInfo: unknown, Version: unknown = 1) =>
    addCounterGroup(
      {
        [hudFile]: encodeSkinText(JSON.stringify({ Version, DrawableInfo })),
      },
      orbit,
    );
  expect(() => insert({ global: [], mania: {} })).toThrow(/Repair/);
  expect(() => insert({ global: [] }, true)).toThrow(/version/);
  const item = { Type: 'BoxElement' };
  expect(() => insert({ global: Array(2047).fill(item) })).toThrow(/too many/);
  // Studio can hold the group, but export must expand its combo into all four modes.
  expect(() =>
    insert({
      global: [],
      osu: [{ Children: Array(2040).fill(item) }],
      taiko: [],
      mania: [],
      fruits: [],
    }),
  ).toThrow(/too many/);
});
