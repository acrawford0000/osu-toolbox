import { expect, test, type Page } from '@playwright/test';
import { build } from 'vite';

test.use({ deviceScaleFactor: 1.5 });

async function setup(page: Page) {
  for (const file of ['view', 'paint', 'gpu']) {
    const result = await build({
      configFile: false,
      logLevel: 'error',
      build: {
        write: false,
        lib: {
          entry: 'packages/ui/src/components/atlas/' + file + '.ts',
          name: file,
          formats: ['iife'],
        },
      },
    });
    const bundle = Array.isArray(result) ? result[0] : result;
    if (!bundle || !('output' in bundle)) throw Error('Expected a browser bundle');
    await page.addScriptTag({ content: bundle.output[0].code });
  }
  await page.addStyleTag({ path: 'packages/ui/src/tokens.css' });
}

test('panning reuses detail across small moves and fills exposed edges without stale pixels', async ({
  page,
}) => {
  await setup(page);
  const results = await page.evaluate(() => {
    const { scene } = Reflect.get(
      window,
      'view',
    ) as typeof import('../packages/ui/src/components/atlas/view.ts');
    const { painter } = Reflect.get(
      window,
      'paint',
    ) as typeof import('../packages/ui/src/components/atlas/paint.ts');
    const ids = Uint32Array.from({ length: 4096 }, (_, i) => i);
    const data = {
      width: 320,
      height: 320,
      x: Float32Array.from(ids, (i) => (i % 64) * 5 + 2),
      y: Float32Array.from(ids, (i) => Math.floor(i / 64) * 5 + 2),
      group: new Uint16Array(ids.length),
      tone: Uint8Array.from(ids, (i) => i % 8),
      districts: [{ path: 'M41 25H130V255H41Z', tone: 1, region: 0 }],
      regions: [
        {
          label: 'East',
          mode: 'Sample',
          x: 80,
          y: 140,
          count: ids.length,
          width: 100,
          height: 240,
        },
      ],
      landmarks: [],
    };
    const model = scene(data, ids);
    let visited = 0;
    const draw = painter({
      ...model,
      visit(l, t, r, b, fn) {
        model.visit(l, t, r, b, (i) => {
          visited++;
          fn(i);
        });
      },
    });
    const canvas = document.createElement('canvas');
    const reference = document.createElement('canvas');
    const pixels = (c: HTMLCanvasElement) =>
      c.getContext('2d')!.getImageData(0, 0, c.width, c.height).data;
    // Include diagonals, reversals, a jump beyond the cache, a resize and a zoom.
    function compare(left: number, top: number, w = 320, scale = 4) {
      const frame = { left, top, w, h: 216, scale, zoom: 6 };
      visited = 0;
      draw(canvas, frame, undefined);
      const fresh = painter(model);
      fresh(reference, frame, undefined);
      fresh.dispose();
      const actual = pixels(canvas),
        expected = pixels(reference);
      // A path clipped at a strip edge can have different antialiasing
      // from the same path in a single full-canvas batch.
      let different = 0;
      for (let i = 0; i < expected.length; i += 4)
        for (let channel = i; channel < i + 4; channel++)
          if (Math.abs(actual[channel]! - expected[channel]!) > 8) {
            different++;
            break;
          }
      return { visited, diff: different / (canvas.width * canvas.height) };
    }
    const checks = [
      compare(-252, -200),
      compare(-250, -196),
      compare(-150, -100),
      compare(-40, -200),
      compare(-198, -100),
      compare(-302, -242),
      compare(-440, -242),
      compare(-440, -80),
      compare(36, -410),
      compare(36, -410, 402),
      compare(36, -410, 402, 5),
    ];
    draw.dispose();
    checks.push(compare(36, -410, 402, 5));
    return checks;
  });
  for (const check of results) expect(check.diff).toBeLessThan(0.001);
  expect(results[0]!.visited).toBeGreaterThan(0);
  expect(results[1]!.visited).toBe(0);
  expect(results[2]!.visited).toBeLessThan(results[0]!.visited);
  for (const check of results.slice(2)) expect(check.visited).toBeGreaterThan(0);
});

