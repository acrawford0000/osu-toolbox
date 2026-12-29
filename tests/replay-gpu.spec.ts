import { expect, test } from '@playwright/test';
import { build } from 'vite';
import type { PaintView } from '../modules/replay-viewer/src/model.ts';
import type { TileMessage } from '../modules/replay-viewer/src/tile-renderer.ts';

// Exercise the production shaders on CI without allowing software adapters
// in the viewer. The only mocked WebGL capability is adapter selection.
test.use({ launchOptions: { args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] } });

type Renderer = typeof import('../modules/replay-viewer/src/shared-renderer.ts') &
  typeof import('../modules/replay-viewer/src/paint.ts') &
  typeof import('../modules/replay-viewer/src/gpu.ts') &
  typeof import('../modules/replay-viewer/src/brush.ts') &
  typeof import('../modules/replay-viewer/src/tile-renderer.ts') &
  typeof import('../modules/replay-viewer/src/skin-layout.ts');
declare const ReplayGPU: Renderer;
declare const probe: {
  adapter: 'enabled' | 'software' | 'disabled';
  gl?: WebGL2RenderingContext;
  view: (mode: number, colour: string) => PaintView;
  contexts: number;
  draws: number;
  reads: number;
  image: HTMLImageElement;
  large: HTMLImageElement;
};

let bundle: string;
test.beforeAll(async () => {
  const built = await build({
    configFile: false,
    logLevel: 'error',
    plugins: [
      {
        name: 'replay-gpu-test',
        transform(code, id) {
          if (id.endsWith('/paint.ts'))
            return (
              code +
              '\nexport * from "./shared-renderer.ts"; export * from "./gpu.ts"; export * from "./brush.ts"; export * from "./skin-layout.ts";' +
              '\nexport * from "./tile-renderer.ts";'
            );
        },
      },
    ],
    build: {
      write: false,
      lib: { entry: 'modules/replay-viewer/src/paint.ts', name: 'ReplayGPU', formats: ['iife'] },
    },
  });
  const output = Array.isArray(built) ? built[0] : built;
  if (!output || !('output' in output)) throw Error('Expected a browser bundle');
  bundle = output.output[0].code;
});

test.beforeEach(async ({ page }) => {
  await page.addScriptTag({ content: bundle });
  await page.evaluate(async () => {
    async function texture(width: number) {
      const canvas = document.createElement('canvas');
      canvas.width = width;
      canvas.height = width / 2;
      const ctx = canvas.getContext('2d')!;
      ctx.fillStyle = 'black';
      ctx.fillRect(0, 0, width / 2, width / 4);
      ctx.fillStyle = '#f2945377';
      ctx.fillRect(width / 2, 0, width / 2, width / 4);
      ctx.fillStyle = '#71dcfa';
      ctx.fillRect(0, width / 4, width / 2, width / 4);
      const image = new Image();
      image.src = canvas.toDataURL();
      await image.decode();
      return image;
    }
    function view(mode: number, colour: string): PaintView {
      const skin = {
        name: 'Test',
        sounds: {},
        colors: [colour],
        flat: false,
        legacy: ReplayGPU.readLegacy(''),
        images: {
          hitcircle: probe.image,
          taikohitcircle: probe.image,
          'fruit-pear': probe.image,
          'mania-stage-light': probe.image,
          lightingn: probe.large,
        },
      };
      return {
        replay: {
          hash: '',
          mode,
          mods: 0,
          rate: 1,
          version: 0,
          player: 'A',
          date: '',
          score: 0,
          accuracy: null,
          combo: 0,
          misses: 0,
          frames: [
            [0, 0, 0, 0],
            [690, 1, 0, 0],
            [1500, 0, 0, 0],
          ],
        },
        map: {
          mode,
          title: '',
          creator: '',
          version: '',
          artist: '',
          offset: 0,
          stackLeniency: 0.7,
          cs: 4,
          ar: 6,
          od: 5,
          objects: [
            {
              x: 100,
              y: 100,
              time: 690,
              end: mode === 0 ? 1500 : 690,
              kind: mode === 0 ? 'slider' : 'circle',
              path:
                mode === 0
                  ? [
                      [100, 100],
                      [200, 100],
                      [320, 140],
                      [240, 230],
                      [200, 85],
                    ]
                  : [],
              sound: 0,
              combo: false,
              spans: 1,
              ticks: [],
            },
          ],
        },
        skin,
        second: null,
        time: mode === 3 ? 710 : 320,
        colors: ['#fabfed', '#faf8fe'],
        showFlashlight: false,
        showHidden: false,
        cursorSize: 1,
        trails: false,
      };
    }
    Object.assign(window, {
      probe: {
        view,
        adapter: 'enabled',
        contexts: 0,
        draws: 0,
        reads: 0,
        image: await texture(128),
        large: await texture(768),
      },
    });
    const create = OffscreenCanvas.prototype.getContext;
    Reflect.set(
      OffscreenCanvas.prototype,
      'getContext',
      function (this: OffscreenCanvas, kind: string, options: WebGLContextAttributes) {
        if (kind !== 'webgl2') return Reflect.apply(create, this, [kind, options]);
        probe.contexts++;
        if (probe.adapter === 'disabled') return null;
        const gl = Reflect.apply(create, this, [
          kind,
          { ...options, failIfMajorPerformanceCaveat: false },
        ]) as WebGL2RenderingContext;
        const info = gl.getExtension('WEBGL_debug_renderer_info');
        const get = gl.getParameter.bind(gl);
        gl.getParameter = (p) =>
          p === (info?.UNMASKED_RENDERER_WEBGL ?? gl.RENDERER)
            ? probe.adapter === 'software'
              ? 'ANGLE SwiftShader'
              : 'Test adapter'
            : get(p);
        probe.gl = gl;
        return gl;
      },
    );
    function count(target: object, method: string, counter: 'reads' | 'draws') {
      const original = Reflect.get(target, method);
      Reflect.set(target, method, function (this: object, ...args: unknown[]) {
        probe[counter]++;
        return Reflect.apply(original, this, args);
      });
    }
    count(CanvasRenderingContext2D.prototype, 'getImageData', 'reads');
    count(OffscreenCanvasRenderingContext2D.prototype, 'getImageData', 'reads');
    count(WebGL2RenderingContext.prototype, 'readPixels', 'reads');
    count(WebGL2RenderingContext.prototype, 'drawArrays', 'draws');
    count(WebGL2RenderingContext.prototype, 'drawArraysInstanced', 'draws');
  });
});

