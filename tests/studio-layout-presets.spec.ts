import { expect, test } from '@playwright/test';
import { applyLayout, captureLayout, layers, newLazer } from '../modules/skin-studio/src/layout.ts';
import { decodeSkinText, encodeSkinText } from '../modules/skin-studio/src/layout-text.ts';

const hud = 'MainHUDComponents.json';
const json = (value: unknown) => encodeSkinText(JSON.stringify(value));
const read = (data: string) => JSON.parse(decodeSkinText(data));
const sprite = (name: string) => ({
  Type: 'osu.Game.Skinning.SkinnableSprite, osu.Game',
  Settings: { sprite_name: name, opacity: 0.7 },
});

test('a saved HUD carries native transforms and just the linked artwork for this mode', () => {
  const text = {
    Type: 'osu.Game.Skinning.Components.TextElement, osu.Game',
    Settings: { text: 'Lumière', text_colour: '#abcabc', font: 2, future: [true] },
    Anchor: 'BottomRight',
    Position: { X: -200, Y: 0 },
    Origin: 36,
    UsesFixedAnchor: true,
  };
  const bar = {
    Type: 'osu.Game.Screens.Play.HUD.ArgonHealthDisplay, osu.Game',
    Settings: { accent_colour: '#11bbcc' },
    Scale: { X: 1.4, Y: 0.7 },
    Future: { untouched: 1 },
  };
  const group = {
    Type: 'osu.Game.Skinning.SkinnableContainer, osu.Game',
    Position: { X: 117, Y: -10 },
    Rotation: 30,
    Children: [text, sprite('Art/Flag')],
  };
  const donor = {
    ...newLazer('Donor'),
    [hud]: json({
      Version: 1,
      DrawableInfo: {
        global: [group],
        mania: [bar, sprite('Art/Flag.png')],
        osu: [sprite('ball')],
      },
    }),
    'Art/Flag.png': 'AQID',
    'Art/Flag@2x.png': 'BAUG',
    'Art/Flag-0.png': 'BwgJ',
    'Art/Flag-1@2x.png': 'CgsM',
    'ball.png': 'DQ4P',
    'normal-hitnormal.wav': 'EA==',
    'Results.json': json({ Version: 1, DrawableInfo: { global: [bar] } }),
  };
  const preset = captureLayout(donor, 3, 'hud');
  expect(Object.keys(preset).sort()).toEqual(
    [hud, 'Art/Flag.png', 'Art/Flag@2x.png', 'Art/Flag-0.png', 'Art/Flag-1@2x.png'].sort(),
  );
  expect(read(preset[hud]!)).toEqual({
    Version: 1,
    DrawableInfo: { global: [group], mania: [bar, sprite('Art/Flag.png')] },
  });
  const targetHud = 'mainhudcomponents.JSON';
  const target = {
    ...newLazer('Keep my name'),
    [targetHud]: json({
      Version: 7,
      Custom: { encoding: 'kept' },
      DrawableInfo: { global: [bar], mania: [text], taiko: [text], custom: ['future'] },
    }),
    'ART/flag-4.png': 'AA==',
    'studio art 1/used.png': 'AQ==',
    'Results.json': json({ Version: 1, DrawableInfo: { global: [text] } }),
    'skin.ini': 'Ag==',
    'normal-hitnormal.wav': 'Aw==',
  };
  const before = { ...target };
  const applied = applyLayout(target, preset, 3, 'hud');
  expect(target).toEqual(before);
  expect(applied[hud]).toBeUndefined();
  expect(read(applied[targetHud]!)).toEqual({
    Version: 7,
    Custom: { encoding: 'kept' },
    DrawableInfo: {
      global: [{ ...group, Children: [text, sprite('Studio Art 2/Art/Flag')] }],
      mania: [bar, sprite('Studio Art 2/Art/Flag.png')],
      taiko: [text],
      custom: ['future'],
    },
  });
  for (const [path, bytes] of Object.entries(target))
    if (path !== targetHud) expect(applied[path]).toBe(bytes);
  for (const [path, bytes] of Object.entries(preset))
    if (path !== hud) expect(applied['Studio Art 2/' + path]).toBe(bytes);
  expect(applyLayout(applied, preset, 3, 'hud')).toEqual(applied);
  expect(() => applyLayout(target, preset, 1, 'hud')).toThrow(/scene and game mode/);
  expect(() => applyLayout(target, preset, 3, 'results')).toThrow(/scene and game mode/);
});