test('dense atlas submits filtered, visible circles and falls back after context loss', async ({
  page,
}) => {
  await setup(page);
  const result = await page.evaluate(async () => {
    const { scene } = Reflect.get(
      window,
      'view',
    ) as typeof import('../packages/ui/src/components/atlas/view.ts');
    const { painter } = Reflect.get(
      window,
      'paint',
    ) as typeof import('../packages/ui/src/components/atlas/paint.ts');
    const { dotLayer } = Reflect.get(
      window,
      'gpu',
    ) as typeof import('../packages/ui/src/components/atlas/gpu.ts');
    const all = Uint32Array.from({ length: 64000 }, (_, i) => i);
    const ids = all.filter((i) => i % 2 === 1);
    const data = {
      width: 1100,
      height: 620,
      x: Float32Array.from(all, (i) => (i % 4 === 1 ? 40 + (i % 57) : 900)),
      y: Float32Array.from(all, (i) => 40 + (i % 41)),
      group: new Uint16Array(all.length),
      tone: Uint8Array.from(all, (i) => i % 8),
      districts: [],
      regions: [],
      landmarks: [],
    };
    data.x[1] = 20.25;
    data.y[1] = 20.5;
    data.x[2] = 25;
    data.y[2] = 20;
    data.x[3] = 2.375; // Center just outside the viewport, circle still visible.
    data.y[3] = 30;
    const model = scene(data, ids);
    const view = { w: 480, h: 340, scale: 4, zoom: 6, left: -10, top: -9 };
    const canvas = document.createElement('canvas');
    const ctx = canvas.getContext('2d', { willReadFrequently: true })!;
    const pixel = (x: number, y: number) =>
      Array.from(ctx.getImageData(Math.floor(x * 1.5), Math.floor(y * 1.5), 1, 1).data);
    const draws: number[] = [];
    const gl = WebGL2RenderingContext.prototype,
      draw = gl.drawArraysInstanced;
    gl.drawArraysInstanced = function (...args) {
      draws.push(args[3]);
      return draw.apply(this, args);
    };
    // Exercise real GLSL on software-only CI. Only the adapter identity and
    // caveat flag are overridden, never the rasterization or context-loss APIs.
    let mode: 'unsupported' | 'software' | 'shader' = 'unsupported';
    let context: WebGL2RenderingContext | undefined;
    HTMLCanvasElement.prototype.getContext = new Proxy(HTMLCanvasElement.prototype.getContext, {
      apply(target, self, args) {
        if (args[0] !== 'webgl2') return Reflect.apply(target, self, args);
        if (mode === 'unsupported') return null;
        const gl = Reflect.apply(target, self, [
          'webgl2',
          { ...args[1], failIfMajorPerformanceCaveat: false },
        ]) as WebGL2RenderingContext;
        const info = gl.getExtension('WEBGL_debug_renderer_info')!;
        const get = gl.getParameter.bind(gl);
        gl.getParameter = (name) =>
          name === info.UNMASKED_RENDERER_WEBGL
            ? mode === 'software'
              ? 'ANGLE (SwiftShader Device)'
              : 'Test adapter'
            : get(name);
        context = gl;
        return gl;
      },
    });
    let lost = false;
    function check() {
      const layer = dotLayer(() => {
        lost = true;
      });
      const paint = painter(model, layer);
      paint(canvas, view, undefined);
      const pixels = {
        center: pixel(71, 73),
        hidden: pixel(90, 71),
        edge: pixel(0, 111),
        water: pixel(3, 3),
      };
      paint.dispose();
      return { layer, pixels };
    }
    const unavailable = check();
    mode = 'software';
    const software = check();
    mode = 'shader';
    const gpu = check();
    const count = draws.length;
    const p = painter(model, gpu.layer);
    p(canvas, { ...view, w: 510, left: -20.25 }, undefined);
    const moved = pixel(60.75, 73);
    p(canvas, { ...view, w: 510, left: -18 }, undefined);
    const cached = draws.length;
    p.dispose();
    const current = context!;
    const event = new Promise<void>((resolve) =>
      current.canvas.addEventListener('webglcontextlost', () => resolve(), { once: true }),
    );
    current.getExtension('WEBGL_lose_context')!.loseContext();
    await event;
    const fallback = painter(model, gpu.layer);
    fallback(canvas, view, undefined);
    const recovered = pixel(71, 73);
    fallback.dispose();
    gpu.layer.dispose();
    return {
      draws,
      count,
      cached,
      lost,
      moved,
      recovered,
      hit: model.hit(view, 71, 73, 1),
      gpu: gpu.pixels,
      software: software.pixels,
      unavailable: unavailable.pixels,
    };
  });
  expect(result.hit).toBe(1);
  expect(result.count).toBe(1);
  expect(result.cached).toBe(2);
  expect(result.draws).toEqual([16001, 16001]);
  expect(result.lost).toBe(true);
  expect(result.software).toEqual(result.unavailable);
  expect(result.recovered).toEqual(result.software.center);
  expect(result.gpu.edge).not.toEqual(result.gpu.water);
  expect(result.gpu.hidden).toEqual(result.gpu.water);
  expect(result.gpu.center).not.toEqual(result.gpu.water);
  expect(result.moved).toEqual(result.gpu.center);
  result.gpu.center.forEach((value, i) =>
    expect(Math.abs(value - result.software.center[i]!)).toBeLessThanOrEqual(2),
  );
});
