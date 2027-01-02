import { pitchFollowsRate, rateAt, playbackStart } from '../modules/replay-viewer/src/clock.ts';
import { grade, points, windows } from '../modules/replay-viewer/src/windows.ts';
import { analysisFor, liveUr } from '../modules/replay-viewer/src/review.ts';
import {
  accuracyMaximum,
  livePp,
  resultLabels,
  performanceRequest,
  performanceQueue,
  scoreInput,
} from '../modules/replay-viewer/src/performance.ts';
import { expect, test } from '@playwright/test';
import { autoReplay } from '../modules/replay-viewer/src/auto.ts';
import { sample } from '../modules/replay-viewer/src/model.ts';
import { build } from 'vite';
import type { Beatmap, HitObject, PaintView, Replay } from '../modules/replay-viewer/src/model.ts';
import { playfield, chart } from '../modules/replay-viewer/src/playfield.ts';
import { at } from '../modules/replay-viewer/src/brush.ts';
import { drumClip, drumPresses, drumSampleNames } from '../modules/replay-viewer/src/drum.ts';
import { readLazer, readLegacy } from '../modules/replay-viewer/src/skin-layout.ts';
import { simulatedHealth, healthInput } from '../modules/replay-viewer/src/health.ts';
import { liveRank, skinJudgements } from '../modules/replay-viewer/src/skin-hud.ts';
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
  expect(field.radius).toBeCloseTo(32 * 1.00041);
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
    // Give the forward tick an update of its own before the reversal.
    [663, 200, 170, 5],
    [800, 200, 220, 5],
    [1075, 200, 120, 5],
    [1080, 200, 120, 0],
    [1350, 100, 120, 0],
  ];
  expect(review(map, replay).breaks).toEqual([]);
  replay.frames.splice(5, 0, [905, 200, 180, 0], [950, 200, 150, 5]);
  const check = review(map, replay);
  expect(check.breaks).toEqual([
    { time: 937.5, label: 'Slider break', miss: false, error: null, sound: 0 },
  ]);
  expect(check.hits).toHaveLength(1);
  expect(check.misses).toHaveLength(0);
  expect(check.ur).toBeNull();
  expect(review(map, { ...replay, frames: replay.frames.slice(0, 6) }).breaks).toEqual([]);
  // Stay close to the first tick, then leave the follow circle at the reversal.
  replay.frames.splice(4, 1, [700, 200, 185, 5], [800, 400, 310, 5]);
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
  // Two on-time presses and a successful release 10 ms early.
  expect(check.ur).toBeCloseTo((100 * Math.sqrt(2)) / 3);
  replay.frames.splice(4, 2);
  expect(review(map, replay).breaks).toEqual([]);
  replay.frames.splice(1, 1);
  const missed = review(map, replay);
  // Stable can recover a missed head by holding the tail, for a single Meh.
  expect(missed.misses).toHaveLength(0);
  expect(missed.breaks.map((f) => f.label)).toEqual(['Hold break']);
  expect(missed.tails[0]?.result).toBe(1);
  expect(review(map, { ...replay, version: 30_000_000 }).misses.map((f) => f.label)).toEqual([
    'Hold head',
  ]);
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

