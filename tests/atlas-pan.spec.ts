import { expect, test } from '@playwright/test';
import { build } from 'vite';

test.use({ deviceScaleFactor: 1.5 });

test('panning reuses detail across small moves and fills exposed edges without stale pixels', async ({
  page,
}) => {
  for (const file of ['view', 'paint']) {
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
