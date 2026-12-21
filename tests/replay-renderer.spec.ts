import { expect, test } from '@playwright/test';
import { autoReplay } from '../modules/replay-viewer/src/auto.ts';
import { sample } from '../modules/replay-viewer/src/model.ts';
import { build } from 'vite';
import type { HitObject, PaintView, Replay } from '../modules/replay-viewer/src/model.ts';
import { playfield, chart } from '../modules/replay-viewer/src/playfield.ts';
import { at } from '../modules/replay-viewer/src/brush.ts';
import { drumClip, drumPresses, drumSampleNames } from '../modules/replay-viewer/src/drum.ts';
import { readLazer, readLegacy } from '../modules/replay-viewer/src/skin-layout.ts';
import { recordedHealth } from '../modules/replay-viewer/src/skin-hud.ts';
import {
  effectiveReplay,
  keys,
  labels,
  review,
  segments,
} from '../modules/replay-viewer/src/review.ts';

function fixture(mode: number) {
  const replay: Replay = {
    player: 'A',
    mode,
    hash: 'synthetic',
    rate: 1,
    accuracy: null,
    combo: 0,
    misses: 0,
    score: 0,
    mods: 0,
    date: '',
    version: 0,
    frames: [
      [0, 90, 100, 0],
      [850, 125, 125, 0],
      [1000, mode === 3 ? 5 : 250, 160, 1],
      [1100, mode === 3 ? 3 : 300, 215, 4],
      [1500, 200, 150, 0],
      [2200, 395, 140, 0],
    ],
  };
  const note: HitObject = {
    kind: 'circle',
    time: 1450,
    end: 1450,
    x: 340,
    y: 250,
    spans: 1,
    path: [],
    ticks: [],
    combo: false,
    sound: 10,
  };
  const sustained: HitObject = {
    ...note,
    kind: mode === 3 ? 'hold' : 'slider',
    time: 250,
    end: 1350,
    x: 100,
    y: 120,
    spans: 2,
    path: [
      [100, 120],
      [110, 120],
      [200, 120],
      [200, 220],
    ],
    ticks: [0.25, 0.5, 0.75],
  };
  return {
    replay,
    second: { ...replay, player: 'B', frames: replay.frames.slice(1, -1) },
    map: {
      mode,
      title: 'Synthetic',
      creator: '',
      artist: '',
      version: '',
      cs: 5,
      ar: 8,
      od: 6,
      offset: 0,
      stackLeniency: 0.7,
      objects: [sustained, note, { ...note, time: 1650, end: 1650 }],
      timing: [
        { time: 0, beatLength: 500, velocity: 1 },
        { time: 1125, beatLength: 400, velocity: 1.5 },
      ],
    },
    skin: { name: 'Test', flat: false, colors: ['#64cde9', '#f588bc'], images: {}, sounds: {} },
    time: 1020,
    trails: true,
    colors: ['#ffdb64', '#fa71b8'],
    showHidden: true,
    showFlashlight: true,
    cursorSize: 1,
  } satisfies PaintView;
}

test('playfield geometry, held objects and changing scroll velocities are seekable', () => {
  const { map, replay } = fixture(0);
  expect(at(map.objects[0]!, 0.75)).toEqual([200, 170]);
  const field = playfield(map, replay);
  expect(field.radius).toBeCloseTo(32);
  expect(field.x(340, 1)).toBeLessThan(field.x(340, 2));
  expect(playfield(map, { ...replay, mods: 16 }).y(40)).toBe(344);
  const mirror = { ...replay, mode: 3, mods: 1 << 30 };
  expect(playfield({ ...map, mode: 3 }, mirror).lane(0)).toBe(4);
  expect(playfield(map, mirror).lane(0)).toBe(6);
  const { scroll, visible } = chart(map);
  expect(scroll(1125)).toBe(1125);
  expect(scroll(1205)).toBe(1275);
  expect(scroll(1275, true)).toBe(1205);
  expect(visible(1200, 1500)).toEqual([1, 0]);
  expect(visible(1351, 1500)).toEqual([1]);
});

