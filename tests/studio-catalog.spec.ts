import { expect, test } from '@playwright/test';
import { catalog, family, hudCatalog, inspect } from '../modules/skin-studio/src/catalog';

function png(width: number, height: number) {
  const bytes = Buffer.alloc(24);
  bytes.set([137, 80, 78, 71, 13, 10, 26, 10]);
  bytes.writeUInt32BE(13, 8);
  bytes.write('IHDR', 12, 'ascii');
  bytes.writeUInt32BE(width, 16);
  bytes.writeUInt32BE(height, 20);
  return bytes.toString('base64');
}
const encode = (name: string) => Buffer.from(name).toString('base64');

test('catalog covers all native modes, menu states, sound sets and qualified editor components', () => {
  for (const [id, mode] of [
    ['hitcircle', 0],
    ['taikobigcircle', 1],
    ['fruit-pear', 2],
    ['mania-key1d', 3],
  ] as const) {
    expect(catalog.find((entry) => entry.id === id)?.modes).toContain(mode);
  }
  expect(catalog.find((entry) => entry.id === 'scorebar-bg')?.modes).toEqual([]);
  for (const id of ['selection-mods-over', 'mode-osu-med', 'songselect-top', 'songselect-bottom']) {
    expect(catalog.find((entry) => entry.id === id)?.scene).toBe('song-select');
  }
  for (const id of [
    'drum-hitwhistle',
    'normal-hitclap',
    'soft-sliderslide',
    'taiko-drum-hitfinish',
  ]) {
    expect(catalog.find((entry) => entry.id === id)?.kind).toBe('sound');
  }
  expect(hudCatalog).toHaveLength(65);
  expect(new Set(hudCatalog.map((entry) => entry.type)).size).toBe(65);
  expect(hudCatalog.find((entry) => entry.id === 'SkinnableSprite')).toMatchObject({
    type: 'osu.Game.Skinning.SkinnableSprite, osu.Game',
    addable: true,
    client: 'lazer',
  });
  expect(hudCatalog.find((entry) => entry.id === 'AimErrorMeter')).toMatchObject({
    type: 'osu.Game.Rulesets.Osu.HUD.AimErrorMeter, osu.Game.Rulesets.Osu',
    modes: [0],
    addable: false,
  });
  expect(hudCatalog.find((entry) => entry.id === 'LegacyRankingPanel')).toMatchObject({
    scene: 'results',
    addable: false,
  });
});

test('asset family pairs SD and HD, recognized frame names and numbered samples', () => {
  expect(family('hit300-10@2x.PNG')).toBe('hit300');
  expect(family('roller/sliderb12.png')).toBe('roller/sliderb');
  expect(family('taiko/pippidonclear6@2x.png')).toBe('taiko/pippidonclear');
  expect(family('mania-noteSH-2.png')).toBe('mania-notesh');
  expect(family('soft-hitnormal5.ogg')).toBe('soft-hitnormal');
  expect(family('key-press-4.wav')).toBe('key-press');
  expect(family('selection-mods-over.png')).toBe('selection-mods');
  expect(family('mode-osu-med.png')).toBe('mode-osu-med');
  expect(family('ranking-S-small.png')).toBe('ranking-s-small');
  expect(family('score-2@2x.png')).toBe('score-2');
  expect(family('Taiko\\draft-2.png')).toBe('taiko/draft-2');
});

test('preflight reports collisions, gaps, density mismatches and missing references', async () => {
  const files = {
    'hit300-0.png': png(10, 10),
    'hit300-0@2x.png': png(22, 20),
    'hit300-2.png': png(10, 10),
    'castles/Cloud.png': png(17, 20),
    'Castles/moon.png': png(17, 20),
    'Moon.png': png(20, 20),
    'moon.PNG': png(20, 20),
    shade: encode('path collision'),
    'shade/overlay.png': png(12, 12),
    'invalid./panel.png': png(12, 12),
    'normal-hitnormal.wav': '',
    'normal-hitnormal.ogg': '',
    'skin.ini': encode(
      '[Mania]\nKeys: 4\nKeyImage1: not-found\nNoteImage1: castles/cloud\n[Fonts]\nScorePrefix: fancy',
    ),
    'mainhudcomponents.json': encode(
      JSON.stringify({
        DrawableInfo: {
          global: [
            {
              Type: 'osu.Game.Skinning.SkinnableSprite, osu.Game',
              Settings: { sprite_name: 'missing-sprite.png' },
            },
            {
              Type: 'osu.Game.Skinning.SkinnableSprite, osu.Game',
              Settings: { sprite_name: 'Castles/Moon.png' },
            },
          ],
        },
      }),
    ),
  };
  const issues = await inspect(files);
  expect(issues.filter((entry) => entry.fatal).map((entry) => entry.file)).toEqual(
    expect.arrayContaining(['Castles/moon.png', 'moon.PNG', 'shade', 'invalid./panel.png']),
  );
  expect(issues.filter((entry) => !entry.fatal).map(({ message }) => message)).toEqual(
    expect.arrayContaining([
      expect.stringContaining('Frame 1 is missing'),
      expect.stringContaining('@2x dimensions'),
      expect.stringContaining('Stable plays normal-hitnormal.wav first'),
      expect.stringContaining('KeyImage1 references a missing image'),
      expect.stringContaining('its zero glyph is missing'),
      expect.stringContaining('Referenced image missing-sprite.png'),
    ]),
  );
  expect(issues.filter((entry) => entry.file === 'mainhudcomponents.json')).toHaveLength(1);
  expect(issues.filter((entry) => entry.file === 'skin.ini')).toHaveLength(2);
  expect(files['hit300-0.png']).toBe(png(10, 10));
});

test('inherited defaults and intentionally transparent image pixels need no preflight changes', async () => {
  expect(
    await inspect({
      'skin.ini': encode('[Fonts]\nHitCirclePrefix: default\nScorePrefix: score\n[Mania]\nKeys: 4'),
      'overlay.png': png(1, 1),
      'nested/.readme': encode('retained'),
      'readme.txt': encode('retained'),
    }),
  ).toEqual([]);
});