test('one context prepares all four modes and reuses independent slider layers across panels', async ({
  page,
}) => {
  const result = await page.evaluate(() => {
    const { paint, replayAcceleration, setReplayAcceleration } = ReplayGPU;
    const { view } = probe;
    const a = view(0, '#aa4590');
    const b: PaintView = {
      ...a,
      skin: {
        ...a.skin,
        colors: ['#648aef'],
        lazer: { base: 'argon-pro', hud: [], overlays: [], hudVisible: [] },
      },
    };
    const panels = [a, b, view(1, '#ffffff'), view(2, '#7777ff'), view(3, '#aaaa77')].map(
      (scene) => {
        const canvas = document.createElement('canvas');
        canvas.width = 640;
        canvas.height = 480;
        const ctx = canvas.getContext('2d')!;
        const draw = () => paint(ctx, scene);
        const pixels = () => ctx.getImageData(0, 0, 640, 480).data;
        return { draw, pixels };
      },
    );
    const progress = panels.map((p) => {
      p.draw();
      return replayAcceleration();
    });
    for (const p of panels) p.draw();
    // Each grid message independently clones the same revision. A second
    // reference must reuse identical track art without merging different skins.
    paint(document.createElement('canvas').getContext('2d')!, {
      ...a,
      map: structuredClone(a.map),
    });
    const active = replayAcceleration();
    const { draws, contexts, reads } = probe;
    const data = panels.map((p) => p.pixels());
    setReplayAcceleration('canvas');
    const differences = panels.map(({ draw, pixels }, index) => {
      draw();
      const gpu = data[index]!,
        cpu = pixels();
      let count = 0,
        sum = 0,
        changed = 0,
        worst = 0;
      // Compare visible colour, including sprites partially transparent at their edges.
      for (let i = 0; i < cpu.length; i += 4) {
        const a = gpu[i + 3]!,
          b = cpu[i + 3]!;
        if (!a && !b) continue;
        let delta = Math.abs(a - b);
        for (let c = i; c < i + 3; c++)
          delta = Math.max(delta, Math.abs(gpu[c]! * a - cpu[c]! * b) / 255);
        count++;
        sum += delta;
        if (delta > 3) changed++;
        worst = Math.max(worst, delta);
      }
      return { count, mean: sum / count, worst, changed: changed / count };
    });
    return {
      progress,
      active,
      draws,
      contexts,
      reads,
      differences,
      error: probe.gl?.getError(),
      manual: replayAcceleration(),
      totalDraws: probe.draws,
    };
  });
  expect(result.progress.map((p) => p.tints)).toEqual([1, 2, 3, 4, 5]);
  expect(result.active).toEqual(result.progress.at(-1));
  expect(result.active).toMatchObject({ status: 'webgl2', tracks: 2, lights: 1, fallbacks: 0 });
  expect(result).toMatchObject({ draws: 8, totalDraws: 8, contexts: 1, reads: 0, error: 0 });
  expect(result.manual.status).toBe('canvas');
  for (const [index, diff] of result.differences.entries()) {
    expect(diff.count).toBeGreaterThan(1000);
    // Distance-based antialiasing differs slightly from Skia's subpixel
    // coverage at the boundaries of the precomposed slider strokes.
    expect(diff.mean).toBeLessThan(index < 2 ? 2 : 0.2);
    // Scaled bitmap and canvas edges can round to different subpixels.
    // Check their area as well as the maximum change at an isolated edge.
    if (index >= 2) expect(diff.changed).toBeLessThan(0.002);
    expect(diff.worst).toBeLessThan(index < 2 ? 85 : 48);
  }
});

