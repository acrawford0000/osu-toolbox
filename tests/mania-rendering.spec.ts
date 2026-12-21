import { expect, test } from '@playwright/test';
import { build } from 'vite';
import {
  maniaLayout,
  maniaMotion,
  recordedScroll,
} from '../modules/replay-viewer/src/mania-layout.ts';
import { chart } from '../modules/replay-viewer/src/playfield.ts';
import { readLegacy } from '../modules/replay-viewer/src/skin-layout.ts';
import { builtins } from '../modules/replay-viewer/src/skin.ts';
import type { PaintView } from '../modules/replay-viewer/src/model.ts';
import { recording } from './replay-recording.ts';

function fixture() {
  const { beatmap: map, replay } = recording();
  map.mode = replay.mode = 3;
  replay.mods = 0;
  map.cs = 4;
  map.timing = [{ time: 0, beatLength: 400, velocity: 1 }];
  map.objects = [{ ...map.objects[0]!, x: 64, time: 1000, end: 1000 }];
  replay.frames = [
    [0, 0, 20, 0],
    [1000, 1, 20, 0],
    [1100, 0, 18, 0],
    [2000, 0, 18, 0],
  ];
  return { map, replay };
}

test('mania speed follows frame Y, including seeking, rate mods and absent values', () => {
  const { map, replay } = fixture();
  expect(recordedScroll(replay, map, -500)).toBe(30);
  expect(recordedScroll(replay, map, 1100)).toBe(27);
  expect(recordedScroll(replay, map, 1099)).toBe(30);
  const dt = { ...replay, rate: 1.5, mods: 64 };
  dt.frames = [[0, 0, 10.66667, 0]];
  expect(recordedScroll(dt, map, 0)).toBe(24);
  expect(recordedScroll({ ...replay, frames: [[0, 0, 0, 0]] }, map, 0)).toBeUndefined();
  expect(recordedScroll({ ...replay, frames: [[0, 256, -500, 0]] }, map, 0)).toBeUndefined();
  expect(recordedScroll({ ...replay, mode: 0 }, map, 0)).toBeUndefined();
  expect(recordedScroll({ ...replay, auto: true }, map, 0)).toBeUndefined();
});

test('mania uses osu! scroll units, integrates SV, and keeps overrides out of the recording', () => {
  const { map, replay } = fixture();
  map.timing!.push({ time: 900, beatLength: 400, velocity: 2 });
  const scene = { map, replay, time: 800, data: chart(map) };
  const a = maniaMotion(scene);
  const b = maniaMotion({ ...scene, maniaSpeed: 15 });
  expect(a.distance(900)).toBeCloseTo(105.0065, 2);
  expect(a.distance(1000)).toBeCloseTo(315.0196, 2);
  expect(b.distance(1000)).toBeCloseTo(a.distance(1000) / 2);
  expect(maniaMotion(scene).distance(1000)).toBe(a.distance(1000));
  expect(
    maniaMotion({ ...scene, replay: { ...replay, rate: 1.5 }, maniaSpeed: 30 }).distance(1000),
  ).toBeCloseTo(210.013, 2);
  expect(maniaMotion({ ...scene, time: 850, maniaSpeed: 30 }).visible).toEqual([0]);
});

test('mania selects the requested key count and fits the complete width in narrow panes', () => {
  const legacy = readLegacy(
    '[Mania]\nKeys: 4\nColumnWidth: 60,40,40,60\nColumnSpacing: 2,5,2\nColumnStart: 310\nHitPosition: 480\n[Mania]\nKeys: 7\nColumnWidth: 50\nWidthForNoteHeightScale: 42\nHitPosition: 420\nUpsideDown: 1',
  );
  const skin = { ...builtins[0]!, legacy };
  const four = maniaLayout(skin, 4, 853);
  const seven = maniaLayout(skin, 7, 853);
  expect(four.lanes.map((l) => l.x)).toEqual([0, 62, 107, 149]);
  expect(four).toMatchObject({ left: 310, width: 209, line: 480, heightScale: 40 });
  expect(seven).toMatchObject({ width: 350, line: 420, heightScale: 42, upsideDown: true });
  const narrow = maniaLayout(skin, 7, 200);
  expect(narrow.width * narrow.fit + narrow.left).toBeCloseTo(200);
});