test('case and Unicode aliases never overwrite a second texture', () => {
  const donor = {
    [hud]: json({ Version: 1, DrawableInfo: { global: [sprite('Lumière')], mania: [] } }),
    'Lumière.png': 'AQID',
  };
  const other = { 'LUMIE\u0300RE.PNG': 'BAUG' };
  const result = applyLayout(other, captureLayout(donor, 3, 'hud'), 3, 'hud');
  expect(result).toMatchObject({ ...other, 'Studio Art 1/Lumière.png': 'AQID' });
  expect(() => captureLayout({ ...donor, ...other }, 3, 'hud')).toThrow(/conflicting image paths/);
});

test('HUD fallbacks are captured from the source skin while playfield keeps catch aliases', () => {
  const source = newLazer('Classic');
  const captured = captureLayout(source, 3, 'hud');
  expect(source[hud]).toBeUndefined();
  const target = {
    'skininfo.json': json({ InstantiationInfo: 'osu.Game.Skinning.TrianglesSkin, osu.Game' }),
  };
  const actual = layers(applyLayout(target, captured, 3, 'hud'), 3);
  expect(actual.some((layer) => layer.inherited)).toBe(false);
  expect(actual.map((layer) => layer.name)).toEqual(layers(source, 3).map((layer) => layer.name));

  const entry = { Type: 'Future.Widget, Future', Position: { X: 42, Y: -11 } };
  const preset = captureLayout(
    {
      'Playfield.json': json({ Version: 1, DrawableInfo: { catch: [entry], osu: [] } }),
    },
    2,
    'playfield',
  );
  const applied = applyLayout(
    {
      'Playfield.json': json({
        Version: 1,
        DrawableInfo: { global: [entry], catch: [], taiko: [entry] },
      }),
    },
    preset,
    2,
    'playfield',
  );
  expect(read(applied['Playfield.json']!).DrawableInfo).toEqual({
    global: [],
    catch: [entry],
    taiko: [entry],
  });
});

for (const [scene, key] of [
  ['song-select', 'SongSelect.json'],
  ['results', 'Results.json'],
] as const) {
  test(scene + ' presets carry only global layers and refuse unsafe or unreadable sources', () => {
    const item = { Type: 'Future.Label, Future', Anchor: 34 };
    const preset = captureLayout(
      {
        [key]: json({ Version: 1, DrawableInfo: { global: [item], osu: [sprite('other')] } }),
        'other.png': 'AQID',
      },
      0,
      scene,
    );
    expect(Object.keys(preset)).toEqual([key]);
    expect(read(preset[key]!).DrawableInfo).toEqual({ global: [item] });
    const result = applyLayout(
      {
        [key]: json({ Version: 1, DrawableInfo: { global: [], osu: [item] } }),
      },
      preset,
      2,
      scene,
    );
    expect(read(result[key]!).DrawableInfo).toEqual({ global: [item], osu: [item] });
    expect(() => captureLayout({}, 0, scene)).toThrow(/Add a layer/);
    expect(() => captureLayout({ [key]: encodeSkinText('{ malformed') }, 0, scene)).toThrow(
      /could not be read/,
    );
    expect(() =>
      captureLayout(
        {
          [key]: json({ Version: 1, DrawableInfo: { global: [sprite('../flag.png')] } }),
          '../flag.png': 'AQID',
        },
        0,
        scene,
      ),
    ).toThrow(/invalid file name/);
    const inherited = captureLayout(
      {
        [key]: json({ Version: 1, DrawableInfo: { global: [sprite('missing')] } }),
      },
      1,
      scene,
    );
    expect(() => applyLayout({ 'missing.png': 'AQID' }, inherited, 1, scene)).toThrow(/missing/);
  });
}