test('worker bitmaps keep the same vertical orientation for mania lighting and tinted arrows', async ({
  page,
}) => {
  const differences = await page.evaluate(async () => {
    const image = await createImageBitmap(probe.image);
    Object.defineProperties(image, {
      naturalWidth: { value: image.width },
      naturalHeight: { value: image.height },
    });
    const pixels = (tint: string | null) => {
      const layer = ReplayGPU.skinTexture(image as unknown as HTMLImageElement, tint);
      const ctx = new OffscreenCanvas(image.width, image.height).getContext('2d')!;
      ctx.drawImage(layer, 0, 0);
      return ctx.getImageData(0, 0, image.width, image.height).data;
    };
    const colors = [null, '#7183b5'];
    const gpu = colors.map(pixels);
    const active = ReplayGPU.replayAcceleration().status;
    ReplayGPU.setReplayAcceleration('canvas');
    const worst = colors.map((tint, i) =>
      pixels(tint).reduce((max, value, j) => Math.max(max, Math.abs(value - gpu[i]![j]!)), 0),
    );
    image.close();
    return { active, worst };
  });
  expect(differences.active).toBe('webgl2');
  for (const delta of differences.worst) expect(delta).toBeLessThanOrEqual(3);
});

test('unscaled tints and lights preserve partial alpha and bound oversized texture uploads', async ({
  page,
}) => {
  const result = await page.evaluate(() => {
    const { skinTexture, setReplayAcceleration } = ReplayGPU;
    const render = () =>
      [probe.image, probe.large].flatMap((image) =>
        ['#7183b5', null].map((color) => {
          const layer = skinTexture(image, color);
          const canvas = document.createElement('canvas');
          canvas.width = layer.width;
          canvas.height = layer.height;
          const ctx = canvas.getContext('2d')!;
          ctx.drawImage(layer, 0, 0);
          return {
            layer,
            width: canvas.width,
            pixels: ctx.getImageData(0, 0, canvas.width, canvas.height).data,
          };
        }),
      );
    const bitmaps: ImageBitmap[] = [];
    const transfer = OffscreenCanvas.prototype.transferToImageBitmap;
    OffscreenCanvas.prototype.transferToImageBitmap = function () {
      const bitmap = transfer.call(this);
      bitmaps.push(bitmap);
      return bitmap;
    };
    const gpu = render();
    const closed = bitmaps.map((bitmap) => bitmap.width === 0);
    setReplayAcceleration('canvas');
    return render().map(({ pixels, layer: replacement }, i) => {
      const { width, layer, pixels: actual } = gpu[i]!;
      let worst = 0;
      for (let c = 0; c < pixels.length; c++)
        worst = Math.max(worst, Math.abs(pixels[c]! - actual[c]!));
      return {
        width,
        worst,
        released: bitmaps[i]?.width === 0 && layer !== replacement,
        resolved: closed[i],
      };
    });
  });
  expect(result.map((r) => r.width)).toEqual([128, 128, 384, 384]);
  expect(result.map((r) => r.resolved)).toEqual([true, false, true, false]);
  for (const layer of result) {
    expect(layer.released).toBe(true);
    expect(layer.worst).toBeLessThanOrEqual(3);
  }
});

for (const adapter of ['disabled', 'software'] as const) {
  test('uses Canvas when WebGL is ' + adapter, async ({ page }) => {
    const result = await page.evaluate((adapter) => {
      const { skinTexture, replayAcceleration, setReplayAcceleration } = ReplayGPU;
      probe.adapter = adapter;
      setReplayAcceleration('canvas');
      const render = () => (skinTexture(probe.image, '#904aee') as HTMLCanvasElement).toDataURL();
      const expected = render(),
        initial = probe.contexts;
      setReplayAcceleration('auto');
      const actual = render();
      skinTexture(probe.image, null);
      return {
        initial,
        contexts: probe.contexts,
        same: expected === actual,
        ...replayAcceleration(),
      };
    }, adapter);
    expect(result).toMatchObject({
      initial: 0,
      contexts: 1,
      same: true,
      status: adapter === 'disabled' ? 'unavailable' : 'software',
      fallbacks: 2,
      tints: 0,
      lights: 0,
    });
  });
}