test('legacy mania draws full-width note faces, pressed keys, stage and hold artwork', async ({
  page,
}) => {
  for (const [file, name] of [
    ['paint', 'Paint'],
    ['skin', 'Skin'],
    ['mania-layout', 'Mania'],
  ] as const) {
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
  const samples = await page.evaluate(async ({ map, replay }) => {
    const { paint } = Reflect.get(
      window,
      'Paint',
    ) as typeof import('../modules/replay-viewer/src/paint.ts');
    const { parseSkin } = Reflect.get(
      window,
      'Skin',
    ) as typeof import('../modules/replay-viewer/src/skin.ts');
    const { maniaLaneColor } = Reflect.get(
      window,
      'Mania',
    ) as typeof import('../modules/replay-viewer/src/mania-layout.ts');
    function context(w: number, h: number) {
      const canvas = document.createElement('canvas');
      canvas.width = w;
      canvas.height = h;
      return canvas.getContext('2d', { willReadFrequently: true })!;
    }
    function image(color: string, w = 32, h = w) {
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
            [
              '[General]',
              'Version: 2.7',
              '[Mania]',
              'Keys: 4',
              'ColumnStart: 160',
              'HitPosition: 420',
              'ColumnWidth: 60,60,60,60',
              'ColumnLineWidth: 0,0,0,0,0',
              'BarlineHeight: 0',
              'JudgementLine: 0',
              'StageHint: Art\\Hint',
              'StageLeft: Art\\Border',
              'Colour1: 17,34,51',
              'NoteImage0: Art\\Arrow.png',
              'KeyImage0: Art\\Key',
              'KeyImage0D: Art\\Down',
              'NoteImage1H: Art\\Head',
              'NoteImage1L: Art\\Body',
              'NoteImage1T: Art\\Tail',
              '[Mania]',
              'Keys: 7',
              'ColumnStart: 160',
              'ColumnWidth: 40',
              'UpsideDown: 1',
              'HitPosition: 420',
              'NoteImage0: Art\\Circle',
            ].join('\r\n'),
          ),
          'art/arrow-0@2x.png': image('#ff0000', 128),
          'art/key@2x.png': image('#4477aa', 128, 160),
          'art/down@2x.png': image('#0044ff', 128, 160),
          'art/border.png': image('#cc0099', 32, 768),
          'art/hint.png': image('#ffaa00', 128, 8),
          'art/head.png': image('#aa3377', 60, 16),
          'art/body.png': image('#009977'),
          'art/tail.png': image('#ff6699', 60, 16),
          'art/circle.png': image('#22eeee'),
          'lightingN.png': image('#000000', 128),
        },
        audio,
      );
      const ctx = context(640, 480);
      const view: PaintView = {
        map,
        replay,
        skin,
        second: null,
        time: 900,
        colors: ['#72ddee', '#ffaabb'],
        trails: false,
        showHidden: false,
        showFlashlight: false,
        cursorSize: 1,
      };
      const point = (x: number, y: number) =>
        Array.from(ctx.getImageData(x, y, 1, 1).data).slice(0, 3);
      map.objects.push({ ...map.objects[0]!, kind: 'hold', x: 192, time: 1000, end: 1200 });
      paint(ctx, view);
      const notes = [point(165, 256), point(217, 309), point(185, 318)];
      const hold = [point(230, 310), point(230, 180), point(230, 97)];
      const stage = [point(148, 320), point(180, 420), point(185, 432)];
      paint(ctx, { ...view, time: 1000 });
      const pressed = point(185, 432);
      const outside = ctx.getImageData(122, 406, 1, 1).data[3];
      paint(ctx, { ...view, maniaSpeed: 10 });
      const slow = point(185, 360);
      paint(ctx, view);
      const restored = point(185, 360);
      paint(ctx, { ...view, map: { ...map, cs: 7 } });
      return {
        notes,
        hold,
        stage,
        pressed,
        outside,
        slow,
        restored,
        seven: point(185, 195),
        colors: [maniaLaneColor(skin, 4, 0), maniaLaneColor(skin, 7, 0)],
      };
    } finally {
      await audio.close();
    }
  }, fixture());
  expect(samples.notes).toEqual([
    [255, 0, 0],
    [255, 0, 0],
    [17, 34, 51],
  ]);
  expect(samples.hold).toEqual([
    [170, 51, 119],
    [0, 153, 119],
    [255, 102, 153],
  ]);
  expect(samples.stage).toEqual([
    [204, 0, 153],
    [255, 170, 0],
    [68, 119, 170],
  ]);
  expect(samples.pressed).toEqual([0, 68, 255]);
  expect(samples.outside).toBe(0);
  expect(samples.slow).toEqual([255, 0, 0]);
  expect(samples.restored).toEqual([17, 34, 51]);
  expect(samples.seven).toEqual([34, 238, 238]);
  expect(samples.colors).toEqual(['#ff0000', '#22eeee']);
});
