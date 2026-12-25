import { expect, test } from '@playwright/test';
import { build } from 'vite';
import type { PaintView } from '../modules/replay-viewer/src/model.ts';
import { readLazer } from '../modules/replay-viewer/src/skin-layout.ts';

const view: PaintView = {
  map: {
    mode: 0,
    title: '',
    artist: '',
    creator: '',
    version: '',
    od: 5,
    ar: 5,
    cs: 5,
    offset: 0,
    stackLeniency: 0.7,
    objects: [1000, 1200].map((time) => ({
      kind: 'circle',
      time,
      end: time,
      x: 256,
      y: 192,
      spans: 1,
      path: [],
      ticks: [],
      combo: false,
      sound: 0,
    })),
  },
  replay: {
    player: 'Example',
    mode: 0,
    hash: 'example',
    rate: 1.5,
    accuracy: 98.2,
    combo: 2,
    misses: 0,
    score: 12_345,
    mods: 64,
    date: '',
    version: 20260101,
    frames: [
      [0, 256, 192, 0],
      [985, 256, 192, 5],
      [1010, 256, 192, 0],
      [1215, 256, 192, 5],
      [1500, 256, 192, 0],
    ],
  },
  skin: { name: 'Test preset', flat: true, colors: ['#64cde9'], images: {}, sounds: {} },
  second: null,
  time: 1250,
  trails: false,
  colors: ['#ffdb64', '#fa71b8'],
  showHidden: true,
  showFlashlight: true,
  cursorSize: 1,
};

test('playback keeps simulated score, PP and rate-adjusted UR across completion and reverse seeks', async ({
  page,
}) => {
  const result = await build({
    configFile: false,
    logLevel: 'error',
    build: {
      write: false,
      lib: { entry: 'modules/replay-viewer/src/paint.ts', name: 'HudTest', formats: ['iife'] },
    },
  });
  const bundle = Array.isArray(result) ? result[0] : result;
  if (!bundle || !('output' in bundle)) throw Error('Expected a browser bundle');
  await page.addScriptTag({ content: bundle.output[0].code });
  const authored = readLazer(
    { InstantiationInfo: 'ArgonSkin' },
    { Version: 1, DrawableInfo: { global: [], osu: [] } },
    null,
    new Set(),
  );
  const resultFrames = await page.evaluate(
    ({ snapshot, authored }) => {
      const view: PaintView = JSON.parse(snapshot);
      const { paint, hasPlaybackHud } = Reflect.get(
        window,
        'HudTest',
      ) as typeof import('../modules/replay-viewer/src/paint.ts');
      const canvas = document.createElement('canvas');
      canvas.width = 1000;
      canvas.height = 750;
      const ctx = canvas.getContext('2d', { willReadFrequently: true })!;
      const labels: string[] = [];
      const original = ctx.fillText.bind(ctx);
      ctx.fillText = (label, ...args) => {
        if (ctx.font.includes('Trebuchet')) labels.push(label);
        original(label, ...args);
      };
      function at(time: number, skin = view.skin) {
        paint(ctx, { ...view, time, skin });
        return labels.splice(0);
      }
      const intro = at(0);
      const live = at(1250);
      view.replay.simulated = [300, 619];
      view.replay.estimates = [
        [985, 1.5],
        [1215, 3.2],
      ];
      const final = at(2000);
      const seek = at(1000);
      const skin = { ...view.skin, lazer: authored };
      const empty = at(1250, skin);
      // The stable canvas moves the playfield down by eight game units,
      // but must still mask the top-left pixel when FL is active.
      const flash = { ...view, replay: { ...view.replay, mods: view.replay.mods | 1024 } };
      paint(ctx, flash);
      const flashlight = ctx.getImageData(0, 0, 1, 1).data[3];
      paint(ctx, { ...flash, showFlashlight: false });
      const flashlightOff = ctx.getImageData(0, 0, 1, 1).data[3];
      return {
        intro,
        live,
        final,
        seek,
        empty,
        authoredHasHud: hasPlaybackHud(skin, 0),
        flashlight,
        flashlightOff,
      };
    },
    { snapshot: JSON.stringify(view), authored },
  );
  const labels = ['PP unavailable · Status unknown', 'stable · emulated'];
  expect(resultFrames.intro).toEqual([...labels, '00000000', '100.00%', '0×', '— UR']);
  expect(resultFrames.live).toEqual([...labels, '≈00000600', '100.00%', '2×', '100.0 UR']);
  expect(resultFrames.final).toEqual([
    '≈3.2 pp · Status unknown',
    labels[1],
    '≈00000619',
    '100.00%',
    '2×',
    '100.0 UR',
  ]);
  expect(resultFrames.seek).toEqual([
    '≈1.5 pp · Status unknown',
    labels[1],
    '≈00000300',
    '100.00%',
    '1×',
    '— UR',
  ]);
  expect(resultFrames.empty).toEqual([]);
  expect(resultFrames.authoredHasHud).toBe(true);
  expect(resultFrames.flashlight).toBe(255);
  expect(resultFrames.flashlightOff).toBe(0);
});