test('context loss invalidates prepared art and restoration reuses the same canvas', async ({
  page,
}) => {
  const result = await page.evaluate(async () => {
    const { skinTexture, replayAcceleration } = ReplayGPU;
    const render = () => skinTexture(probe.image, null);
    const first = render();
    const gl = probe.gl!;
    const ext = gl.getExtension('WEBGL_lose_context')!;
    const event = (name: string) =>
      new Promise<void>((resolve) =>
        gl.canvas.addEventListener(name, () => resolve(), { once: true }),
      );
    const lost = event('webglcontextlost');
    ext.loseContext();
    await lost;
    const fallback = render(),
      during = replayAcceleration();
    const restored = event('webglcontextrestored');
    // The browser must finish dispatching the loss event before restoration.
    setTimeout(() => ext.restoreContext(), 0);
    await restored;
    const after = render();
    const pixels = (layer: CanvasImageSource) => {
      const canvas = document.createElement('canvas');
      const ctx = canvas.getContext('2d')!;
      ctx.drawImage(layer, 0, 0);
      return [
        [0, 0],
        [0, 48],
        [96, 48],
      ].map(([x, y]) => Array.from(ctx.getImageData(x!, y!, 1, 1).data));
    };
    return {
      during,
      after: replayAcceleration(),
      same: gl === probe.gl,
      fresh: first !== fallback && fallback !== after,
      fallback: pixels(fallback),
      output: pixels(after),
    };
  });
  expect(result.during).toMatchObject({ status: 'lost', lights: 1, fallbacks: 1 });
  expect(result.after).toMatchObject({ status: 'webgl2', lights: 2, fallbacks: 1 });
  expect(result.same && result.fresh).toBe(true);
  expect(result.output).toEqual(result.fallback);
  expect(result.output).toEqual([
    [0, 0, 0, 0],
    [115, 224, 255, 250],
    [0, 0, 0, 0],
  ]);
});

test('the layer cache closes cold variants at both bounds without evicting a shared active skin', async ({
  page,
}) => {
  const result = await page.evaluate(() => {
    const { LayerCache } = ReplayGPU;
    const source = {};
    const cache = new LayerCache<{ layer: ImageBitmap }>(3, 16);
    function add(key: string, width: number) {
      const canvas = new OffscreenCanvas(width, 1);
      canvas.getContext('2d')!.fillRect(0, 0, width, 1);
      const bitmap = canvas.transferToImageBitmap();
      cache.set(cache.key(source, key), { layer: bitmap });
      return bitmap;
    }
    const red = add('red', 4),
      blue = add('blue', 4),
      green = add('green', 4);
    cache.get(cache.key(source, 'red'));
    const yellow = add('yellow', 4);
    const count = [red.width, blue.width, green.width, yellow.width];
    cache.get(cache.key(source, 'red'));
    const large = add('large', 12);
    return { count, pixels: [red.width, green.width, yellow.width, large.width] };
  });
  expect(result).toEqual({ count: [4, 0, 4, 4], pixels: [4, 0, 0, 12] });
});
for (const [count, dx, dy] of [
  [67, 58, 12],
  [48, 194, 102],
  [100, 58, 12],
  [132, 58, 12],
] as const) {
  test('dense sliders keep the hot set across draws · ' + count + ' tracks', async ({ page }) => {
    const builds = await page.evaluate(
      ({ count, dx, dy }) => {
        const { paint, replayAcceleration } = ReplayGPU;
        const scene = probe.view(0, '#999999');
        const base = scene.map.objects[0]!;
        // Each track is a unique shape. The second case needs 9.4 million
        // pixels even though there are fewer than 64 entries.
        scene.map.objects = Array.from({ length: count }, (_, i) => ({
          ...base,
          x: 50 + i,
          path: [
            [50 + i, 100],
            [50 + i + dx, 100 + dy],
          ],
        }));
        const ctx = document.createElement('canvas').getContext('2d')!;
        const changes = [];
        for (let n = 0; n < 4; n++) {
          const before = replayAcceleration().tracks;
          paint(ctx, { ...scene, time: scene.time + n * 7 });
          changes.push(replayAcceleration().tracks - before);
        }
        return changes;
      },
      { count, dx, dy },
    );
    const spill = Math.max(0, count - 128);
    expect(builds).toEqual([count, spill, spill, spill]);
  });
}