test('slider checkpoints follow both directions, skip the tail and stop with the recording', () => {
  const { map, replay } = fixture(0);
  map.objects = map.objects.slice(0, 1);
  const slider = map.objects[0]!;
  // The reverse span reaches the 75% checkpoint first.
  slider.ticks = [0.75];
  replay.frames = [
    [0, 100, 120, 0],
    [250, 100, 120, 5],
    [525, 200, 120, 5],
    [800, 200, 220, 5],
    [1075, 200, 120, 5],
    [1080, 200, 120, 0],
    [1350, 100, 120, 0],
  ];
  expect(review(map, replay).breaks).toEqual([]);
  replay.frames.splice(4, 0, [905, 200, 180, 0], [950, 200, 150, 5]);
  const check = review(map, replay);
  expect(check.breaks).toEqual([
    { time: 937.5, label: 'Slider break', miss: false, error: null, sound: 0 },
  ]);
  expect(check.hits).toHaveLength(1);
  expect(check.misses).toHaveLength(0);
  expect(check.ur).toBeNull();
  expect(review(map, { ...replay, frames: replay.frames.slice(0, 5) }).breaks).toEqual([]);
  // Stay close to the first tick, then leave the follow circle at the reversal.
  replay.frames.splice(3, 1, [700, 200, 185, 5], [800, 400, 310, 5]);
  expect(review(map, replay).breaks.map((b) => b.time)).toEqual([800]);
  expect(review(map, { ...replay, mods: 128 }).breaks).toEqual([]);
});

test('mania holds check releases on the matching lane without double-counting missed heads', () => {
  const { map, replay } = fixture(3);
  map.objects = [map.objects[0]!, { ...map.objects[1]!, x: 210, time: 500, end: 500 }];
  replay.frames = [
    [0, 0, 0, 0],
    [250, 1, 0, 0],
    [500, 5, 0, 0],
    [530, 1, 0, 0],
    [750, 0, 0, 0],
    [750, 1, 0, 0],
    [1340, 0, 0, 0],
    [1600, 0, 0, 0],
  ];
  const check = review(map, replay);
  expect(check.breaks).toEqual([
    { time: 750, label: 'Hold break', miss: false, error: null, sound: 0 },
  ]);
  expect(check.findings.map((f) => f.time)).toEqual([250, 500, 750]);
  expect(check.hits).toHaveLength(2);
  expect(check.misses).toHaveLength(0);
  expect(check.ur).toBe(0);
  replay.frames.splice(4, 2);
  expect(review(map, replay).breaks).toEqual([]);
  replay.frames.splice(1, 1);
  const missed = review(map, replay);
  expect(missed.misses.map((f) => f.label)).toEqual(['Hold head']);
  expect(missed.breaks).toEqual([]);
});

test('standard input evidence preserves stable identity and labels lazer actions honestly', () => {
  const { map, replay } = fixture(0);
  const lazer = effectiveReplay({ ...replay, version: 30_000_000, mods: 16, lazer: { mods: [] } });
  expect(lazer.mods).toBe(0);
  expect(labels(replay, map)).toEqual(['K1', 'K2', 'M1', 'M2']);
  expect(labels(lazer, map)).toEqual(['Left', 'Right']);
  expect(keys([0, 0, 0, 5], replay)).toBe(1);
  expect(keys([0, 0, 0, 1], replay)).toBe(4);
  expect(keys([0, 0, 0, 1], lazer)).toBe(1);
  expect(keys([0, 0, 0, 10], lazer)).toBe(2);
  expect(keys([0, 0, 0, 16], lazer)).toBe(0);
  expect(segments(lazer, 1000, 2)[0]?.length).toBeGreaterThan(0);
  const mirror = (reflection: unknown) =>
    playfield(map, { ...lazer, lazer: { mods: [{ acronym: 'MR', settings: { reflection } }] } });
  expect(mirror({ toString: null })).toMatchObject({ flipX: true, flipY: false });
  expect(mirror(1)).toMatchObject({ flipX: false, flipY: true });
  expect(mirror('Both')).toMatchObject({ flipX: true, flipY: true });
});

