import { expect, test } from '@playwright/test';
import { build } from 'vite';
import type { HitObject, PaintView } from '../modules/replay-viewer/src/model.ts';

test('standard skins preserve sprite dimensions, slider layers and cursor state', async ({
  page,
}) => {
  const entries = [
    ['brush', 'LegacyBrush'],
    ['paint', 'LegacyPaint'],
    ['skin', 'LegacySkin'],
  ];
  for (const [file, name] of entries) {
    const built = await build({
      configFile: false,
      logLevel: 'error',
      build: {
        write: false,
        lib: { entry: 'modules/replay-viewer/src/' + file + '.ts', name, formats: ['iife'] },
      },
    });
    const out = Array.isArray(built) ? built[0] : built;
    if (!out || !('output' in out)) throw Error('Expected a browser bundle');
    await page.addScriptTag({ content: out.output[0].code });
  }
  const result = await page.evaluate(async () => {
    const { legacySprite } = Reflect.get(
      window,
      'LegacyBrush',
    ) as typeof import('../modules/replay-viewer/src/brush.ts');
    const { paint } = Reflect.get(
      window,
      'LegacyPaint',
    ) as typeof import('../modules/replay-viewer/src/paint.ts');
    const { parseSkin } = Reflect.get(
      window,
      'LegacySkin',
    ) as typeof import('../modules/replay-viewer/src/skin.ts');
    function context(w: number, h: number) {
      const canvas = document.createElement('canvas');
      canvas.width = w;
      canvas.height = h;
      return canvas.getContext('2d', { willReadFrequently: true })!;
    }
    function asset(w: number, h: number, color: string) {
      const ctx = context(w, h);
      ctx.fillStyle = color;
      ctx.fillRect(0, 0, w, h);
      return ctx.canvas.toDataURL().split(',')[1]!;
    }
    const audio = new AudioContext();
    try {
      const skin = await parseSkin(
        {
          'skin.ini': btoa(
            '[General]\nVersion: 2.7\nCursorCentre: 0\nCursorRotate: 0\nCursorExpand: 0\n[Colours]\nCombo1: 255,255,255\nSliderBorder: 231,231,231\nSliderTrackOverride: 44,90,30',
          ),
          'cursor@2x.png': asset(96, 48, '#f0b020'),
          'hitcircle@2x.png': asset(256, 256, '#ffffff'),
          'hitcircleoverlay.png': asset(128, 128, '#0033ff'),
          'sliderstartcircle@2x.png': asset(192, 64, '#18a044'),
          'sliderb0.png': asset(64, 32, '#999999'),
          'cursormiddle.png': asset(10, 10, '#ffffff'),
        },
        audio,
      );
      const red = asset(32, 32, 'red');
      const pingPong = await parseSkin(
        {
          'sliderb0.png': red,
          'sliderb1.png': asset(32, 32, 'blue'),
          'sliderb2.png': red,
          'sliderb3@2x.png': red,
        },
        audio,
      );
      const balls = pingPong.animations!.sliderb!;
      const frameOrder = balls.map((frame) => balls.indexOf(frame));
      const canvas = context(640, 480);
      const sample = (x: number, y: number) => Array.from(canvas.getImageData(x, y, 1, 1).data);
      const image = skin.images.cursor!;
      legacySprite(canvas, image, 2, 40, 40, 1, 20, 16, '#808080', false);
      const spriteSample = sample(55, 51);
      const cropSample = sample(61, 47);
      const note: HitObject = {
        kind: 'slider',
        time: 1000,
        end: 2000,
        x: 100,
        y: 100,
        sound: 0,
        spans: 1,
        ticks: [],
        combo: true,
        path: [
          [100, 100],
          [300, 100],
        ],
      };
      const view: PaintView = {
        map: {
          title: '',
          artist: '',
          version: '',
          creator: '',
          stackLeniency: 0.7,
          mode: 0,
          cs: 5,
          ar: 5,
          od: 5,
          offset: 0,
          objects: [note],
        },
        replay: {
          hash: '',
          version: 20250101,
          mode: 0,
          date: '',
          player: '',
          rate: 1,
          mods: 0,
          score: 0,
          misses: 0,
          accuracy: null,
          combo: 0,
          frames: [
            [0, 410, 300, 0],
            [950, 410, 300, 1],
            [1600, 410, 300, 1],
            [2600, 420, 310, 0],
          ],
        },
        skin,
        second: null,
        time: 998,
        colors: ['#ff0000', '#00ffff'],
        trails: false,
        showHidden: false,
        showFlashlight: false,
        cursorSize: 1,
      };
      paint(canvas, view);
      // At 640x480 the stable storyboard alignment moves field and cursor
      // down 8 px. Replaying a lazer recording keeps the field centred.
      const headSkin = sample(171, 156);
      const border = sample(255, 183);
      const interior = sample(255, 156);
      const cursor = sample(486, 361);
      const cursorOutside = sample(465, 358);
      const lazer = { ...view, replay: { ...view.replay, version: 30000001 } };
      paint(canvas, lazer);
      const centredBorder = sample(255, 175);
      const centredCursor = sample(486, 353);
      const pro = await parseSkin(
        {
          'skininfo.json': btoa(JSON.stringify({ Name: 'Pro', InstantiationInfo: 'ArgonProSkin' })),
        },
        audio,
      );
      const argon = await parseSkin(
        {
          'skininfo.json': btoa(JSON.stringify({ Name: 'Argon', InstantiationInfo: 'ArgonSkin' })),
        },
        audio,
      );
      paint(canvas, { ...lazer, skin: pro });
      const proInterior = sample(255, 148);
      const argonRing = Array.from({ length: 70 }, (_, i) => sample(113 + i, 148));
      paint(canvas, { ...lazer, skin: { ...argon, colors: pro.colors } });
      const argonInterior = sample(255, 148);
      return {
        frameOrder,
        spriteSample,
        cropSample,
        headSkin,
        interior,
        border,
        centredBorder,
        centredCursor,
        cursor,
        cursorOutside,
        proInterior,
        argonRing,
        argonInterior,
      };
    } finally {
      await audio.close();
    }
  });
  expect(result.frameOrder).toEqual([0, 1, 0, 3]);
  expect(result.spriteSample).toEqual([120, 88, 16, 255]);
  expect(result.cropSample).toEqual([0, 0, 0, 0]);
  expect(result.headSkin).toEqual([24, 160, 68, 255]);
  expect(result.centredBorder).toEqual(result.border);
  expect(result.centredCursor).toEqual(result.cursor);
  expect(result.border).toEqual([231, 231, 231, 255]);
  expect(result.interior[3]).toBeGreaterThanOrEqual(178);
  expect(result.interior[3]).toBeLessThanOrEqual(179);
  expect(result.cursor).toEqual([240, 176, 32, 255]);
  expect(result.cursorOutside).toEqual([0, 0, 0, 0]);
  expect(result.proInterior[3]).toBeLessThan(result.argonInterior[3]!);
  expect(
    result.argonRing.some((p) => p[0]! > 240 && p[1]! > 240 && p[2]! > 240 && p[3]! > 240),
  ).toBe(true);
});