test('confirmed tiles preserve submission order and cancel every outstanding draw on stop', async ({
  page,
}) => {
  const result = await page.evaluate(async () => {
    const sent: number[] = [],
      returned: number[] = [];
    const canvas = document.createElement('canvas');
    class InlineURL extends URL {
      constructor(input: string | URL) {
        super(input, 'http://localhost/');
      }
    }
    let reply!: () => void;
    class WorkerStub {
      onmessage?: (event: MessageEvent) => void;
      postMessage(data: TileMessage) {
        if (data.type !== 'draw') return;
        if (!data.confirm) throw Error('Expected confirmed worker draw');
        sent.push(data.view.time);
        reply = () => {
          const buffer = new OffscreenCanvas(canvas.width, canvas.height);
          buffer.getContext('2d');
          this.onmessage?.(
            new MessageEvent('message', {
              data: { bitmap: buffer.transferToImageBitmap(), stats: { renderer: 'WebGPU' } },
            }),
          );
        };
      }
      terminate() {}
    }
    Object.assign(window, { URL: InlineURL, Worker: WorkerStub });
    const tile = new ReplayGPU.TileRenderer(canvas.getContext('2d')!);
    const view = probe.view(0, '#999999');
    view.skin.images = {};
    function submit(time: number) {
      tile.draw(
        { ...view, time },
        'webgpu',
        () => {},
        false,
        { time, at: time, rate: 1 },
        (result) => {
          returned.push(result ? time : -time);
          result?.bitmap.close();
        },
      );
    }
    submit(1);
    await Promise.resolve();
    reply();
    submit(2);
    submit(3);
    submit(4);
    reply();
    reply();
    submit(5);
    tile.stop();
    reply();
    return { sent, returned };
  });
  expect(result).toEqual({ sent: [1, 2, 3, 4, 5], returned: [1, 2, 3, -4, -5] });
});

test('delayed tiles present continuous playback but discard pre-seek and pre-pause frames', async ({
  page,
}) => {
  const result = await page.evaluate(async () => {
    // Hold each completion until a newer clock sample is queued.
    const sent: number[] = [];
    const presented: number[] = [];
    let complete!: () => void;
    const canvas = document.createElement('canvas');
    // The classic test bundle has no import.meta.url. Give its worker a
    // base URL without requesting a script from the network.
    class InlineURL extends URL {
      constructor(input: string | URL) {
        super(input, 'http://localhost/');
      }
    }
    class HeldWorker {
      onmessage?: (e: MessageEvent) => void;
      postMessage(data: TileMessage) {
        if (data.type !== 'draw') return;
        sent.push(data.view.time);
        complete = () => {
          const bitmap = new OffscreenCanvas(canvas.width, canvas.height);
          bitmap.getContext('2d');
          this.onmessage?.(
            new MessageEvent('message', { data: { bitmap: bitmap.transferToImageBitmap() } }),
          );
        };
      }
      terminate() {}
    }
    Object.assign(window, { URL: InlineURL, Worker: HeldWorker });
    const tile = new ReplayGPU.TileRenderer(canvas.getContext('2d')!);
    const scene = probe.view(0, '#999999');
    scene.skin.images = {};
    function frame(at: number, time: number, rate = 1) {
      tile.draw({ ...scene, time }, 'canvas', () => presented.push(time), !rate, {
        at,
        time,
        rate,
      });
    }
    frame(0, 1000);
    // The empty skin needs only the artwork promise's first continuation.
    await Promise.resolve();
    if (!sent.length) throw Error('Tile fell back before sending its first worker draw.');
    frame(200, 1200);
    frame(400, 1401);
    complete();
    frame(410, 18000);
    frame(420, 18010);
    complete();
    frame(430, 3000);
    complete();
    frame(440, 3010, 0);
    frame(450, 3010);
    complete();
    complete();
    tile.stop();
    return { sent, presented };
  });
  expect(result.sent).toEqual([1000, 1401, 18010, 3000, 3010]);
  expect(result.presented).toEqual([1000, 3010]);
});

test('synchronous grid tiles share one cache frame across all canvases', async ({ page }) => {
  const builds = await page.evaluate(() => {
    const { paint, replayAcceleration } = ReplayGPU;
    const tiles = [0, 1, 2].map((tile) => {
      const view = probe.view(0, '#999999');
      const base = view.map.objects[0]!;
      view.map.objects = Array.from({ length: 23 }, (_, i) => ({
        ...base,
        x: 100 + tile * 23 + i,
        path: [
          [100, 100],
          [150, 105],
        ],
      }));
      return { view, ctx: document.createElement('canvas').getContext('2d')! };
    });
    return Array.from({ length: 3 }, () => {
      const batch = {};
      for (const { ctx, view } of tiles) paint(ctx, view, batch);
      return replayAcceleration().tracks;
    });
  });
  expect(builds).toEqual([69, 69, 69]);
});

