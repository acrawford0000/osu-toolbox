import { expect, test } from '@playwright/test';
import { build } from 'vite';
import type { PaintView } from '../modules/replay-viewer/src/model.ts';
import { readLazer, type Drawable } from '../modules/replay-viewer/src/skin-layout.ts';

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
      const measure = ctx.measureText.bind(ctx);
      let count = 0;
      ctx.measureText = (text) => {
        if (ctx.font.includes('Trebuchet')) count++;
        return measure(text);
      };
      const live = at(1250);
      const cold = count;
      const pixels = () => ctx.getImageData(0, 0, canvas.width, canvas.height).data;
      const before = pixels();
      at(1250);
      const warm = count - cold;
      const samePixels = pixels().every((value, index) => value === before[index]);
      view.replay.simulated = [300, 619];
      view.replay.estimates = [
        [985, 1.5],
        [1215, 3.2],
      ];
      const final = at(2000);
      const seek = at(1000);
      const skin = { ...view.skin, lazer: authored };
      const empty = at(1250, skin);
      view.replay.rankedStatus = 'Unavailable';
      const unavailable = at(1250);
      const counters: Drawable[] = [0, 1, 2, 3].map((mode) => ({
        name: mode === 3 ? 'DefaultRankDisplay' : 'DefaultAccuracyCounter',
        anchor: [0, 0],
        origin: [0, 0],
        offset: [0, mode * 36],
        scale: [1, 1],
        settings: { accuracy_display: mode },
        rotation: 0,
        children: [],
      }));
      const projected = { ...skin, lazer: { ...authored, hud: [counters] } };
      const full = at(2000, projected);
      const rewind = at(1000, projected);
      // One late 100 and a cut recording. The second circle still belongs
      // in the projection even after the last recorded frame.
      paint(ctx, {
        ...view,
        time: 1100,
        skin: projected,
        replay: {
          ...view.replay,
          frames: [
            [0, 256, 192, 0],
            [1070, 256, 192, 5],
            [1080, 256, 192, 0],
          ],
        },
      });
      const cut = labels.splice(0);
      // The stable canvas moves the playfield down by eight game units,
      // but must still mask the top-left pixel when FL is active.
      const flash = { ...view, replay: { ...view.replay, mods: view.replay.mods | 1024 } };
      paint(ctx, flash);
      const flashlight = ctx.getImageData(0, 0, 1, 1).data[3];
      paint(ctx, { ...flash, showFlashlight: false });
      const flashlightOff = ctx.getImageData(0, 0, 1, 1).data[3];
      // The last-starting note is a short tap on a second lane. At 3s
      // the earlier hold has 2s left even though the tap is over.
      labels.length = 0;
      const hold = { ...view.map.objects[0]!, x: 64, kind: 'hold' as const, end: 5000 };
      const tap = { ...view.map.objects[1]!, x: 192 };
      paint(ctx, {
        ...view,
        time: 3000,
        map: { ...view.map, mode: 3, cs: 4, objects: [hold, tap] },
        replay: {
          ...view.replay,
          mode: 3,
          mods: 0,
          rate: 1,
          frames: [
            [0, 0, 192, 0],
            [1000, 1, 192, 0],
            [1200, 3, 192, 0],
            [1250, 1, 192, 0],
            [5000, 0, 192, 0],
          ],
        },
        skin: {
          ...skin,
          lazer: {
            ...authored,
            hud: [
              [],
              [],
              [],
              [
                {
                  name: 'ArgonSongProgress',
                  anchor: [0, 0],
                  origin: [0, 0],
                  offset: [0, 0],
                  rotation: 0,
                  scale: [1, 1],
                  settings: {},
                  children: [],
                },
              ],
            ],
          },
        },
      });
      return {
        intro,
        live,
        final,
        seek,
        empty,
        cold,
        warm,
        samePixels,
        unavailable,
        full,
        rewind,
        cut,
        holdClock: labels,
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
  expect(resultFrames.unavailable[0]).toBe('≈3.2 pp · Status unavailable');
  expect(resultFrames.full).toEqual(['100.00%', '100.00%', '100.00%', 'SS']);
  expect(resultFrames.rewind).toEqual(['100.00%', '100.00%', '50.00%', 'SS']);
  expect(resultFrames.cut).toEqual(['33.33%', '66.67%', '16.67%', 'D']);
  expect(resultFrames.cold).toBeGreaterThan(0);
  expect(resultFrames.warm).toBe(0);
  expect(resultFrames.samePixels).toBe(true);
  expect(resultFrames.holdClock).toContain('0:03 / 0:05');
  expect(resultFrames.authoredHasHud).toBe(true);
  expect(resultFrames.flashlight).toBe(255);
  expect(resultFrames.flashlightOff).toBe(0);
});