test('simulated HP seeks, drains and ignores stored life and score', async () => {
  const { map, replay } = fixture(0);
  expect(simulatedHealth(replay, 100)).toBeUndefined();
  const sample: Replay = {
    ...replay,
    lifeGraph: [[0, 0.25]],
    score: 500,
    health: {
      initial: 1,
      points: [
        [0, 1, 0.001],
        [100, 0.7, 0],
        [100, 0.6, 0],
        [500, 0, 0],
      ],
    },
  };
  expect(simulatedHealth(sample, 499)).toBe(0.6);
  expect(simulatedHealth(sample, 100)).toBe(0.6);
  expect(simulatedHealth(sample, -1)).toBe(1);
  expect(simulatedHealth(sample, 500)).toBe(0);
  expect(simulatedHealth(sample, 85)).toBeCloseTo(0.915);
  const input = healthInput(map, replay);
  expect(input).toBeDefined();
  expect(healthInput(map, sample)).toEqual(input);
  let draws = 0;
  const queue = performanceQueue(
    {
      healthCurve: async () => sample.health!,
    } as unknown as import('../modules/replay-viewer/src/model.ts').Viewer,
    () => true,
    () => draws++,
  );
  queue(map, replay);
  queue(map, replay);
  await expect.poll(() => draws).toBe(1);
  expect(simulatedHealth(replay, 499)).toBe(0.6);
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

test('dense standard Auto keeps simultaneous heads, alpha and late inputs in chart order', async ({
  page,
}) => {
  const view = fixture(0);
  const note = view.map.objects[1]!;
  view.map.objects = Array.from({ length: 600 }, (_, i) => ({
    ...note,
    x: 100 + (i % 10) * 30,
    time: 1450,
    end: 1450,
  }));
  const replay = autoReplay(view.map, 'dense');
  expect(analysisFor(view.map, replay).heads.map((h) => h?.result)).toEqual(Array(600).fill(3));
  expect(replay.frames.filter((f) => f[3]).map((f) => f[3])).toEqual(
    Array.from({ length: 600 }, (_, i) => (i % 2 ? 10 : 5)),
  );
  await page.addScriptTag({
    content: await browserBundle('modules/replay-viewer/src/paint.ts', 'ReplayRenderer'),
  });
  const labels = await page.evaluate(
    ({ view, replay }) => {
      const { paint } = Reflect.get(
        window,
        'ReplayRenderer',
      ) as typeof import('../modules/replay-viewer/src/paint.ts');
      const canvas = document.createElement('canvas');
      canvas.width = 800;
      canvas.height = 600;
      const ctx = canvas.getContext('2d')!;
      const labels: [number, number][] = [];
      const draw = ctx.fillText.bind(ctx);
      ctx.fillText = (label, x, y) => {
        if (ctx.fillStyle === '#f2f8ff' && /^\d+$/.test(label))
          labels.push([Number(label), ctx.globalAlpha]);
        draw(label, x, y);
      };
      paint(ctx, { ...view, second: null, replay, time: 800 });
      return labels;
    },
    { view, replay },
  );
  expect(labels.map(([n]) => n)).toEqual(Array.from({ length: 600 }, (_, i) => 600 - i));
  expect(labels.every(([, alpha]) => Math.abs(alpha - 0.25) < 0.00001)).toBe(true);

  // Zero-duration transitions still count for review but cannot consume
  // the timeline's four seconds before the first positive-length press.
  replay.frames = Array.from(
    { length: 4100 },
    () => [1000, 0, 0, 0] as [number, number, number, number],
  );
  replay.frames.push([2000, 0, 0, 5], [2100, 0, 0, 0]);
  expect(segments(replay, 2000, 4)[0]).toEqual([{ start: 50, end: 52.5 }]);
});

test('taiko preview and recorded strikes share dedicated, legacy and muted skin samples', async ({
  page,
}) => {
  await page.addScriptTag({
    content: await browserBundle('modules/replay-viewer/src/audio.ts', 'ReplayAudio'),
  });
  const result = await page.evaluate(({ map, replay, skin }) => {
    const { Soundtrack } = Reflect.get(
      window,
      'ReplayAudio',
    ) as typeof import('../modules/replay-viewer/src/audio.ts');
    const track = new Soundtrack();
    try {
      const ctx = track.audio;
      const scheduled: AudioBufferSourceNode[] = [];
      const make = ctx.createBufferSource.bind(ctx);
      ctx.createBufferSource = () => {
        const node = make();
        scheduled.push(node);
        return node;
      };
      const sounds: Record<string, AudioBuffer> = {};
      for (const key of ['soft-hitclap', 'normal-hitnormal', 'taiko-hitfinish', 'hitwhistle'])
        sounds[key] = ctx.createBuffer(1, 32, ctx.sampleRate);
      const custom = { ...skin, sounds };
      const note = { ...map.objects[1]!, sound: 8, time: 100, end: 100 };
      const chart = { ...map, objects: [note], timing: [{ ...map.timing[0]!, bank: 2 }] };
      replay.frames = [
        [0, 0, 0, 0],
        [100, 0, 0, 2],
        [150, 0, 0, 1],
        [170, 0, 0, 4],
        [200, 0, 0, 8],
        [218, 0, 0, 2],
      ];
      const preview = track.previewSample(custom, 1, chart);
      track.hits([], 90, 220, custom, 1, replay, chart);
      sounds['taiko-normal-hitclap'] = ctx.createBuffer(1, 1, ctx.sampleRate);
      const mute = track.previewSample(custom, 1, chart);
      track.hits([], 90, 100, custom, 1, replay, chart);
      const strikes = scheduled.splice(0);
      track.stopHits();
      // A full pool of still-playing preview clips must not suppress the main strike.
      for (let i = 0; i < 24; i++) track.hits([], 145, 150, custom, 1, replay, chart, 'preview');
      track.hits([], 90, 100, custom, 1, replay, chart);
      return {
        preview: preview.name,
        mute: mute.name,
        heardMain: scheduled.at(-1)?.buffer === mute.clip,
        scheduled: strikes.map((node) =>
          Object.keys(sounds).find((key) => sounds[key] === node.buffer),
        ),
      };
    } finally {
      track.close();
    }
  }, fixture(1));
  expect(result).toEqual({
    preview: 'soft-hitclap',
    mute: 'taiko-normal-hitclap',
    heardMain: true,
    scheduled: [
      'soft-hitclap',
      'normal-hitnormal',
      'normal-hitnormal',
      'taiko-hitfinish',
      'soft-hitclap',
      'soft-hitclap',
      'hitwhistle',
      'taiko-normal-hitclap',
    ],
  });
});

test('Catch preserves plate height and fall distance across skin densities and aspect ratios', async ({
  page,
}) => {
  await page.addScriptTag({
    content: await browserBundle('modules/replay-viewer/src/paint.ts', 'ReplayRenderer'),
  });
  const legacy = readLegacy('[CatchTheBeat]\nHyperDashFruit: 255,0,0,0');
  expect(legacy.hyperDashFruit).toBe('#ff000000');
  const bounds = await page.evaluate(
    async ({ view, legacy }) => {
      const { paint } = Reflect.get(
        window,
        'ReplayRenderer',
      ) as typeof import('../modules/replay-viewer/src/paint.ts');
      const canvas = document.createElement('canvas');
      canvas.width = 640;
      const ctx = canvas.getContext('2d', { willReadFrequently: true })!;
      const art = async (width: number, height: number, color: string) => {
        const asset = document.createElement('canvas');
        asset.width = width;
        asset.height = height;
        const brush = asset.getContext('2d')!;
        brush.fillStyle = color;
        brush.fillRect(0, 0, width, height);
        const image = new Image();
        image.src = asset.toDataURL();
        await image.decode();
        return image;
      };
      const fruit = await art(64, 64, '#ffffff');
      const note = { ...view.map.objects[1]!, x: 256, time: 1500, end: 1500 };
      const map = { ...view.map, ar: 5, objects: [note] };
      const replay = {
        ...view.replay,
        frames: [
          [0, 256, 0, 0],
          [2000, 256, 0, 0],
        ],
      } as Replay;
      const observations = [];
      for (const [height, density] of [
        [480, 1],
        [480, 2],
        [720, 2],
      ] as const) {
        canvas.height = height;
        const plate = await art(128 * density, 32 * density, '#0000ff');
        const skin = {
          ...view.skin,
          legacy,
          colors: ['#00ff00'],
          images: { 'fruit-pear': fruit, 'fruit-ryuuta': plate },
          density: { 'fruit-ryuuta': density },
        };
        paint(ctx, { ...view, map, skin, replay, time: 900, second: null });
        const pixels = ctx.getImageData(320, 0, 1, height).data;
        function centre(channel: number) {
          const rows = [];
          for (let y = 0; y < height; y++)
            if (pixels[y * 4 + channel]! > 240 && pixels[y * 4 + 3]! > 128) rows.push(y);
          return (rows[0]! + rows.at(-1)! + 1) / 2;
        }
        observations.push({ height, fruit: centre(1), plate: centre(2) });
      }
      return observations;
    },
    { view: fixture(2), legacy },
  );
  for (const { height, fruit, plate } of bounds) {
    expect(Math.abs(plate - height * 0.86)).toBeLessThan(1);
    expect(Math.abs(plate - fruit - (height * 220) / 480)).toBeLessThan(1);
  }
});

test('a split keeps the two skins, slot names and simulated health independent', async ({
  page,
}) => {
  await page.addScriptTag({
    content: await browserBundle('modules/replay-viewer/src/paint.ts', 'ReplayRenderer'),
  });
  const result = await page.evaluate((view) => {
    const { paint } = Reflect.get(
      window,
      'ReplayRenderer',
    ) as typeof import('../modules/replay-viewer/src/paint.ts');
    const canvas = document.createElement('canvas');
    canvas.width = 1280;
    canvas.height = 480;
    const ctx = canvas.getContext('2d', { willReadFrequently: true })!;
    const headers: string[] = [];
    const fill = ctx.fillText.bind(ctx);
    ctx.fillText = (...args) => {
      headers.push(args[0]);
      fill(...args);
    };
    const split: PaintView = {
      ...view,
      comparisonView: 'split',
      labels: ['C', 'E'],
      second: {
        ...view.second,
        health: { initial: 1, points: [[1100, 0, 0]] },
        lifeGraph: [[1100, 1]],
      },
      secondOffset: 80,
    };
    const pixels = (x: number) => ctx.getImageData(x, 0, 640, 480).data;
    paint(ctx, split);
    const left = pixels(0),
      right = pixels(640);
    paint(ctx, { ...split, secondSkin: { ...view.skin, colors: ['#0000ff'], flat: true } });
    const changed = (data: Uint8ClampedArray, x: number) => {
      const now = pixels(x);
      return data.some((value, index) => value !== now[index]);
    };
    return { headers, left: changed(left, 0), right: changed(right, 640) };
  }, fixture(0));
  expect(result.headers).toContainEqual(expect.stringMatching(/^C · A/));
  expect(result.headers).toContainEqual(expect.stringMatching(/^E · B/));
  expect(result.headers).toContain('0% HP');
  expect(result.headers).not.toContain('HP unavailable');
  expect(result.left).toBe(false);
  expect(result.right).toBe(true);
});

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

test('standard comparison uses matched round cursors and fading player-colored trails', async ({
  page,
}) => {
  await page.addScriptTag({
    content: await browserBundle('modules/replay-viewer/src/paint.ts', 'ReplayRenderer'),
  });
  const result = await page.evaluate((view) => {
    const { paint } = Reflect.get(
      window,
      'ReplayRenderer',
    ) as typeof import('../modules/replay-viewer/src/paint.ts');
    const canvas = document.createElement('canvas');
    canvas.width = 640;
    canvas.height = 480;
    const ctx = canvas.getContext('2d', { willReadFrequently: true })!;
    view.map.objects = [];
    view.replay.frames = [
      [0, 40, 100, 0],
      [1000, 440, 100, 0],
    ];
    view.second.frames = [
      [0, 40, 260, 0],
      [1000, 440, 260, 0],
    ];
    const draw = (trails: boolean) =>
      paint(ctx, { ...view, time: 1000, colors: ['#ff0000', '#0000ff'], trails });
    // Stable field origin is (64, 56) at this canvas size.
    const pixel = (x: number, y: number) => Array.from(ctx.getImageData(64 + x, 56 + y, 1, 1).data);
    draw(true);
    const rim = [pixel(445, 100), pixel(445, 260)];
    const tail = [pixel(340, 100), pixel(340, 260)];
    const fade = [pixel(303, 100)[3], pixel(410, 100)[3]];
    const centers = [pixel(440, 100), pixel(440, 260)];
    draw(false);
    return { rim, tail, fade, centers, off: pixel(340, 100)[3] };
  }, fixture(0));
  expect(result.rim).toEqual([
    [255, 0, 0, 255],
    [0, 0, 255, 255],
  ]);
  expect(result.centers[0]).toEqual(result.centers[1]);
  expect(result.tail[0]![0]).toBe(255);
  expect(result.tail[1]![2]).toBe(255);
  expect(result.fade[0]!).toBeLessThan(result.fade[1]!);
  expect(result.off).toBe(0);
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
      // Catch has a horizontal catcher. Only standard follows the Y axis of the curve.
      if (mode === 0) expect(turn[2]).toBeCloseTo(220);
      else expect(turn[2]).toBe(sample(replay, 250)?.[2]);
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

function single(mode: number) {
  const { map, replay } = fixture(mode);
  const note = { ...map.objects[1]!, time: 1000, end: 1000, x: 32, y: 100, sound: 0 };
  map.objects = [note];
  map.od = 10;
  replay.frames = [
    [0, 0, 0, 0],
    [1000, mode === 3 ? 1 : 32, 100, 1],
    [2000, 0, 0, 0],
  ];
  return { map, replay, note };
}

test('live UR follows successful timed judgements, rate changes and reverse seeks', () => {
  const { map, replay, note } = single(0);
  map.objects = [
    note,
    { ...note, time: 1400, end: 1400 },
    { ...note, time: 1700, end: 1700 },
    { ...note, time: 2100, end: 2100 },
  ];
  replay.frames = [
    [0, 0, 0, 0],
    [985, 32, 100, 1],
    [1050, 32, 100, 0],
    [1415, 32, 100, 1],
    [1450, 32, 100, 0],
    [2100, 32, 100, 1],
    [2300, 32, 100, 0],
  ];
  for (const [mods, rate] of [
    [64, 1.5],
    [256, 0.75],
    [0, 1],
  ] as const) {
    const play = { ...replay, mods, rate };
    expect(liveUr(map, play, 1415)).toBeCloseTo(150 / rate);
    expect(liveUr(map, play, 2099)).toBeCloseTo(150 / rate);
    expect(liveUr(map, play, 2100)).toBeCloseTo((Math.sqrt(150) * 10) / rate);
    expect(liveUr(map, play, 1414)).toBeUndefined();
    expect(analysisFor(map, play).ur).toBe(liveUr(map, play, 2300));
  }
  const mania = single(3);
  mania.map.objects = [{ ...mania.note, kind: 'hold', end: 1500 }];
  mania.replay.version = 30000019;
  mania.replay.frames = [
    [0, 0, 0, 0],
    [990, 1, 0, 0],
    [1510, 0, 0, 0],
    [1700, 0, 0, 0],
  ];
  expect(liveUr(mania.map, mania.replay, 1509)).toBeUndefined();
  expect(liveUr(mania.map, mania.replay, 1510)).toBeCloseTo(100);
});

test('inspector keeps recorded lazer PP, estimates and missing values distinct', () => {
  const { replay } = fixture(0);
  const attempt = {
    ...replay,
    version: 30000001,
    score: 620,
    estimates: [[1000, 12.6]] as [number, number][],
    simulated: [600],
    lazer: { passed: false, pp: 0 },
  };
  expect(resultLabels(attempt)).toEqual({
    playback: 'lazer · emulated',
    recordedFinal: 'Recorded final · 620 points · 0× · 0 misses · Failed · 0.0 pp',
    simulatedFinal: 'Simulated · 600 points · Estimate',
  });
  expect(livePp(attempt, 1000)).toBe(12.6);
  for (const pp of [undefined, null, -1, Number.NaN]) {
    expect(resultLabels({ ...attempt, lazer: { pp } }).recordedFinal).toContain('No recorded PP');
  }
  expect(resultLabels({ ...attempt, auto: true })).toEqual({});
  expect(resultLabels({ ...attempt, simulated: [620] }).simulatedFinal).toContain(
    'Matches recording',
  );
});

test('viewer retries superseded PP once and discards a removed track', async () => {
  const { map, replay } = single(0);
  const other = { ...replay };
  let calls = 0,
    active = true,
    draws = 0;
  const queue = performanceQueue(
    {
      performance: async () => {
        calls++;
        if (calls === 1) throw Error('Replay loading was cancelled.');
        if (calls === 3) active = false;
        return [10];
      },
    } as unknown as import('../modules/replay-viewer/src/model.ts').Viewer,
    () => active,
    () => draws++,
  );
  queue(map, replay);
  queue(map, other);
  await expect.poll(() => calls).toBe(3);
  expect(draws).toBe(1);
  expect(livePp(replay, 1000)).toBe(10);
  expect(other.estimates).toBeUndefined();
});

test('standard windows, physical buttons and client-specific notelock respect the first input', () => {
  const { map, replay, note } = single(0);
  const w = windows(playfield(map, replay), replay);
  expect([19, 20, 59, 60, 99, 100].map((t) => grade(w, t))).toEqual([3, 2, 2, 1, 1, 0]);
  const modern = { ...replay, version: 30_000_001 };
  const click = (t: number) =>
    review(map, {
      ...replay,
      frames: [
        [0, 0, 0, 0],
        [t, 32, 100, 5],
        [2000, 0, 0, 0],
      ],
    });
  expect(click(600).heads[0]?.time).toBe(1099.5);
  expect(click(601).heads[0]?.time).toBe(601);
  expect(click(902).heads[0]?.result).toBe(1);
  const held = review(map, {
    ...replay,
    frames: [
      [0, 0, 0, 1],
      [1000, 32, 100, 5],
      [1400, 0, 0, 0],
    ],
  });
  expect(held.misses).toHaveLength(1);
  const stopped = review(map, {
    ...replay,
    frames: [
      [0, 0, 0, 0],
      [1050, 0, 0, 0],
    ],
  });
  expect(stopped.misses).toHaveLength(0);
  const two = {
    ...map,
    objects: [
      {
        ...note,
        kind: 'slider' as const,
        end: 1400,
        path: [
          [32, 100],
          [80, 100],
        ] as [number, number][],
      },
      { ...note, time: 1500, end: 1500, x: 208 },
    ],
  };
  two.od = 5;
  const frames: Replay['frames'] = [
    [0, 0, 0, 0],
    [1000, 32, 100, 1],
    [1380, 208, 100, 3],
    [2000, 0, 0, 0],
  ];
  expect(review(two, { ...replay, frames }).heads[1]?.result).toBe(0);
  expect(review(two, { ...modern, frames }).heads[1]?.result).toBe(1);
});

test('live HUD grades distinguish clients, rulesets and exact thresholds', () => {
  expect(liveRank(0, true, undefined)).toBe('—');
  for (const mode of [0, 1]) {
    expect(liveRank(mode, false, 1, [0, 0, 0, 10])).toBe('SS');
    expect(liveRank(mode, false, mode === 1 ? 0.95 : 28 / 30, [0, 0, 1, 9])).toBe('A');
    expect(liveRank(mode, false, 0.95, [1, 0, 0, 19])).toBe('A');
    expect(liveRank(mode, true, 0.95, [1, 0, 0, 19])).toBe('A');
    expect(liveRank(mode, true, 0.95, [0, 0, 1, 9])).toBe('S');
    expect(liveRank(mode, false, 0.8, [2, 0, 0, 8])).toBe('C');
    expect(liveRank(mode, true, 0.8, [2, 0, 0, 8])).toBe('B');
  }
  expect(liveRank(0, false, 119 / 120, [0, 1, 0, 99])).toBe('S');
  expect(liveRank(0, false, 59 / 60, [0, 2, 0, 98])).toBe('A');
  for (const lazer of [false, true]) {
    expect([0.98, 0.94, 0.9, 0.85].map((accuracy) => liveRank(2, lazer, accuracy))).toEqual(
      lazer ? ['S', 'A', 'B', 'C'] : ['A', 'B', 'C', 'D'],
    );
    expect(liveRank(3, lazer, 0.95, [1, 0, 0, 0, 0, 19])).toBe(lazer ? 'S' : 'A');
  }
  expect(liveRank(3, true, 300 / 305, [0, 0, 0, 1, 0, 0])).toBe('SS');
  expect(liveRank(3, true, 2945 / 3050, [0, 0, 0, 0, 1, 9])).toBe('S');
});

test('projected accuracy includes all holds and droplets but excludes bonus sections', () => {
  for (const version of [20250101, 30_000_019]) {
    for (const mode of [1, 2, 3]) {
      const { map, replay } = fixture(mode);
      replay.version = version;
      const maximum = accuracyMaximum(map, replay);
      if (mode === 1) expect(maximum).toBe(600);
      if (mode === 2) expect(maximum).toBeGreaterThan(3 * 300);
      if (mode === 3) {
        expect(maximum).toBe(version === 20250101 ? 3 * 300 : 4 * 305);
        if (version === 20250101)
          expect(accuracyMaximum(map, { ...replay, mods: 1 << 29 })).toBe(4 * 300);
      }
      expect(skinJudgements({ map, replay }).at(-1)?.judged).toBe(maximum);
    }
  }
});

test('classic grades the whole slider while lazer judges the timed head and tracked checkpoints', () => {
  const { map, replay, note } = single(0);
  map.objects = [
    {
      ...note,
      kind: 'slider',
      ticks: [0.5],
      path: [
        [32, 100],
        [132, 100],
      ],
      end: 1500,
    },
  ];
  replay.frames = [
    [0, 0, 0, 0],
    [1040, 32, 100, 1],
    [1250, 82, 100, 1],
    [1470, 132, 100, 1],
    [1500, 132, 100, 0],
    [1600, 0, 0, 0],
  ];
  const old = analysisFor(map, replay);
  expect(analysisFor(map, replay)).toBe(old);
  expect(old.events.filter((x) => x.counts).map((x) => x.result)).toEqual([3]);
  expect(old.sounds.map((x) => x.time)).toEqual([1040, 1250, 1500]);
  expect(old.events.slice(-2).map((e) => [e.time, e.counts, e.combo, e.bonus])).toEqual([
    [1464, false, 'add', 30],
    [1500, true, 'keep', 0],
  ]);
  const beforeEnd = review(map, { ...replay, frames: replay.frames.slice(0, 4) });
  expect(beforeEnd.tails[0]).toBeUndefined();
  expect(beforeEnd.events.at(-1)).toMatchObject({ time: 1464, combo: 'add', counts: false });
  expect(beforeEnd.sounds.map((s) => s.time)).toEqual([1040, 1250]);
  const regrip: Replay = {
    ...replay,
    frames: [
      [0, 32, 100, 0],
      [1300, 92, 100, 0],
      [1450, 122, 100, 1],
      [1470, 126, 100, 1],
    ],
  };
  expect(scoreInput(map, regrip)?.events.at(-1)).toEqual([3, 1, 1, 30]);
  expect(review(map, regrip).events.every((e) => !e.counts)).toBe(true);
  const lazer = { ...replay, version: 30_000_010 };
  expect(
    analysisFor(map, lazer)
      .events.filter((x) => x.counts)
      .map((x) => x.result),
  ).toEqual([2]);
  const chart = performanceRequest(map, lazer)!;
  expect(chart.request.progress.samples.map((s) => [s.passed, s.combo, s.ticks, s.ends])).toEqual([
    [1, 1, 0, 0],
    [1, 2, 1, 0],
    [1, 3, 1, 1],
  ]);
  expect(chart.request.progress.samples.map((s) => s.judgedSliderParts)).toEqual([
    [0, 0],
    [1, 0],
    [1, 1],
  ]);
  const released: Replay = {
    ...lazer,
    frames: [...lazer.frames.slice(0, 3), [1280, 82, 100, 0], [1600, 0, 0, 0]],
  };
  const missed = performanceRequest(map, released)!;
  expect(missed.request.progress.samples.at(-1)).toMatchObject({ ends: 0, combo: 2 });
  const classic = { ...lazer, lazer: { mods: [{ acronym: 'CL' }] } };
  expect(performanceRequest(map, classic)?.request.progress).toMatchObject({
    classicSlider: true,
    samples: [{ ticks: 2, smallTicks: 1, ends: 0 }],
  });
  const cl = review(map, classic);
  expect(cl.tails[0]?.result).toBe(3);
  const accuracy = (play: Replay) => {
    const hud = skinJudgements({ map, replay: play });
    expect(hud.at(-1)?.judged).toBe(accuracyMaximum(map, play));
    return hud.map((e) => [e.value, e.judged]);
  };
  expect(accuracy(replay).at(-1)).toEqual([300, 300]);
  expect(accuracy(lazer)).toEqual([
    [100, 300],
    [130, 330],
    [280, 480],
  ]);
  expect(accuracy(released).at(-1)).toEqual([130, 480]);
  expect(accuracy(classic)).toEqual([
    [30, 30],
    [60, 60],
    [370, 370],
  ]);
  expect(accuracy({ ...classic, frames: released.frames }).at(-1)).toEqual([160, 370]);
  const dropped: Replay = {
    ...lazer,
    frames: [
      ...lazer.frames.slice(0, 2),
      [1150, 62, 100, 0],
      [1250, 82, 100, 0],
      [1400, 112, 100, 1],
      ...lazer.frames.slice(3),
    ],
  };
  expect(accuracy(dropped)).toEqual([
    [100, 300],
    [100, 330],
    [250, 480],
  ]);
  expect(skinJudgements({ map, replay: dropped }).at(-1)?.counts).toEqual([0, 0, 1, 0, 0, 0]);
  expect(
    review(map, {
      ...lazer,
      lazer: { mods: [{ acronym: 'CL', settings: { no_slider_head_accuracy: false } }] },
    }).heads[0]?.counts,
  ).toBe(true);
  const cut = review(map, { ...replay, frames: replay.frames.slice(0, 3) });
  expect(cut.tails[0]).toBeUndefined();
  expect(cut.sounds).toHaveLength(2);
});

test('taiko judges colour, high-OD Ok and same-frame drum strikes without borrowing a second hand', () => {
  const { map, replay, note } = single(1);
  replay.frames[1]![0] = 1045;
  expect(review(map, replay).heads[0]?.result).toBe(2);
  replay.frames = [
    [0, 0, 0, 0],
    [985, 0, 0, 2],
    [1005, 0, 0, 1],
    [1500, 0, 0, 0],
  ];
  expect(review(map, replay).heads[0]).toMatchObject({ time: 985, result: 0 });
  map.objects = [
    { ...note, sound: 4 },
    { ...note, time: 1030, end: 1030 },
  ];
  replay.frames = [
    [0, 0, 0, 0],
    [1000, 0, 0, 1],
    [1000, 0, 0, 5],
    [1500, 0, 0, 0],
  ];
  expect(review(map, replay).hits).toHaveLength(1);
});

test('mania scales each window by chart rate and distinguishes stable long notes from lazer tails', () => {
  const { map, replay, note } = single(3);
  replay.rate = 1.5;
  replay.frames[1]![0] = 820;
  expect(review(map, replay).heads[0]?.result).toBe(1);
  replay.frames[1]![0] = 1180;
  expect(review(map, replay).heads[0]?.result).toBe(0);
  expect(review(map, { ...replay, version: 30_000_010 }).heads[0]?.result).toBe(1);
  replay.rate = 0.75;
  replay.frames[1]![0] = 1120;
  expect(review(map, replay).misses).toHaveLength(1);
  replay.rate = 1;
  replay.mods = 16;
  const w = windows(playfield(map, replay), replay);
  expect(w.meh).toBe(86.5);
  replay.mods = 0;
  map.objects = [{ ...note, kind: 'hold', end: 1500 }];
  replay.frames = [
    [0, 0, 0, 0],
    [1010, 1, 0, 0],
    [1528, 0, 0, 0],
    [2000, 0, 0, 0],
  ];
  expect(
    review(map, replay)
      .events.filter((x) => x.counts)
      .map((x) => x.result),
  ).toEqual([5]);
  expect(
    review(map, { ...replay, version: 30_000_001 })
      .events.filter((x) => x.counts)
      .map((x) => x.result),
  ).toEqual([5, 3]);
  expect(review(map, { ...replay, frames: replay.frames.slice(0, 2) }).tails[0]).toBeUndefined();
});

test('recorded intro skip, tempo ramps and pitch policy survive seeks and explicit empty mod lists', () => {
  const { map, replay, note } = single(0);
  replay.frames[0]![0] = 450;
  expect(playbackStart(map, replay)).toBe(450);
  expect(playbackStart(map, { ...replay, auto: true })).toBe(0);
  map.objects = [note, { ...note, time: 5000, end: 5000 }];
  const ramp = { ...replay, lazer: { mods: [{ acronym: 'WU' }] } };
  expect([0, 1000, 2500, 4000, 6000, 2500].map((t) => rateAt(map, ramp, t))).toEqual([
    1, 1, 1.25, 1.5, 1.5, 1.25,
  ]);
  expect(pitchFollowsRate(ramp)).toBe(true);
  const down = {
    ...replay,
    lazer: {
      mods: [
        { acronym: 'WD', settings: { initial_rate: 1.5, final_rate: 0.5, adjust_pitch: false } },
      ],
    },
  };
  expect(rateAt(map, down, 2500)).toBe(1);
  expect(pitchFollowsRate(down)).toBe(false);
  expect(pitchFollowsRate({ ...replay, mods: 512 | 64 })).toBe(true);
  expect(pitchFollowsRate({ ...replay, mods: 64 })).toBe(false);
  expect(pitchFollowsRate({ ...replay, mods: 512, lazer: { mods: [] } })).toBe(false);
  expect(
    pitchFollowsRate({
      ...replay,
      lazer: { mods: [{ acronym: 'HT', settings: { adjust_pitch: true } }] },
    }),
  ).toBe(true);
});

test('replay input changes circle visibility and seek restores the rendered hit state', async ({
  page,
}) => {
  await page.addScriptTag({
    content: await browserBundle('modules/replay-viewer/src/paint.ts', 'ReplayRenderer'),
  });
  const result = await page.evaluate((view) => {
    const canvas = document.createElement('canvas');
    canvas.width = 640;
    canvas.height = 480;
    const ctx = canvas.getContext('2d')!;
    const { paint } = Reflect.get(
      window,
      'ReplayRenderer',
    ) as typeof import('../modules/replay-viewer/src/paint.ts');
    const map = {
      ...view.map,
      objects: [{ ...view.map.objects[1]!, time: 1000, end: 1000, x: 200, y: 200 }],
    };
    function frame(press: number, time: number) {
      const replay = {
        ...view.replay,
        frames: [
          [0, 200, 200, 0],
          [press, 200, 200, 1],
          [press + 20, 200, 200, 0],
          [2000, 200, 200, 0],
        ] as Replay['frames'],
      };
      paint(ctx, { ...view, map, replay, time, second: null, trails: false });
      return canvas.toDataURL();
    }
    const hit = frame(950, 1050),
      late = frame(1090, 1050),
      miss = frame(1600, 1050);
    const pending = late === miss;
    const resolved = frame(1090, 1190) !== frame(1600, 1190);
    return { pending, resolved, changed: hit !== late, restored: hit === frame(950, 1050) };
  }, fixture(0));
  expect(result).toEqual({ pending: true, resolved: true, changed: true, restored: true });
});

test('stable single-grade holds add combo on held updates, including after a regrip', () => {
  const { map, replay, note } = single(3);
  map.objects = [{ ...note, kind: 'hold', end: 1500 }];
  replay.frames = [
    [0, 0, 0, 0],
    [990, 1, 0, 0],
    [1089, 1, 0, 0],
    [1090, 1, 0, 0],
    [1120, 0, 0, 0],
    [1200, 1, 0, 0],
    [1305, 1, 0, 0],
    [1400, 1, 0, 0],
    [1405, 1, 0, 0],
    [1500, 0, 0, 0],
    [2000, 0, 0, 0],
  ];
  const legacy = review(map, replay).events;
  expect(legacy.filter((e) => e.combo === 'add').map((e) => e.time)).toEqual([
    1090, 1305, 1400, 1500,
  ]);
  expect(legacy.filter((e) => e.counts)).toHaveLength(1);
  let combo = 0,
    best = 0;
  for (const e of legacy) {
    if (e.combo === 'add') best = Math.max(best, ++combo);
    if (e.combo === 'break') combo = 0;
  }
  expect(best).toBe(3);
  expect(legacy.at(-1)).toMatchObject({ time: 1500, combo: 'add' });
  for (const variant of [{ version: 30_000_019 }, { mods: 1 << 29 }]) {
    const modern = review(map, { ...replay, ...variant }).events;
    expect(modern.filter((e) => e.counts)).toHaveLength(2);
    expect(modern.some((e) => e.time === 1090 || e.time === 1305)).toBe(false);
  }
});

test('dense stable and lazer mania PP checkpoints include whole chords and the final instant', () => {
  for (const [version, chords] of [
    [20250101, 1366],
    [30000019, 4097],
  ] as const) {
    const { map, replay, note } = single(3);
    map.cs = 4;
    replay.version = version;
    map.objects = [];
    replay.frames = [[0, 0, 0, 0]];
    for (let i = 0; i < chords; i++) {
      const time = 1000 + 300 * i;
      for (const x of [64, 192, 320]) map.objects.push({ ...note, x, time, end: time });
      replay.frames.push([time, 7, 0, 7], [time + 50, 0, 0, 0]);
    }
    const { times, request } = performanceRequest(map, replay)!;
    const { samples } = request.progress;
    expect(samples.length).toBeLessThanOrEqual(4096);
    expect(samples.length).toBe(chords <= 4096 ? chords : Math.ceil(chords / 2));
    expect(
      samples.every((s, i) => {
        const judged = 3 * (1 + (times[i]! - 1000) / 300);
        return s.passed === judged && s.combo === judged && s.grades[5] === judged;
      }),
    ).toBe(true);
    expect(samples.at(-1)?.passed).toBe(chords * 3);
  }
});

test('mania PP uses one difficulty object per hold and seeks to past checkpoints only', () => {
  const { map, replay, note } = single(3);
  map.objects = [
    { ...note, kind: 'hold', end: 1500 },
    { ...note, time: 1800, end: 1800 },
  ];
  replay.frames = [
    [0, 0, 0, 0],
    [1000, 1, 0, 0],
    [1100, 1, 0, 0],
    [1500, 0, 0, 0],
    [1800, 1, 0, 0],
    [2000, 0, 0, 0],
  ];
  for (const version of [20250101, 30000019]) {
    const play = { ...replay, version };
    const projected = performanceRequest(map, play)!;
    const snapshots = projected.request.progress.samples;
    const lazer = version > 30000000;
    expect(snapshots.map((s) => s.passed)).toEqual(lazer ? [1, 1, 2] : [1, 2]);
    expect(snapshots[0]?.grades[5]).toBe(1);
    expect(snapshots.at(-1)?.grades[5]).toBe(version > 30000000 ? 3 : 2);
    expect(projected.times).toEqual(lazer ? [1000, 1500, 1800] : [1500, 1800]);
    play.estimates = projected.times.map((t) => [t, t === 1000 ? 14 : t === 1500 ? 25.1 : 19.4]);
    expect([0, 1500, 1890, 1799, 1499].map((time) => livePp(play, time))).toEqual([
      0,
      25.1,
      19.4,
      25.1,
      lazer ? 14 : 0,
    ]);
    expect(performanceRequest(map, { ...play, auto: true })).toBeUndefined();
    expect(performanceRequest(map, { ...play, mods: 1 << 21 })).toBeUndefined();
  }
});

test('stable mania lanes held beyond the late window finish without inventing a release edge', () => {
  const { map, replay, note } = single(3);
  map.objects = [{ ...note, kind: 'hold', end: 1500 }];
  replay.frames = [
    [0, 0, 0, 0],
    [990, 1, 0, 0],
    [1621, 1, 0, 0],
    [1850, 0, 0, 0],
  ];
  const held = review(map, replay);
  expect(held.misses).toHaveLength(0);
  expect(held.tails[0]).toMatchObject({ error: null, result: 4 });
  expect(review(map, { ...replay, version: 30_000_001 }).tails[0]?.result).toBe(0);
  expect(
    review(map, {
      ...replay,
      frames: [
        [0, 0, 0, 0],
        [990, 1, 0, 0],
        [1530, 1, 0, 0],
      ],
    }).tails[0],
  ).toBeUndefined();
});

test('mania reproduces every grade from input without consulting recorded counts', () => {
  const { map, replay, note } = single(3);
  const offsets = [-130, -110, -80, -25, -60, 2];
  map.objects = offsets.map((_, i) => ({ ...note, time: 1000 + 500 * i, end: 1000 + 500 * i }));
  replay.frames = [[0, 0, 0, 0]];
  for (const [i, delta] of offsets.entries()) {
    const t = map.objects[i]!.time + delta;
    replay.frames.push([t, 1, 0, 0], [t + 40, 0, 0, 0]);
  }
  replay.frames.push([4000, 0, 0, 0]);
  replay.hits = { misses: 6, n50: 0, n100: 0, n300: 0, nGeki: 0, nKatu: 0 };
  expect(review(map, replay).events.map((e) => e.result)).toEqual([0, 1, 2, 3, 4, 5]);
  expect(points(3, 3, true)).toBeCloseTo(300 / 305);
  expect(points(3, 3)).toBe(1);
});

test('mania uses lane-local input priority, preserving simultaneous chord notes', () => {
  const { map, replay, note } = single(3);
  map.objects = [
    note,
    { ...note, time: 1050, end: 1050 },
    { ...note, x: 162, time: 1050, end: 1050 },
  ];
  replay.frames = [
    [0, 0, 0, 0],
    [1060, 3, 0, 0],
    [2000, 0, 0, 0],
  ];
  expect(review(map, replay).heads.map((h) => h?.result)).toEqual([4, 0, 5]);
  const modern = review(map, { ...replay, version: 30_000_016 });
  expect(modern.heads.map((h) => h?.result)).toEqual([0, 5, 5]);
  expect(modern.heads[0]?.time).toBe(1060);
  replay.frames = [
    [0, 0, 0, 0],
    [910, 1, 0, 0],
    [930, 0, 0, 0],
    [970, 1, 0, 0],
    [990, 0, 0, 0],
    [1050, 3, 0, 0],
    [1200, 0, 0, 0],
  ];
  expect(review(map, replay).heads.map((h) => h?.result)).toEqual([2, 5, 5]);
});

test('lazer breaks rebuilt combo when a missed hold head is followed by a body drop', () => {
  const { map, replay, note } = single(3);
  replay.version = 30_000_016;
  map.objects = [
    { ...note, kind: 'hold', end: 2000 },
    { ...note, x: 160, time: 1100, end: 1100 },
  ];
  replay.frames = [
    [0, 0, 0, 0],
    [850, 1, 0, 0],
    [1100, 3, 0, 0],
    [1150, 1, 0, 0],
    [1200, 0, 0, 0],
    [1800, 1, 0, 0],
    [2000, 0, 0, 0],
  ];
  const check = review(map, replay);
  expect(check.events.map((e) => [e.time, e.result, e.combo, e.counts])).toEqual([
    [850, 0, 'break', true],
    [1100, 5, 'add', true],
    [1200, 0, 'break', false],
    [2000, 1, 'add', true],
  ]);
  expect(check.misses).toHaveLength(1);
  expect(scoreInput(map, replay)?.events[2]).toEqual([0, 9, -1, 0]);
});

test('lazer early release inside the miss window is final, even if a later regrip is clean', () => {
  const { map, replay, note } = single(3);
  map.objects = [{ ...note, kind: 'hold', end: 2000 }];
  replay.version = 30_000_016;
  replay.frames = [
    [0, 0, 0, 0],
    [1000, 1, 0, 0],
    [1795, 0, 0, 0],
    [1850, 1, 0, 0],
    [2000, 0, 0, 0],
    [2300, 0, 0, 0],
  ];
  expect(review(map, replay).tails[0]).toMatchObject({ result: 0, time: 1795 });
  replay.frames = [
    [0, 0, 0, 0],
    [860, 1, 0, 0],
    [2000, 0, 0, 0],
    [2300, 0, 0, 0],
  ];
  const sparse = review(map, replay);
  expect(sparse.heads[0]?.result).toBe(0);
  expect(sparse.tails[0]).toMatchObject({ result: 1, time: 2000 });
});

test('stable hold grades appear once, handle regrips and wait for the actual overhold update', () => {
  const { map, replay, note } = single(3);
  map.objects = [{ ...note, kind: 'hold', end: 1500 }];
  replay.frames = [
    [0, 0, 0, 0],
    [980, 1, 0, 0],
    [990, 0, 0, 0],
    [1000, 1, 0, 0],
    [1500, 0, 0, 0],
    [2000, 0, 0, 0],
  ];
  const a = review(map, replay);
  expect(a.breaks).toHaveLength(1);
  expect(a.events.filter((x) => x.counts).map((x) => x.result)).toEqual([4]);
  const hud = skinJudgements({ map, replay });
  expect(hud.map((x) => x.lastGrade)).toEqual([-1, -1, 2]);
  expect(hud.at(-1)?.counts).toEqual([0, 0, 0, 0, 1, 0]);
  replay.frames = [
    [0, 0, 0, 0],
    [980, 1, 0, 0],
    [1600, 1, 0, 0],
  ];
  expect(review(map, replay).tails[0]).toBeUndefined();
  replay.frames.push([1628, 1, 0, 0], [1800, 0, 0, 0]);
  expect(review(map, replay).tails[0]).toMatchObject({ time: 1628, result: 2, error: null });
  expect(review(map, { ...replay, mods: 1 << 29 }).tails[0]?.result).toBe(0);
});

test('rate and difficulty mods respect the ruleset clock, lane count and hit boundaries', () => {
  for (const mode of [0, 1, 2, 3]) {
    const { map, replay } = single(mode);
    map.ar = 9;
    map.od = 8;
    map.cs = 4;
    const attempt = { ...replay, version: 30000019 };
    const hard = { ...attempt, mods: 16 };
    const easy = { ...attempt, mods: 2 };
    const dt = { ...attempt, mods: 64, rate: 1.5 };
    const ht = { ...attempt, mods: 256, rate: 0.75 };
    const field = (r: Replay) => playfield(map, r);
    const timing = (r: Replay) => windows(field(r), r);
    if (mode === 3) {
      expect([field(hard).columns, field(easy).columns]).toEqual([4, 4]);
      expect([hard, easy, dt, ht].map((r) => timing(r).great)).toEqual([28.5, 56.5, 60.5, 30.5]);
      const boundary = timing({ ...ht, mods: 258 });
      expect(grade(boundary, 42)).toBe(3);
      expect(grade(boundary, 43)).toBe(4);
    } else {
      expect([field(hard).od, field(easy).od, field(dt).od, field(ht).od]).toEqual([10, 4, 8, 8]);
      if (mode === 1) expect([field(hard).scrollRate, field(easy).scrollRate]).toEqual([1.4, 0.8]);
      if (mode === 0) {
        expect(field(hard).y(80)).toBe(304);
        expect(field(hard).preempt).toBe(450);
        expect(field(dt).preempt / dt.rate).toBe(400);
        expect([hard, easy, dt, ht].map((r) => timing(r).great)).toEqual([19.5, 55.5, 31.5, 31.5]);
        expect(
          scoreInput(map, {
            ...easy,
            lazer: { mods: [{ acronym: 'EZ', settings: { retries: 4 } }] },
          })?.easyRetries,
        ).toBe(4);
      }
    }
  }
});

test('mania and taiko use the recorded lazer build for rounding and preserve OD9 MAX', () => {
  const { map, replay } = single(3);
  map.od = 9;
  replay.version = 30_000_016;
  expect(windows(playfield(map, replay), replay).perfect).toBe(15.5);
  map.od = 8;
  replay.lazer = { client_version: '2025.607.1-lazer' };
  expect(windows(playfield(map, replay), replay).perfect).toBeCloseTo(16.1);
  map.mode = replay.mode = 1;
  map.od = 5;
  expect(windows(playfield(map, replay), replay).great).toBe(35);
  replay.lazer.client_version = '2025.702.0-tachyon';
  expect(windows(playfield(map, replay), replay).great).toBe(34.5);
  replay.lazer.client_version = '2025.710.0-lazer';
  expect(windows(playfield(map, replay), replay).great).toBe(34.5);
});

test('a lazer regrip can reach the next hold after a missed head', () => {
  const { map, replay, note } = single(3);
  replay.version = 30_000_016;
  map.objects = [
    { ...note, kind: 'hold', end: 1079 },
    { ...note, kind: 'hold', time: 1158, end: 1237 },
  ];
  replay.frames = [
    [0, 0, 0, 0],
    [1132, 1, 0, 0],
    [1237, 0, 0, 0],
    [1600, 0, 0, 0],
  ];
  const a = review(map, replay);
  expect(a.heads.map((e) => e?.result)).toEqual([0, 3]);
  expect(a.tails.map((e) => e?.result)).toEqual([0, 5]);
  expect(a.tails[0]?.time).toBe(1132);
});

test('mania judges an early final chord at EOF and keeps future notes unjudged', () => {
  const { map, replay, note } = single(3);
  map.objects = [note, { ...note, x: 160 }, { ...note, time: 1300, end: 1300 }];
  replay.frames = [
    [0, 0, 0, 0],
    [990, 3, 0, 0],
  ];
  for (const version of [20190101, 30000019]) {
    const attempt = { ...replay, version };
    expect(review(map, attempt).events.map((e) => e.result)).toEqual([5, 5]);
    const input = scoreInput(map, attempt);
    expect(input?.events).toEqual([
      [5, 0, 1, 0],
      [5, 0, 1, 0],
    ]);
    expect(scoreInput(map, { ...attempt, score: 123, combo: 0, misses: 10 })).toEqual(input);
  }
});

test('taiko rolls and alternating swells supply bonus hits separately from normal notes', () => {
  const { map, replay, note } = single(1);
  map.objects = [
    note,
    { ...note, kind: 'slider', sound: 4, time: 1500, end: 1750 },
    { ...note, kind: 'spinner', time: 2100, end: 2300 },
  ];
  replay.version = 30000019;
  replay.frames = [
    [0, 0, 0, 0],
    [1000, 0, 0, 1],
    [1100, 0, 0, 0],
    [1500, 0, 0, 1],
    [1510, 0, 0, 0],
    [1625, 0, 0, 1],
    [1700, 0, 0, 0],
    [2100, 0, 0, 1],
    [2110, 0, 0, 0],
    [2120, 0, 0, 1],
    [2200, 0, 0, 2],
    [2500, 0, 0, 0],
  ];
  expect(scoreInput(map, replay)?.events).toEqual([
    [3, 0, 1, 0],
    [3, 11, 0, 2],
    [3, 12, 0, 2],
  ]);
  expect(review(map, replay).events.filter((e) => e.counts)).toHaveLength(1);
});

test('stable taiko adjusts swell difficulty before applying Double Time', () => {
  const { map, replay, note } = single(1);
  replay.version = 20250101;
  map.od = 5;
  map.objects = [note, { ...note, kind: 'spinner', time: 2000, end: 4000 }];
  replay.frames = [
    [0, 0, 0, 0],
    [1000, 0, 0, 1],
    [1100, 0, 0, 0],
  ];
  for (let i = 0; i < 20; i++) replay.frames.push([2000 + i * 90, 0, 0, 1 + (i % 2)]);
  replay.frames.push([4200, 0, 0, 0]);
  replay.mods = 16;
  expect(scoreInput(map, replay)?.events.at(-1)).toEqual([3, 12, 0, 20]);
  const faster = { ...replay, mods: replay.mods | 64, rate: 1.5 };
  expect(scoreInput(map, faster)?.events.at(-1)).toEqual([3, 12, 0, 15]);
});

test('an adjacent taiko roll cannot reuse a regular strike', () => {
  const { map, note, replay } = single(1);
  map.objects = [
    note,
    { ...note, kind: 'slider', time: 1040, end: 1940 },
    { ...note, time: 2000, end: 2000 },
  ];
  replay.frames = [
    [0, 0, 0, 0],
    [1000, 0, 0, 1],
    [1200, 0, 0, 0],
    [1999, 0, 0, 1],
    [2300, 0, 0, 0],
  ];
  for (const version of [20190101, 30000019]) {
    expect(scoreInput(map, { ...replay, version })?.events).toEqual([
      [3, 0, 1, 0],
      [3, 0, 1, 0],
    ]);
  }
});

test('lazer mania preserves distinct key changes rounded to the same millisecond', () => {
  const { map, replay, note } = single(3);
  map.cs = 5;
  map.objects = [note, { ...note, x: 160, time: 1030, end: 1030 }];
  replay.version = 30000019;
  replay.frames = [
    [0, 0, 0, 0],
    [1000, 2, 0, 0],
    [1000, 3, 0, 0],
    [1400, 0, 0, 0],
  ];
  expect(scoreInput(map, replay)?.events).toEqual([
    [3, 0, 1, 0],
    [5, 0, 1, 0],
  ]);
});

test('stable Spun Out adds rotation points without extra grades or combo', () => {
  const { map, replay, note } = single(0);
  map.objects = [{ ...note, kind: 'spinner', end: 2000 }];
  replay.version = 20190101;
  replay.mods = 4096;
  replay.frames = Array.from({ length: 211 }, (_, i) => [10 * i, 256, 192, 0]);
  expect(scoreInput(map, replay)?.events).toEqual([...Array(4).fill([3, 15, 0, 0]), [3, 0, 1, 0]]);
});

test('stable roll contacts on opposite sides of a tick boundary can both score', () => {
  const { map, replay, note } = single(1);
  map.timing = [];
  map.objects = [{ ...note, kind: 'slider', end: 1500 }];
  replay.version = 20190101;
  replay.frames = [
    [0, 0, 0, 0],
    [1029, 0, 0, 1],
    [1030, 0, 0, 0],
    [1033, 0, 0, 1],
    [1040, 0, 0, 0],
    [1600, 0, 0, 0],
  ];
  expect(scoreInput(map, replay)?.events).toEqual([[3, 10, 0, 2]]);
});

test('an extra early stable strike can consume the next roll tick without points', () => {
  const { map, replay, note } = single(1);
  map.timing = [{ time: 0, beatLength: 800, velocity: 1 }];
  map.objects = [{ ...note, kind: 'slider', end: 1500 }];
  replay.version = 20190101;
  replay.frames = [
    [0, 0, 0, 0],
    [1000, 0, 0, 1],
    [1010, 0, 0, 0],
    [1040, 0, 0, 1],
    [1050, 0, 0, 0],
    [1090, 0, 0, 1],
    [1100, 0, 0, 0],
    [1200, 0, 0, 1],
    [1800, 0, 0, 0],
  ];
  expect(scoreInput(map, replay)?.events).toEqual([[3, 10, 0, 2]]);
  const clean = {
    ...replay,
    frames: replay.frames.filter(([time]) => time !== 1040 && time !== 1050),
  };
  expect(scoreInput(map, clean)?.events).toEqual([[3, 10, 0, 3]]);
});

test('strong taiko hits reserve the second hand and respect client release rules', () => {
  const { map, note, replay } = single(1);
  map.objects = [
    { ...note, sound: 4 },
    { ...note, time: 1050, end: 1050 },
  ];
  const attempt = (version: number, held: boolean, delay: number) => {
    const frames: Replay['frames'] = [
      [0, 0, 0, 0],
      [1000, 0, 0, 1],
      [1010, 0, 0, held ? 1 : 0],
      [1000 + delay, 0, 0, held ? 5 : 4],
      [1300, 0, 0, 0],
    ];
    return scoreInput(map, { ...replay, version, frames })?.events;
  };
  expect(attempt(30000019, true, 30)).toEqual([
    [3, 0, 1, 350],
    [0, 0, -1, 0],
  ]);
  expect(attempt(30000019, false, 20)).toEqual([
    [3, 0, 1, 0],
    [2, 0, 1, 0],
  ]);
  expect(attempt(20190101, true, 29)?.[0]).toEqual([3, 6, 1, 0]);
  expect(attempt(20190101, true, 30)?.[0]).toEqual([3, 0, 1, 0]);
});

test('a late lazer head must reach the entire overdue slider path before receiving repeat credits', () => {
  const { map, replay, note } = single(0);
  map.od = 5;
  map.cs = 4;
  // At 1120 the slider has returned twice. A 100px reverse is outside
  // the expanded 87.6px follow radius, while a 70px reverse is inside.
  for (const distance of [70, 100]) {
    const chart: Beatmap = {
      ...map,
      objects: [
        {
          ...note,
          kind: 'slider',
          spans: 4,
          end: 1240,
          path: [
            [32, 100],
            [32 + distance, 100],
          ],
        },
      ],
    };
    const late: Replay = {
      ...replay,
      version: 30000019,
      frames: [
        [0, 32, 100, 0],
        [1120, 32, 100, 1],
        [1180, 32 + distance, 100, 1],
        [1240, 32, 100, 1],
        [1300, 32, 100, 0],
      ],
    };
    const onTime: Replay = {
      ...late,
      frames: [
        [0, 32, 100, 0],
        [1000, 32, 100, 1],
        [1060, 32 + distance, 100, 1],
        ...late.frames.slice(1),
      ],
    };
    expect(review(chart, onTime).events.map((e) => e.result)).toEqual([3, 3, 3, 3, 3]);
    const result = review(chart, late);
    expect(result.events.map((e) => e.result)).toEqual(
      distance === 70 ? [1, 3, 3, 3, 3] : [1, 0, 0, 3, 3],
    );
    expect(result.events.map((e) => e.time)).toEqual([1120, 1120, 1120, 1180, 1204]);
    expect(result.breaks.map((b) => b.time)).toEqual(distance === 70 ? [] : [1120]);
    expect(result.sounds.filter((s) => s.sample === 'edge').map((s) => s.time)).toEqual(
      distance === 70 ? [1060, 1120, 1180, 1240] : [1180, 1240],
    );
    expect(performanceRequest(chart, late)?.request.progress.samples.at(-1)?.ticks).toBe(
      distance === 70 ? 3 : 1,
    );
  }
});

test('late lazer tracking does not recover an out-of-reach tick on a folded slider', () => {
  const { map, replay, note } = single(0);
  map.od = 5;
  map.cs = 4;
  map.objects = [
    {
      ...note,
      kind: 'slider',
      spans: 1,
      end: 1120,
      path: [
        [32, 100],
        [132, 100],
        [32, 100],
      ],
      ticks: [0.25, 0.5],
    },
  ];
  const late: Replay = {
    ...replay,
    version: 30000019,
    frames: [
      [0, 32, 100, 0],
      [1120, 32, 100, 1],
      [1300, 32, 100, 0],
    ],
  };
  const result = review(map, late);
  expect(result.events.map((e) => [e.sliderPart, e.time, e.result])).toEqual([
    ['head', 1120, 1],
    ['tick', 1120, 0],
    ['tick', 1120, 0],
    ['end', 1120, 0],
  ]);
  expect(result.breaks.map((b) => b.time)).toEqual([1120]);
});

test('a late lazer slider head settles before overdue ticks on the same update', () => {
  const { map, replay, note } = single(0);
  map.od = 5;
  map.objects = [
    {
      ...note,
      kind: 'slider',
      ticks: [0.25],
      spans: 1,
      path: [
        [32, 100],
        [52, 100],
      ],
      end: 1200,
    },
  ];
  replay.version = 30000019;
  replay.frames = [
    [0, 32, 100, 0],
    [1060, 32, 100, 1],
    [1200, 52, 100, 1],
    [1300, 52, 100, 0],
  ];
  expect(review(map, replay).events.map((e) => [e.sliderPart, e.time, e.result])).toEqual([
    ['head', 1060, 2],
    ['tick', 1060, 3],
    ['end', 1164, 3],
  ]);
  const cut: Replay = { ...replay, frames: [...replay.frames.slice(0, 2), [1170, 50, 100, 1]] };
  const result = review(map, cut);
  expect(result.tails[0]).toMatchObject({ time: 1164, result: 3 });
  expect(result.sounds.some((s) => s.time > 1170)).toBe(false);
  const released: Replay = {
    ...cut,
    frames: [...cut.frames.slice(0, 2), [1120, 48, 100, 0], [1170, 50, 100, 0]],
  };
  expect(review(map, released).tails[0]).toBeUndefined();
});

test('lazer mania shares a recovery press when it misses the following tap', () => {
  const { map, replay, note } = single(3);
  replay.version = 30000016;
  map.od = 5;
  map.objects = [
    { ...note, kind: 'hold', end: 1500 },
    { ...note, time: 1580, end: 1580 },
  ];
  replay.frames = [
    [0, 0, 0, 0],
    [1420, 1, 0, 0],
    [1500, 0, 0, 0],
    [2000, 0, 0, 0],
  ];
  const a = review(map, replay);
  expect(a.heads.map((e) => e?.result)).toEqual([0, 0]);
  expect(a.heads[1]?.time).toBe(1420);
  expect(a.tails[0]?.time).toBe(1500);
  expect(a.tails[0]?.result).toBe(1);
});
test('stable taiko applies head kiai and omits crowded roll endpoints', () => {
  const { map, replay, note } = single(1);
  replay.version = 20250101;
  const timing = [
    { time: 0, beatLength: 800, velocity: 1, kiai: true },
    { time: 1100, beatLength: 800, velocity: 1, kiai: false },
  ];
  map.timing = timing;
  const roll = { ...note, kind: 'slider' as const, end: 1300, sound: 4 };
  replay.frames = [
    [0, 0, 0, 0],
    [1000, 0, 0, 1],
    [1020, 0, 0, 0],
    [1300, 0, 0, 1],
    [1310, 0, 0, 0],
    [2000, 0, 0, 0],
  ];
  expect(scoreInput({ ...map, objects: [roll] }, replay)?.events[0]).toEqual([3, 18, 0, 2]);
  const fractional = { ...roll, end: 1300.8 };
  const near = { ...note, time: 1500, end: 1500 };
  expect(scoreInput({ ...map, objects: [fractional, near] }, replay)?.events[0]).toEqual([
    3, 18, 0, 1,
  ]);
  expect(
    scoreInput({ ...map, objects: [roll, { ...note, time: 1500, end: 1500 }] }, replay)?.events[0],
  ).toEqual([3, 18, 0, 1]);
});

test('a lazer strong hit survives an unrelated rim strike only while the first hand is held', () => {
  const { map, replay, note } = single(1);
  map.objects = [{ ...note, sound: 4 }];
  const bonus = (mask: number) =>
    scoreInput(map, {
      ...replay,
      version: 30000019,
      frames: [
        [0, 0, 0, 0],
        [1000, 0, 0, 1],
        [1010, 0, 0, mask],
        [1020, 0, 0, 7],
        [1400, 0, 0, 0],
      ],
    })?.events[0]?.[3];
  expect(bonus(3)).toBe(350);
  expect(bonus(2)).toBe(0);
});

test('taiko awards an equidistant lazer strike to the earlier unjudged roll tick', () => {
  const { map, replay, note } = single(1);
  map.objects = [{ ...note, kind: 'slider', end: 1500 }];
  map.timing = [{ time: 0, beatLength: 800, velocity: 1 }];
  replay.version = 30000019;
  replay.frames = [
    [0, 0, 0, 0],
    [1100, 0, 0, 1],
    [1110, 0, 0, 0],
    [1200, 0, 0, 1],
    [1600, 0, 0, 0],
  ];
  expect(scoreInput(map, replay)?.events[0]?.[3]).toBe(2);
});

test('stable taiko includes the exact outer miss boundary', () => {
  const { map, replay } = single(1);
  map.od = 5;
  const first = (t: number) =>
    review(map, {
      ...replay,
      version: 20250101,
      frames: [
        [0, 0, 0, 0],
        [t, 0, 0, 1],
        [999, 0, 0, 0],
        [1000, 0, 0, 1],
        [1200, 0, 0, 0],
      ],
    }).heads[0]?.result;
  expect(first(904)).toBe(3);
  expect(first(905)).toBe(0);
});

test('lazer SpunOut awards required rotations independently of pointer motion', () => {
  const { map, replay, note } = single(0);
  map.od = 5;
  map.objects = [{ ...note, kind: 'spinner', end: 3000 }];
  replay.frames = [
    [0, 0, 0, 0],
    [3100, 0, 0, 0],
  ];
  expect(scoreInput(map, { ...replay, version: 30000019, mods: 4096 })?.events[0]).toEqual([
    3, 0, 1, 50,
  ]);
});

test('older mania uses the same estimated grade for a shared regrip and the following head', () => {
  const { map, replay, note } = single(3);
  map.od = 5;
  replay.version = 30000000;
  map.objects = [
    { ...note, kind: 'hold', end: 1200 },
    { ...note, time: 1300, end: 1300 },
  ];
  replay.frames = [
    [0, 0, 0, 0],
    [1164, 1, 0, 0],
    [1200, 0, 0, 0],
    [1700, 0, 0, 0],
  ];
  expect(review(map, replay).heads[1]?.result).toBe(1);
  const adjusted = review(map, { ...replay, inputOffsets: [0, -250, 0, 0] });
  expect(adjusted.heads[1]).toMatchObject({ result: 0, error: null, missedError: -136 });
  expect(adjusted.tails[0]).toMatchObject({ time: 1200, result: 1 });
});

test('lazer mania includes the last valid release and regrip instants without expiring a cut recording', () => {
  const { map, replay, note } = single(3);
  map.od = 5;
  map.objects = [{ ...note, kind: 'hold', end: 1500 }];
  // 2025.607.1 uses a 136 ms Meh window at OD5 and a 204 ms release window.
  const held: Replay = {
    ...replay,
    version: 30_000_016,
    lazer: { client_version: '2025.607.1' },
    frames: [
      [0, 0, 0, 0],
      [1000, 1, 0, 0],
    ],
  };
  const release = (time: number, keys = 0): Replay => ({
    ...held,
    frames: [...held.frames, [time, keys, 0, 0]],
  });
  expect(review(map, release(1704)).tails[0]).toMatchObject({ time: 1704, result: 1, error: 204 });
  expect(review(map, release(1704, 1)).tails[0]).toBeUndefined();
  expect(review(map, release(1705, 1)).tails[0]?.result).toBe(0);
  expect(review(map, release(1705)).tails[0]?.result).toBe(0);
  expect(scoreInput(map, release(1704))?.events.map((e) => e[0])).toEqual([5, 1]);
  for (const press of [1636, 1637]) {
    const play: Replay = {
      ...held,
      frames: [...held.frames, [1100, 0, 0, 0], [press, 1, 0, 0], [1650, 0, 0, 0], [1800, 0, 0, 0]],
    };
    expect(review(map, play).events.map((e) => e.result)).toEqual([5, 0, press === 1636 ? 1 : 0]);
  }
  const cut: Replay = {
    ...held,
    frames: [
      [0, 0, 0, 0],
      [1136, 0, 0, 0],
    ],
  };
  expect(review(map, cut).heads[0]).toBeUndefined();
  expect(review(map, { ...cut, frames: [...cut.frames, [1137, 0, 0, 0]] }).heads[0]?.result).toBe(
    0,
  );
  // A rounded modern window and stable ScoreV2 retain their distinct limits.
  const modern = { ...release(1704), lazer: { client_version: '2025.710.0' } };
  expect(review(map, modern).tails[0]?.result).toBe(1);
  const stableV2 = { ...release(1668), version: 20250101, lazer: null, mods: 1 << 29 };
  expect(review(map, stableV2).tails[0]?.result).toBe(0);
});

test('older mania scales the estimated release time with the hold window', () => {
  const { map, replay, note } = single(3);
  map.od = 5;
  replay.version = 30000000;
  map.objects = [{ ...note, kind: 'hold', end: 1500 }];
  replay.frames = [
    [0, 0, 0, 0],
    [1000, 1, 0, 0],
    [1529, 0, 0, 0],
    [1800, 0, 0, 0],
  ];
  expect(review(map, replay).tails[0]?.result).toBe(5);
  expect(review(map, { ...replay, inputOffsets: [0, 0, 250, 0] }).tails[0]).toMatchObject({
    result: 3,
    time: 1529,
    error: 29,
  });
});