test('preload one upcoming slider per warm paint without showing it or crossing a seek', async ({
  page,
}) => {
  const result = await page.evaluate(() => {
    const { paint, replayAcceleration } = ReplayGPU;
    const scene = probe.view(0, '#999999');
    const base = scene.map.objects[0]!;
    scene.map.objects = [1500, 1600, 3100].map((time, index) => ({
      ...base,
      time,
      end: time + 900,
      x: 100 + index * 30,
    }));
    const ctx = document.createElement('canvas').getContext('2d')!;
    const frames = [];
    const visible = [];
    // AR 6 shows objects 1050 ms early. No upcoming body should appear
    // while warming the 300 ms lookahead.
    for (const time of [0, 320, 321, 330, 650, 1900, 320]) {
      ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);
      paint(ctx, { ...scene, time });
      frames.push(replayAcceleration().tracks);
      // The playback cursor is outside this region of the playfield.
      visible.push(ctx.getImageData(100, 36, 100, 80).data.some((value) => value !== 0));
    }
    return { frames, visible };
  });
  expect(result.frames).toEqual([0, 1, 2, 2, 2, 3, 3]);
  expect(result.visible).toEqual([false, false, false, false, true, true, false]);
});

test('burst capacity protects visible layers and returns to normal after a quiet frame', async ({
  page,
}) => {
  const result = await page.evaluate(() => {
    const layers = new ReplayGPU.LayerCache<{ layer: ImageBitmap }>(2, 8, {
      entries: 4,
      pixels: 12,
    });
    function insert(key: string) {
      const canvas = new OffscreenCanvas(4, 1);
      canvas.getContext('2d')!.fillRect(0, 0, 4, 1);
      const bitmap = canvas.transferToImageBitmap();
      layers.set(key, { layer: bitmap });
      return bitmap;
    }
    layers.beginFrame();
    const a = insert('a'),
      b = insert('b');
    layers.beginFrame();
    const c = insert('c');
    const refused = !layers.reserve(4);
    const active = [a.width, b.width, c.width];
    layers.get('b');
    layers.beginFrame();
    const quiet = [a.width, b.width, c.width];
    return { refused, active, quiet };
  });
  expect(result).toEqual({ refused: true, active: [4, 4, 4], quiet: [0, 4, 4] });
});

test('an overlapping slider group warms one track per paint and stops at its release', async ({
  page,
}) => {
  const result = await page.evaluate(() => {
    const { paint, replayAcceleration } = ReplayGPU;
    const scene = probe.view(0, '#999999');
    const base = scene.map.objects[0]!;
    scene.map.objects = Array.from({ length: 12 }, (_, i) => ({
      ...base,
      x: 100 + i,
      time: 2000 + i * 200,
      end: i < 10 ? 4000 : 5000,
    }));
    const ctx = document.createElement('canvas').getContext('2d')!;
    const counts = [];
    // First start is 950 ms beyond visibility. The last pair belongs to a different group.
    for (let time = 0; time < 12; time++) {
      paint(ctx, { ...scene, time });
      counts.push(replayAcceleration().tracks);
    }
    paint(ctx, { ...scene, time: 2700 });
    counts.push(replayAcceleration().tracks);
    return counts;
  });
  expect(result).toEqual([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 10, 10, 11]);
});

test('a busy playfield prepares the start of the next group across a release', async ({ page }) => {
  const result = await page.evaluate(() => {
    const { paint, replayAcceleration } = ReplayGPU;
    const scene = probe.view(0, '#999999');
    const base = scene.map.objects[0]!;
    scene.map.objects = Array.from({ length: 34 }, (_, i) => ({
      ...base,
      x: 100 + i,
      time: i < 32 ? 690 : i === 32 ? 2200 : 3600,
      end: i < 32 ? 1500 : 4000,
    }));
    const ctx = document.createElement('canvas').getContext('2d')!;
    return [320, 330, 340].map((time) => {
      paint(ctx, { ...scene, time });
      return replayAcceleration().tracks;
    });
  });
  expect(result).toEqual([32, 33, 33]);
});

test('slider ball preparation spreads distinct colour variants across warm paints', async ({
  page,
}) => {
  const result = await page.evaluate(() => {
    const { paint, replayAcceleration } = ReplayGPU;
    const scene = probe.view(0, '#999999');
    scene.map.objects[0]!.time = 3000;
    scene.map.objects[0]!.end = 5000;
    scene.skin.legacy!.sliderBallTint = true;
    scene.skin.colors = ['#111111', '#222222'];
    scene.skin.animations = { sliderb: [probe.image, probe.large, probe.image] };
    const ctx = document.createElement('canvas').getContext('2d')!;
    return Array.from({ length: 7 }, (_, time) => {
      paint(ctx, { ...scene, time });
      return replayAcceleration().tints;
    });
  });
  expect(result).toEqual([1, 2, 3, 4, 4, 4, 4]);
});

