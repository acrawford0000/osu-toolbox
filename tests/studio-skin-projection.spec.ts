import { expect, test } from '@playwright/test';
import { build } from 'vite';
import type { PaintView, Skin } from '../modules/replay-viewer/src/model.ts';
import { readLegacy } from '../modules/replay-viewer/src/skin-layout.ts';
import { orderSkinFiles } from '../modules/replay-viewer/src/skin-priority.ts';

type Projection = typeof import('../modules/replay-viewer/src/paint.ts') &
  typeof import('../modules/replay-viewer/src/skin.ts') &
  typeof import('../modules/skin-studio/src/layout.ts');
declare const ProjectionTest: Projection;

test('a full Studio draft and its gameplay-only Viewer projection paint the same taiko skin', async ({
  page,
}) => {
  const built = await build({
    configFile: false,
    logLevel: 'error',
    plugins: [
      {
        name: 'studio-projection-test',
        transform(code, id) {
          if (id.endsWith('/paint.ts'))
            return (
              code +
              '\nexport {parseSkin} from "./skin.ts"; export {previewLayout} from "../../skin-studio/src/layout.ts";'
            );
        },
      },
    ],
    build: {
      write: false,
      lib: {
        entry: 'modules/replay-viewer/src/paint.ts',
        name: 'ProjectionTest',
        formats: ['iife'],
      },
    },
  });
  const output = Array.isArray(built) ? built[0] : built;
  if (!output || !('output' in output)) throw Error('Expected a browser bundle');
  await page.addScriptTag({ content: output.output[0].code });
  const result = await page.evaluate(async () => {
    const { parseSkin, previewLayout, paint } = ProjectionTest;
    function art(size: number, colour: string) {
      const c = document.createElement('canvas');
      c.width = c.height = size;
      const ctx = c.getContext('2d')!;
      ctx.fillStyle = colour;
      ctx.fillRect(0, 0, size, size);
      return c.toDataURL().split(',')[1]!;
    }
    // Two alternate graphics alone fill 32 MP. Avoid allocating those
    // pixels on CI while actually decoding and rendering the gameplay PNGs.
    const large = art(3, '#012345');
    for (const dimension of ['naturalWidth', 'naturalHeight']) {
      const get = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, dimension)!.get!;
      Object.defineProperty(HTMLImageElement.prototype, dimension, {
        configurable: true,
        get(this: HTMLImageElement) {
          return this.src.endsWith(large) ? 4000 : get.call(this);
        },
      });
    }
    const json = (value: unknown) => btoa(JSON.stringify(value));
    const overlay = (sprite_name: string) => ({
      Type: 'SkinnableSprite',
      Settings: { sprite_name },
    });
    const game = {
      'skininfo.json': json({ Name: 'Drums', InstantiationInfo: 'LegacySkin' }),
      'skin.ini': btoa(
        '[Fonts]\nScorePrefix: UI\\Numbers\n[Mania]\nKeys: 4\nNoteImage0: Columns/Red.png',
      ),
      'MainHUDComponents.json': json({
        Version: 1,
        DrawableInfo: {
          global: [
            { Type: 'LegacyHealthDisplay' },
            { Type: 'LegacyScoreCounter', Anchor: 33, Origin: 33, Position: { X: -18, Y: 25 } },
          ],
          taiko: [],
        },
      }),
      'Playfield.json': json({
        Version: 1,
        DrawableInfo: {
          taiko: [{ Type: 'SkinnableContainer', Children: [overlay('Logo/Badge.png')] }],
        },
      }),
      'Logo/Badge@2x.png': art(32, '#cf2535'),
      'UI/Numbers-0.png': art(24, '#53a7ef'),
      'Columns/Red-0.png': art(32, '#eb4751'),
      'scorebar-bg.png': art(90, '#296bbb'),
      'scorebar-colour.png': art(64, '#a622f1'),
      'taiko-bar-left@2x.PNG': art(256, '#0a0a0a'),
      'taiko-bar-right.png': art(48, '#242424'),
      'taiko-drum-inner.png': art(44, '#955014'),
      'taikohitcircle@2x.png': art(128, '#ffffff'),
      'taikohitcircleoverlay.png': art(64, '#ffffff10'),
    };
    const full = Object.freeze({
      'Extra/Alternate@2x.png': large,
      'play-skip-0@2x.png': large,
      'ranking-panel@2x.png': large,
      'songselect-top@2x.png': large,
      'Display/Banner.png': art(128, '#1f509c'),
      'SongSelect.json': json({
        Version: 1,
        DrawableInfo: { global: [overlay('Display/Banner.png')] },
      }),
      ...game,
    });
    const audio = new AudioContext();
    try {
      const viewer = await parseSkin(game, audio);
      const files = previewLayout(full, 1);
      const menu = await parseSkin(files, audio, undefined, 'song-select');
      const ranking = await parseSkin(files, audio, { files, skin: menu }, 'results');
      const studio = await parseSkin(files, audio, { files, skin: ranking }, 'hud');
      const canvas = document.createElement('canvas');
      canvas.width = 640;
      canvas.height = 480;
      const ctx = canvas.getContext('2d', { willReadFrequently: true })!;
      const view: PaintView = {
        map: {
          mode: 1,
          title: 'Synthetic',
          artist: '',
          version: '',
          creator: '',
          cs: 4,
          ar: 5,
          od: 5,
          offset: 0,
          stackLeniency: 0.7,
          objects: [0, 2].map((sound, i) => ({
            time: 1040 + i * 500,
            end: 1040 + i * 500,
            x: 120,
            y: 90,
            kind: 'circle',
            path: [],
            ticks: [],
            spans: 1,
            sound,
            combo: false,
          })),
        },
        replay: {
          mode: 1,
          player: 'A',
          hash: '',
          date: '',
          version: 0,
          rate: 1,
          mods: 0,
          score: 0,
          combo: 0,
          accuracy: null,
          misses: 0,
          health: { initial: 1, points: [[0, 0.8, 0]] },
          frames: [
            [0, 0, 0, 0],
            [1040, 0, 0, 1],
            [2100, 0, 0, 0],
          ],
        },
        skin: viewer,
        second: null,
        time: 900,
        colors: ['#ffd065', '#c07dfa'],
        trails: false,
        showHidden: false,
        showFlashlight: false,
        cursorSize: 1,
      };
      const frame = (skin: Skin, time: number) => {
        paint(ctx, { ...view, skin, time, previewHud: skin === studio });
        return canvas.toDataURL();
      };
      const pixels = (skin: Skin) =>
        Object.values(skin.images).reduce(
          (sum, img) => sum + img.naturalWidth * img.naturalHeight,
          0,
        );
      const same = [900, 1050].map((time) => frame(studio, time) === frame(viewer, time));
      // Lazer recordings can omit HP. Never fill a recorded play with Studio's Auto sample.
      view.replay = { ...view.replay, health: undefined };
      return {
        unchanged: files === full,
        missing: Object.keys(viewer.images).filter(
          (key) => viewer.images[key]!.src !== studio.images[key]?.src,
        ),
        same: [...same, frame(studio, 1050) === frame(viewer, 1050)],
        stage: [
          !!menu.images['songselect-top'],
          !!menu.images['display/banner'],
          !!ranking.images['ranking-panel'],
        ],
        sizes: [menu, ranking, studio].map(pixels),
        limited: studio.warnings?.includes('Some images exceeded the decoded pixel budget.'),
      };
    } finally {
      await audio.close();
    }
  });
  expect(result).toMatchObject({
    unchanged: true,
    missing: [],
    same: [true, true, true],
    stage: [true, true, true],
    limited: true,
  });
  for (const size of result.sizes) expect(size).toBeLessThanOrEqual(32_000_000);
});

test('HD upgrades reserve a complete animation at one density before extras', () => {
  // The planner only needs the 24-byte PNG prefix. At 2x these two
  // frames take the entire budget before the health meter is counted.
  function header(size: number) {
    const bytes = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAAB', 'base64');
    bytes.writeUInt32BE(size, 16);
    bytes.writeUInt32BE(size, 20);
    return bytes.toString('base64');
  }
  const entries = Object.entries({
    'archive/alternative@2x.png': header(3000),
    'taiko-hit0-0@2x.png': header(4000),
    'taiko-hit0-1@2x.png': header(4000),
    'taiko-hit0-0.png': header(2000),
    'taiko-hit0-1.png': header(2000),
    'scorebar-bg@2x.png': header(500),
  });
  const ordered = orderSkinFiles(entries, readLegacy(''), undefined, undefined, 'hud', undefined);
  expect(ordered.map(({ file }) => file).slice(0, 3)).toEqual([
    'scorebar-bg@2x.png',
    'taiko-hit0-0.png',
    'taiko-hit0-1.png',
  ]);
});