test('lazer layouts keep per-ruleset lookups and taiko audio follows the recorded strikes', () => {
  const { replay, skin } = fixture(1);
  replay.frames = [
    [0, 0, 0, 0],
    [100, 0, 0, 2],
    [130, 0, 0, 8],
    [133, 0, 0, 1],
    [164, 0, 0, 4],
  ];
  const [left, right, centerLeft, centerRight] = drumPresses(replay);
  expect(left).toMatchObject({ rim: true, right: false, strong: false });
  expect(right).toMatchObject({ rim: true, right: true, strong: true });
  expect(drumSampleNames(right!)).toEqual(['hitclap', 'hitwhistle']);
  expect(centerLeft).toMatchObject({ rim: false, right: false, strong: false });
  expect(centerRight).toMatchObject({ rim: false, right: true, strong: false });
  const normal = {} as AudioBuffer;
  const soft = {} as AudioBuffer;
  const sounds = {
    'taiko-normal-hitclap': normal,
    'taiko-soft-hitclap': soft,
    'drum-hitclap': {} as AudioBuffer,
  };
  expect(drumClip({ ...skin, sounds }, 'soft', 'hitclap')).toBe(soft);
  expect(drumClip({ ...skin, sounds }, 'drum', 'hitclap')).toBe(normal);

  const warnings = new Set<string>();
  const layout = readLazer(
    { InstantiationInfo: 'osu.Game.Skinning.ArgonProSkin, osu.Game' },
    {
      Version: 1,
      DrawableInfo: {
        global: [{ Type: 'TextElement' }],
        taiko: [
          {
            Type: 'osu.Game.Skinning.SkinnableSprite, osu.Game',
            Anchor: 34,
            Origin: 17,
            Scale: { x: -1, y: 1 },
            Rotation: 90,
          },
          { Type: 'UnknownComponent' },
        ],
      },
    },
    [{ Type: 'LegacyKeyCounterDisplay' }],
    warnings,
  );
  expect(layout.base).toBe('argon-pro');
  expect(layout.hud[1]).toHaveLength(2);
  expect(layout.hud[1]![1]).toMatchObject({
    anchor: [1, 0.5],
    origin: [0.5, 0],
    scale: [-1, 1],
    rotation: 90,
  });
  expect(layout.hud[0]?.map((d) => d.name)).toEqual([
    'TextElement',
    'ArgonComboCounter',
    'BarHitErrorMeter',
    'BarHitErrorMeter',
  ]);
  expect(layout.overlays[3]![0]!.name).toBe('LegacyKeyCounterDisplay');
  expect(warnings).toContain('Unsupported lazer component · UnknownComponent');
  const legacy = readLegacy(
    '[Fonts]\nScorePrefix: Nested\\Score\n[Mania]\nKeys: 4\nNoteImage0: Red\n[Mania]\nKeys: 7\nNoteImage0: Blue',
  );
  expect(legacy.scoreFont).toBe('nested/score');
  expect(legacy.mania.get(4)?.get('noteimage0')).toBe('Red');
  expect(legacy.mania.get(7)?.get('noteimage0')).toBe('Blue');
});

test('health follows recorded boundaries and same-time updates when seeking', () => {
  const { replay } = fixture(0);
  expect(recordedHealth(replay, 100)).toBeUndefined();
  const sample: Replay = {
    ...replay,
    lifeGraph: [
      [0, 1],
      [100, 0.7],
      [100, 0.6],
      [500, 0],
    ],
  };
  expect(recordedHealth(sample, 499)).toBe(0.6);
  expect(recordedHealth(sample, -1)).toBeUndefined();
  expect(recordedHealth(sample, 0)).toBe(1);
  expect(recordedHealth(sample, 500)).toBe(0);
  expect(recordedHealth(sample, 85)).toBe(1);
});

async function browserBundle(entry: string, name: string) {
  const built = await build({
    configFile: false,
    logLevel: 'error',
    build: { write: false, lib: { entry, name, formats: ['iife'] } },
  });
  const output = Array.isArray(built) ? built[0] : built;
  if (!output || !('output' in output)) throw Error('Expected a browser bundle');
  return output.output[0].code;
}