test('ball preload skips oversized sets and supports fixed skin colours', async ({ page }) => {
  const result = await page.evaluate(() => {
    const { paint, replayAcceleration } = ReplayGPU;
    const scene = probe.view(0, '#999999');
    scene.map.objects[0]!.time = 3000;
    scene.map.objects[0]!.end = 5000;
    scene.skin.legacy!.sliderBallTint = true;
    scene.skin.colors = Array.from({ length: 24 }, (_, i) => '#1234' + (16 + i).toString(16));
    scene.skin.animations = { sliderb: [probe.image, probe.large] };
    const ctx = document.createElement('canvas').getContext('2d')!;
    paint(ctx, scene);
    const skipped = replayAcceleration().tints;
    const fixed = {
      ...scene.skin,
      legacy: { ...scene.skin.legacy!, sliderBallTint: false, sliderBall: '#ffffff' },
    };
    paint(ctx, { ...scene, skin: fixed });
    paint(ctx, { ...scene, skin: fixed });
    return [skipped, replayAcceleration().tints];
  });
  expect(result).toEqual([0, 2]);
});

test('a shared track page stays charged until the last entry leaves', async ({ page }) => {
  const result = await page.evaluate(() => {
    const cache = new ReplayGPU.LayerCache<{ layer: ImageBitmap }>(2, 8);
    const make = () => {
      const buffer = new OffscreenCanvas(8, 1);
      buffer.getContext('2d')!.fillRect(0, 0, 8, 1);
      return buffer.transferToImageBitmap();
    };
    const a = make(),
      b = make();
    const add = (key: string, layer: ImageBitmap) => cache.set(key, { layer });
    const accepted = [add('a', a), add('b', a), add('a', b), add('c', a)];
    const live = [a.width, b.width, cache.owns(a), cache.owns(b)];
    const replace = add('d', b);
    const evicted = [a.width, b.width, cache.owns(a), cache.owns(b)];
    cache.clear();
    return { accepted, live, replace, evicted, closed: b.width };
  });
  expect(result).toEqual({
    accepted: [true, true, false, true],
    live: [8, 8, true, false],
    replace: true,
    evicted: [0, 8, false, true],
    closed: 0,
  });
});

test('packed tracks keep their individual pixels after a seek, page loss and a graphics reset', async ({
  page,
}) => {
  const result = await page.evaluate(() => {
    const { paint, setReplayAcceleration, replayAcceleration } = ReplayGPU;
    const scene = probe.view(0, '#e21172');
    const ctx = document.createElement('canvas').getContext('2d')!;
    ctx.canvas.width = 787;
    ctx.canvas.height = 443;
    paint(ctx, probe.view(0, '#1188ff'));
    const base = scene.map.objects[0]!;
    scene.map.objects = Array.from({ length: 18 }, (_, i) => {
      const x = 35 + i * 13,
        y = 60 + (i % 4) * 42;
      return {
        ...base,
        time: 2100,
        end: 5000,
        x,
        y,
        path: [
          [x, y],
          [x + 132, y + 116],
          [x + 124, y],
          [x, y + 114],
        ],
      };
    });
    const pages = new Set<OffscreenCanvas>();
    // Inspect each source before scaling and blending. Fractional placement
    // and compositing 18 translucent layers amplify backend rounding.
    const original = ctx.drawImage;
    const scratch = new OffscreenCanvas(1, 1);
    const copy = scratch.getContext('2d', { willReadFrequently: true })!;
    let capture = false;
    let tracks: { destination: unknown[]; pixels: Uint8ClampedArray }[] = [];
    Reflect.set(ctx, 'drawImage', (...args: unknown[]) => {
      const source = args[0];
      const packed =
        args.length === 9 && source instanceof OffscreenCanvas && source.width === 1152;
      const standalone = args.length === 5 && source instanceof ImageBitmap;
      if (capture && (packed || standalone)) {
        if (packed) pages.add(source);
        const [sx, sy, w, h] = packed
          ? (args.slice(1, 5) as [number, number, number, number])
          : ([0, 0, source.width, source.height] as const);
        if (scratch.width !== w) scratch.width = w;
        if (scratch.height !== h) scratch.height = h;
        copy.clearRect(0, 0, w, h);
        copy.drawImage(source, sx, sy, w, h, 0, 0, w, h);
        tracks.push({
          destination: [w, h, ...args.slice(-4), ctx.globalAlpha],
          pixels: copy.getImageData(0, 0, w, h).data,
        });
      }
      Reflect.apply(original, ctx, args);
    });
    for (let t = 0; t < 20; t++) paint(ctx, { ...scene, time: t });
    const draw = () => {
      tracks = [];
      capture = true;
      paint(ctx, { ...scene, time: 1250 });
      return tracks;
    };
    const packed = draw(),
      count = pages.size;
    const before = replayAcceleration().tracks;
    pages.values().next().value?.dispatchEvent(new Event('contextlost'));
    const restored = draw();
    const rebuilt = replayAcceleration().tracks - before;
    setReplayAcceleration('canvas');
    setReplayAcceleration('auto');
    const cold = draw();
    function difference(packed: Uint8ClampedArray, other: Uint8ClampedArray) {
      let max = 0,
        sum = 0,
        changed = 0;
      for (let i = 0; i < packed.length; i += 4) {
        const a = packed[i + 3]!,
          b = other[i + 3]!;
        let delta = Math.abs(a - b);
        for (let j = i; j < i + 3; j++)
          delta = Math.max(delta, Math.abs(a * packed[j]! - b * other[j]!) / 255);
        max = Math.max(max, delta);
        sum += delta;
        if (delta > 2) changed++;
      }
      return { max, mean: sum / (packed.length / 4), changed };
    }
    function compare(other: typeof tracks) {
      const destination = (track: (typeof tracks)[number]) => track.destination;
      const same =
        JSON.stringify(packed.map(destination)) === JSON.stringify(other.map(destination));
      if (!same) throw Error('Track size, position, opacity or draw order changed');
      return packed.map((track, i) => difference(track.pixels, other[i]!.pixels));
    }
    return { count, rebuilt, restored: compare(restored), cold: compare(cold) };
  });
  expect(result.count).toBeGreaterThan(1);
  expect(result.rebuilt).toBe(18);
  expect(result.restored).toHaveLength(18);
  for (const diff of [...result.restored, ...result.cold]) {
    // Shader coordinates can round differently on the larger scratch surface.
    expect(diff.max).toBeLessThanOrEqual(5);
    expect(diff.mean).toBeLessThan(0.02);
    expect(diff.changed).toBeLessThan(150);
  }
});

