import { test, type Page, type Locator } from '@playwright/test';

export function atlasMetrics(name: string, open: (page: Page) => Promise<Locator>) {
  if (!process.env.ATLAS_METRICS) return;

  const benchmark = test.extend({
    channel: 'chromium',
    deviceScaleFactor: 1.5,
    launchOptions: {
      args: process.platform === 'win32' ? ['--enable-gpu', '--use-angle=d3d11'] : ['--enable-gpu'],
    },
  });
  benchmark(name + ' atlas metrics', async ({ page }) => {
    await instrumentAtlas(page);
    const plot = await open(page);
    await measureAtlas(page, plot);
  });
}

// Diagnostic only. Measure real callback entry times (including late delivery),
// plus the RAF that paints the accessible canvas. No synchronous GPU readback.
async function instrumentAtlas(page: Page) {
  await page.addInitScript(() => {
    const samples = {
      draws: [] as number[],
      instances: [] as number[],
      uploads: [] as number[],
      bytes: 0,
      adapter: '',
      surface: 0,
    };
    Object.assign(window, { atlasSamples: samples });
    let serial = 0;
    const ctx = CanvasRenderingContext2D.prototype;
    const fill = ctx.fillRect;
    ctx.fillRect = function (...args) {
      if (this.canvas.matches('canvas[aria-label]')) serial++;
      return fill.apply(this, args);
    };
    const raf = requestAnimationFrame.bind(window);
    window.requestAnimationFrame = (fn) =>
      raf((t) => {
        const before = serial,
          start = performance.now();
        fn(t);
        if (serial !== before) samples.draws.push(performance.now() - start);
      });
    const gl = WebGL2RenderingContext.prototype;
    const draw = gl.drawArraysInstanced;
    gl.drawArraysInstanced = function (...args) {
      if (!samples.adapter) {
        const info = this.getExtension('WEBGL_debug_renderer_info');
        samples.adapter = info ? this.getParameter(info.UNMASKED_RENDERER_WEBGL) : 'unknown';
        Object.assign(window, { atlasGL: this });
      }
      samples.surface = Math.max(
        samples.surface,
        this.drawingBufferWidth * this.drawingBufferHeight * 4,
      );
      samples.instances.push(args[3]);
      return draw.apply(this, args);
    };
    const upload = gl.bufferData;
    gl.bufferData = new Proxy(upload, {
      apply(target, context, args) {
        const start = performance.now();
        Reflect.apply(target, context, args);
        samples.uploads.push(performance.now() - start);
        samples.bytes += typeof args[1] === 'number' ? args[1] : (args[1]?.byteLength ?? 0);
      },
    });
  });
}
async function measureAtlas(page: Page, plot: Locator) {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await plot.waitFor();
  await page.waitForTimeout(500);
  const box = (await plot.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  const capture = async (stage: string) => {
    if (process.env.ATLAS_CAPTURE)
      await plot.screenshot({
        path:
          process.env.ATLAS_CAPTURE +
          '/' +
          (await plot.getAttribute('aria-label')) +
          '-' +
          stage +
          '.png',
      });
  };
  const measure = async (action: 'overview' | 'zoom' | 'pan') => {
    if (action === 'pan') await page.mouse.down();
    const result = await plot.evaluate(async (canvas: HTMLCanvasElement, action) => {
      const s = Reflect.get(window, 'atlasSamples');
      const gaps: number[] = [];
      const frame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
      const { x, y, width, height } = canvas.getBoundingClientRect();
      const clientX = x + width / 2,
        clientY = y + height / 2;
      await frame();
      let last = performance.now();
      for (let i = 1; i <= (action === 'pan' ? 48 : action === 'zoom' ? 20 : 0) + 2; i++) {
        if (action === 'pan' && i <= 48)
          canvas.dispatchEvent(
            new PointerEvent('pointermove', {
              pointerId: 1,
              buttons: 1,
              clientX: clientX + i * 6,
              clientY: clientY + i * 2,
              bubbles: true,
            }),
          );
        if (action === 'zoom' && i <= 20)
          canvas.dispatchEvent(
            new WheelEvent('wheel', {
              clientX,
              clientY,
              deltaY: -500 * Math.log(1.5) * (i % 4 < 2 ? 1 : -1),
              bubbles: true,
              cancelable: true,
            }),
          );
        await Promise.resolve();
        await Promise.resolve();
        await frame();
        const now = performance.now();
        gaps.push(now - last);
        last = now;
      }
      const out = { ...s, gaps, width, height, dpr: devicePixelRatio };
      s.draws = [];
      s.instances = [];
      s.uploads = [];
      s.bytes = 0;
      return out;
    }, action);
    if (action === 'pan') await page.mouse.up();
    if (
      (action === 'pan' && result.draws.length < 48) ||
      (action === 'zoom' && result.draws.length < 20)
    )
      throw Error('Missing draws ' + result.draws.length);
    console.log('ATLAS ' + JSON.stringify({ action, ...result }));
  };
  await measure('overview');
  await capture('overview');
  await measure('pan');
  await plot.press('Home');
  await page.waitForTimeout(250);
  await page.mouse.wheel(0, -500 * Math.log(2.25));
  await page.waitForTimeout(250);
  await page.evaluate(() => {
    const s = Reflect.get(window, 'atlasSamples');
    s.draws = [];
    s.instances = [];
    s.uploads = [];
    s.bytes = 0;
  });
  await measure('zoom');
  await page.waitForTimeout(250);
  await measure('pan');
  await capture('detail');
  // Check recovery while the camera is idle, before sending another input.
  if (
    await page.evaluate(() => {
      const gl = Reflect.get(window, 'atlasGL') as WebGL2RenderingContext | undefined;
      if (!gl) return false;
      gl.getExtension('WEBGL_lose_context')!.loseContext();
      return true;
    })
  ) {
    await page.waitForFunction(() => Reflect.get(window, 'atlasSamples').draws.length > 0);
    await plot.press('Home');
    await plot.press('ArrowRight');
    await page.waitForTimeout(250);
    if (await page.evaluate(() => Reflect.get(window, 'atlasSamples').instances.length))
      throw Error('GL reused after loss');
  }
}