test('layout-only skins load and paint embedded assets at the ruleset anchor', async ({ page }) => {
  await page.addScriptTag({
    content: await browserBundle('modules/replay-viewer/src/paint.ts', 'ReplayRenderer'),
  });
  await page.addScriptTag({
    content: await browserBundle('modules/replay-viewer/src/skin.ts', 'ReplaySkin'),
  });
  const result = await page.evaluate(async (view) => {
    const { paint } = Reflect.get(
      window,
      'ReplayRenderer',
    ) as typeof import('../modules/replay-viewer/src/paint.ts');
    const { parseSkin } = Reflect.get(
      window,
      'ReplaySkin',
    ) as typeof import('../modules/replay-viewer/src/skin.ts');
    const make = (width: number, height: number) => {
      const canvas = document.createElement('canvas');
      canvas.width = width;
      canvas.height = height;
      return canvas.getContext('2d', { willReadFrequently: true })!;
    };
    const ctx = make(1280, 720),
      asset = make(20, 20);
    asset.fillStyle = '#28ac58';
    asset.fillRect(0, 0, 20, 20);
    const audio = new AudioContext();
    try {
      const inf = btoa(JSON.stringify({ Name: 'Lazer test', InstantiationInfo: 'ArgonSkin' }));
      const infoOnly = await parseSkin({ 'skininfo.json': inf }, audio);
      const malformed = await parseSkin({ 'mainhudcomponents.json': btoa('garbled') }, audio).then(
        () => false,
        () => true,
      );
      const skin = await parseSkin(
        {
          'skininfo.json': inf,
          'MainHUDComponents.json': btoa(
            JSON.stringify({
              Version: 1,
              DrawableInfo: {
                taiko: [
                  {
                    Type: 'SkinnableSprite',
                    Anchor: 9,
                    Origin: 9,
                    Position: { x: 20, y: 10 },
                    Width: 40,
                    Height: 20,
                    Settings: { sprite_name: 'nested\\marker.png' },
                  },
                ],
              },
            }),
          ),
          'Nested/Marker@2x.PNG': asset.canvas.toDataURL().split(',')[1]!,
        },
        audio,
      );
      paint(ctx, { ...view, skin, second: null });
      const taiko = Array.from(ctx.getImageData(30, 15, 1, 1).data);
      paint(ctx, { ...view, skin, second: null, replay: { ...view.replay, mode: 0 } });
      return {
        infoOnly: infoOnly.name,
        malformed,
        density: skin.density?.['nested/marker'],
        taiko,
        standard: Array.from(ctx.getImageData(30, 15, 1, 1).data),
      };
    } finally {
      await audio.close();
    }
  }, fixture(1));
  expect(result).toMatchObject({
    infoOnly: 'Lazer test',
    malformed: true,
    density: 2,
    taiko: [40, 172, 88, 255],
  });
  expect(result.standard).not.toEqual(result.taiko);
});

// Exercise the real canvas without desktop I/O, external fonts or a running host.
test('all modes reproduce the same pixels after a seek and respect each recording’s bounds', async ({
  page,
}) => {
  await page.addScriptTag({
    content: await browserBundle('modules/replay-viewer/src/paint.ts', 'ReplayRenderer'),
  });
  for (const mode of [0, 1, 2, 3]) {
    const checks = await page.evaluate((view) => {
      const canvas = document.createElement('canvas');
      canvas.width = 640;
      canvas.height = 480;
      const ctx = canvas.getContext('2d', { willReadFrequently: true })!;
      const { paint } = Reflect.get(
        window,
        'ReplayRenderer',
      ) as typeof import('../modules/replay-viewer/src/paint.ts');
      function draw(time: number, changes: Partial<PaintView> = {}) {
        paint(ctx, { ...view, time, ...changes });
        return canvas.toDataURL();
      }
      const { time, colors, replay } = view;
      const target = draw(time);
      for (let t = 0; t < time; t += 16) paint(ctx, { ...view, time: t });
      const linear = draw(time);
      draw(1800);
      draw(710);
      const jumped = draw(time);
      const overlap = draw(time, { colors: [colors[0], colors[0]] });
      const colorCheck = (t: number) => draw(t) !== draw(t, { colors: [colors[0], '#16f820'] });
      return {
        stable: target === linear && target === jumped,
        twoPlayers: overlap !== draw(time, { second: null }),
        visible: colorCheck(time),
        before: colorCheck(840),
        after: colorCheck(1501),
        firstColor: target !== draw(time, { colors: ['#f60309', colors[1]] }),
        flashlight: target !== draw(time, { replay: { ...replay, mods: 1024 } }),
        hidden: draw(1395) !== draw(1395, { replay: { ...replay, mods: 8 } }),
        trails: [1, 3].includes(replay.mode) || target !== draw(time, { trails: false }),
      };
    }, fixture(mode));
    expect(checks, 'mode ' + mode).toEqual({
      stable: true,
      twoPlayers: true,
      visible: true,
      before: false,
      after: false,
      firstColor: true,
      flashlight: true,
      hidden: true,
      trails: true,
    });
  }
});