test('transparent single-pixel tails suppress fallback while opaque tails still draw', async ({
  page,
}) => {
  const result = await page.evaluate(async () => {
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 1;
    const texture = async () => {
      const image = new Image();
      image.src = canvas.toDataURL();
      await image.decode();
      return image;
    };
    const blank = await texture();
    canvas.getContext('2d')!.fillRect(0, 0, 1, 1);
    const visible = await texture();
    const ctx = document.createElement('canvas').getContext('2d')!;
    const base = probe.view(0, '#edbcab');
    const original = ctx.drawImage;
    const calls: number[] = [];
    Reflect.set(ctx, 'drawImage', (...args: unknown[]) => {
      const image = args[0] as ImageBitmap;
      if (image.width === 1) calls.push(image.width);
      Reflect.apply(original, ctx, args);
    });
    return [blank, blank, visible].map((sprite) => {
      base.skin.images.sliderendcircle = sprite;
      ReplayGPU.paint(ctx, base);
      return [calls.length, probe.reads];
    });
  });
  expect(result).toEqual([
    [0, 1],
    [0, 1],
    [1, 2],
  ]);
});

test('losing a resolved tint releases old lights and restarts ball preparation', async ({
  page,
}) => {
  const result = await page.evaluate(() => {
    const { paint, skinTexture, replayAcceleration } = ReplayGPU;
    const scene = probe.view(0, '#912abc');
    scene.map.objects[0]!.time = 3000;
    scene.map.objects[0]!.end = 5000;
    scene.skin.legacy!.sliderBallTint = true;
    scene.skin.animations = { sliderb: [probe.image, probe.large] };
    const ctx = document.createElement('canvas').getContext('2d')!;
    for (const time of [0, 1, 2]) paint(ctx, { ...scene, time });
    const before = replayAcceleration().tints;
    const light = skinTexture(probe.image, null);
    const tint = skinTexture(probe.image, '#912abc');
    if (!(tint instanceof OffscreenCanvas)) throw Error('expected a resolved tint');
    tint.dispatchEvent(new Event('contextlost'));
    for (const time of [3, 4]) paint(ctx, { ...scene, time });
    return {
      before,
      after: replayAcceleration().tints,
      closed: light.width === 0,
      fresh: skinTexture(probe.image, '#912abc') !== tint,
    };
  });
  expect(result).toEqual({ before: 2, after: 4, closed: true, fresh: true });
});

test('shared renderer accepts projected mods and leaves unsupported attempts on Canvas', async ({
  page,
}) => {
  expect(
    await page.evaluate(() => {
      const check = (mode: number, mods: number, names: string[] = [], auto = false) =>
        ReplayGPU.supportedReplay({
          ...probe.view(mode, '#123456').replay,
          mods,
          auto,
          lazer: { mods: names.map((acronym) => ({ acronym })) },
        });
      return [
        check(0, 16 | 64 | 8),
        check(0, 2 | 256 | 1024),
        check(0, 2048 | 16, ['AT', 'HR'], true),
        check(1, 16, ['CS']),
        check(3, 1 << 30, ['MR', 'DA', 'CS']),
        check(2, 8 | 16),
        check(3, 1 << 21),
        check(0, 0, ['RD']),
        check(0, 2048),
        check(0, 0, ['CS']),
      ];
    }),
  ).toEqual([true, true, true, true, true, true, false, false, false, false]);
});