test('Taiko label templates resample BPM on a seek without freezing map and player data', async ({
  page,
}) => {
  const out = await build({
    configFile: false,
    logLevel: 'error',
    build: {
      write: false,
      lib: { entry: 'modules/replay-viewer/src/skin-labels.ts', name: 'Labels', formats: ['iife'] },
    },
  });
  const bundle = Array.isArray(out) ? out[0] : out;
  if (!bundle || !('output' in bundle)) throw Error('Missing labels bundle');
  await page.addScriptTag({ content: bundle.output[0].code });
  const result = await page.evaluate(async (snapshot) => {
    const { beatmapLabel, paintText } = Reflect.get(
      window,
      'Labels',
    ) as typeof import('../modules/replay-viewer/src/skin-labels.ts');
    const s = JSON.parse(snapshot) as import('../modules/replay-viewer/src/brush.ts').Scene;
    s.map.title = 'A {BPM} title';
    s.map.mode = s.replay.mode = 1;
    s.map.timing = [
      { time: 0, beatLength: 500, velocity: 1 },
      { time: 1200, beatLength: 400, velocity: 1 },
    ];
    const d: import('../modules/replay-viewer/src/skin-layout.ts').Drawable = {
      name: 'BeatmapAttributeText',
      anchor: [0, 0],
      origin: [0.5, 0.5],
      offset: [0, 0],
      scale: [1, 1],
      rotation: 0,
      settings: {
        attribute: 5,
        template: '{Value} / {BPM} / {StarRating} / {RankedStatus} / {Length}',
      },
      children: [],
    };
    function label(t: number) {
      s.time = t;
      return beatmapLabel(s, d, 90000);
    }
    const values = [label(1199), label(1200), label(1199)];
    s.replay.stars = 4.5;
    s.replay.rankedStatus = 'Ranked';
    values.push(label(1199));
    d.settings.attribute = 11;
    d.settings.template = '{Label} {Value}';
    values.push(label(1200));
    s.replay.rate = 1;
    values.push(label(1200));
    s.replay.lazer = { mods: [{ acronym: 'WU' }] };
    values.push(label(1000), label(1150), label(1000));
    s.map = { ...s.map, title: 'Another map' };
    d.settings.attribute = 5;
    values.push(label(0));

    await document.fonts.ready;
    const canvas = document.createElement('canvas');
    canvas.width = 680;
    canvas.height = 180;
    s.ctx = canvas.getContext('2d', { willReadFrequently: true })!;
    const ctx = s.ctx;
    let measured = 0;
    const measure = ctx.measureText.bind(ctx);
    ctx.measureText = (text) => {
      measured++;
      return measure(text);
    };
    function frame(
      name: string,
      text: string,
      scale: number,
      x: number,
      width?: number,
      angle = 0,
    ) {
      ctx.save();
      ctx.resetTransform();
      ctx.fillStyle = '#172438';
      ctx.fillRect(0, 0, 680, 180);
      ctx.translate(x, 90.5);
      ctx.scale(scale, scale);
      ctx.rotate(angle);
      d.name = name;
      paintText(s, d, text, 30, width);
      ctx.restore();
      return ctx.getImageData(0, 0, 680, 180).data;
    }
    const first = frame('PlayerName', 'Player one', 0.75, 340.25);
    const cold = measured;
    const warm = frame('PlayerName', 'Player one', 0.75, 340.25);
    const hot = measured - cold;
    document.fonts.dispatchEvent(new Event('loadingdone'));
    frame('PlayerName', 'Player one', 0.75, 340.25);
    const refreshed = measured - cold - hot;
    const changes: number[] = [];
    for (const [name, text, size, x, width, rotate] of [
      ['PlayerName', 'Player one', 0.75, 344.25, undefined, 0],
      ['PlayerName', 'Player two', 0.75, 340.25, undefined, 0],
      ['BeatmapAttributeText', values[1]!, 1.125, 339.75, 320, 0],
      ['TextElement', 'Taiko 取得 Ájf', 1, 340.5, undefined, 0],
      ['TextElement', 'Inside a rotated group', 1, 340.5, undefined, 0.1],
    ] as const) {
      const a = frame(name, text, size, x, width, rotate);
      const b = frame('reference', text, size, x, width, rotate);
      let count = 0;
      for (let i = 0; i < a.length; i++) if (Math.abs(a[i]! - b[i]!) > 2) count++;
      changes.push(count);
    }
    // Narrow slots and long titles should not require repeated measurements.
    const titles = Array.from({ length: 4 }, () => ({ ...d, name: 'BeatmapAttributeText' }));
    const renderGrid = () =>
      titles.forEach((item, i) => paintText(s, item, 'W'.repeat(248) + i, 30, 200));
    renderGrid();
    const warmGrid = measured;
    renderGrid();
    const remeasured = measured - warmGrid;
    const { panelTitle } = Reflect.get(
      window,
      'Labels',
    ) as typeof import('../modules/replay-viewer/src/skin-labels.ts');
    function strip(status: string) {
      panelTitle(ctx, s, 'A', false, status, 630, 1, 10, 20);
    }
    strip('95% HP');
    const warmStrip = measured;
    strip('95% HP');
    const stripReuse = measured === warmStrip;
    strip('10% HP');
    const statusChanged = measured > warmStrip;
    return {
      values,
      cold,
      hot,
      refreshed,
      changes,
      remeasured,
      stripReuse,
      statusChanged,
      repeated: first.every((v, i) => v === warm[i]),
    };
  }, JSON.stringify(view));
  expect(result.values).toEqual([
    'A {BPM} title / 180 / — / Unknown / 1:00',
    'A {BPM} title / 225 / — / Unknown / 1:00',
    'A {BPM} title / 180 / — / Unknown / 1:00',
    'A {BPM} title / 180 / 4.50 / Ranked / 1:00',
    'BPM 225',
    'BPM 150',
    'BPM 120',
    'BPM 180',
    'BPM 120',
    'Title Another map',
  ]);
  expect(result.cold).toBe(1);
  expect(result.hot).toBe(0);
  expect(result.refreshed).toBe(1);
  expect(result.remeasured).toBe(0);
  expect(result.stripReuse).toBeTruthy();
  expect(result.statusChanged).toBeTruthy();
  expect(result.repeated).toBeTruthy();
  expect(result.changes).toEqual([0, 0, 0, 0, 0]);
});