test('Auto remains deterministic when seeking and follows each native ruleset', () => {
  for (const mode of [0, 1, 2, 3]) {
    const { map } = fixture(mode);
    const first = map.objects[0]!;
    if (mode === 3) map.objects.push({ ...first, x: 480, time: 250, end: 850 });
    map.objects.sort((a, b) => a.time - b.time);
    const replay = autoReplay(map, 'd'.repeat(32));
    expect(replay.auto).toBe(true);
    expect(replay.accuracy).toBeNull();
    expect(replay.frames.every(([time], i) => time >= (replay.frames[i - 1]?.[0] ?? 0))).toBe(true);
    const turn = sample(replay, 800)!;
    sample(replay, 1600);
    sample(replay, 0);
    expect(sample(replay, 800)).toEqual(turn);
    if (mode === 3) {
      expect(turn[1]).toBe(17);
      expect(sample(replay, 900)?.[1]).toBe(1);
      expect(sample(replay, 1400)?.[1]).toBe(0);
    } else if (mode === 1) {
      expect(replay.frames.filter(([time, , , key]) => time < 1350 && key).length).toBeGreaterThan(
        8,
      );
      expect(sample(replay, 1450)![3] & 10).toBeTruthy();
    } else {
      expect(turn[1]).toBeCloseTo(200);
      expect(turn[2]).toBeCloseTo(220);
      expect(sample(replay, 1350)?.[1]).toBeCloseTo(100);
    }
    expect(review(map, replay).misses).toEqual([]);
    expect(review(map, replay).breaks).toEqual([]);
  }
});
test('Auto handles long spinners with bounded samples and releases on the tail', () => {
  const { map } = fixture(0);
  map.objects = [{ ...map.objects[0]!, kind: 'spinner', end: 21600000 }];
  const auto = autoReplay(map, 'e'.repeat(32));
  expect(auto.frames.length).toBeLessThan(97000);
  expect(sample(auto, 10000)![3]).not.toBe(0);
  expect(auto.frames.at(-1)![3]).toBe(0);
});

test('Live Auto generates against the recorded mod geometry, never its score or HP', () => {
  for (const mode of [0, 1, 2, 3]) {
    const { map, replay } = fixture(mode);
    const source = {
      ...replay,
      rate: 1.5,
      mods: 64 | 16 | 0x40000000,
      lifeGraph: [[0, 0.75] as [number, number]],
      score: 300,
    };
    const auto = autoReplay(map, source.hash, source);
    expect([auto.rate, auto.mode, auto.score, auto.lifeGraph, auto.accuracy]).toEqual([
      1.5,
      mode,
      0,
      undefined,
      null,
    ]);
    const f = sample(auto, 1450)!;
    const field = playfield(map, source);
    if (mode === 0 || mode === 2) expect(f[1]).toBeCloseTo(field.x(340, 1));
    if (mode === 0) expect(f[2]).toBeCloseTo(field.y(250, 1));
    if (mode === 3) expect(f[1]).toBe(1 << field.lane(340));
    expect(source.frames[0]).toEqual([0, 90, 100, 0]);
  }
});
test('Converted mania derives stage keys from the map and key mods, including midpoint rounding', () => {
  const { map, replay } = fixture(3);
  map.mode = 0;
  map.cs = 3.5;
  map.od = 5;
  map.objects[0]!.kind = 'slider';
  expect(labels(replay, map)).toHaveLength(6);
  expect(labels({ ...replay, mods: 1 << 15 }, map)).toHaveLength(4);
  expect(labels({ ...replay, mods: 1 << 24 }, map)).toHaveLength(9);
  expect(labels({ ...replay, mods: (1 << 25) | (1 << 17) }, map)).toHaveLength(12);
  expect(labels(replay, { ...map, od: 4.5 })).toHaveLength(5);
  expect(labels(replay, { ...map, objects: map.objects.slice(1) })).toHaveLength(7);
  const auto = autoReplay(map, replay.hash, replay);
  expect(auto.mode).toBe(3);
  expect(labels(auto, map)).toHaveLength(6);
});
