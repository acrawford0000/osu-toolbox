import { chromium } from '@playwright/test';
import { build } from 'vite';

// Bundle production modules in memory, without a user profile or game files.
async function bundle(entry, name) {
  const built = await build({
    configFile: false,
    logLevel: 'error',
    build: { write: false, lib: { entry, name, formats: ['iife'] } },
  });
  return (Array.isArray(built) ? built[0] : built).output[0].code;
}

export async function browserMetrics(suite, count, environment) {
  const entries =
    suite === 'atlas'
      ? {
          AtlasView: 'packages/ui/src/components/atlas/view.ts',
          AtlasPaint: 'packages/ui/src/components/atlas/paint.ts',
        }
      : suite === 'skins'
        ? { Skin: 'modules/replay-viewer/src/skin.ts' }
        : { Render: 'modules/replay-viewer/src/paint.ts', Fixture: 'tests/replay-recording.ts' };
  const scripts = await Promise.all(
    Object.entries(entries).map(([name, entry]) => bundle(entry, name)),
  );
  const browser = await chromium.launch({ headless: true });
  try {
    Object.assign(environment, {
      browser: browser.version(),
      pages: count,
      width: 960,
      height: 540,
    });
    const pages = await Promise.all(
      Array.from({ length: count }, async () => {
        const page = await browser.newPage({
          viewport: { width: 960, height: 540 },
          serviceWorkers: 'block',
        });
        await page.route('**/*', (r) => r.abort());
        for (const content of scripts) await page.addScriptTag({ content });
        await page.addStyleTag({ path: 'packages/ui/src/tokens.css' });
        const session = await page.context().newCDPSession(page);
        await session.send('Performance.enable');
        const metrics = async () =>
          Object.fromEntries(
            (await session.send('Performance.getMetrics')).metrics.map((m) => [m.name, m.value]),
          );
        const adapter = await page.evaluate(() => {
          const gl = document.createElement('canvas').getContext('webgl2');
          const info = gl?.getExtension('WEBGL_debug_renderer_info');
          return info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : 'unreported';
        });
        return { page, session, metrics, adapter };
      }),
    );
    environment.adapter = pages[0].adapter;
    const samples = {};
    function add(key, value) {
      (samples[key] ??= []).push(value);
    }
    await Promise.all(
      pages.map(async ({ page, session, metrics }) => {
        const gc = () => session.send('HeapProfiler.collectGarbage');
        await gc();
        const before = await metrics();
        const results = await page.evaluate(async (suite) => {
          const canvas = document.body.appendChild(document.createElement('canvas'));
          canvas.width = 960;
          canvas.height = 540;
          if (suite === 'skins') {
            const audio = new AudioContext({ sampleRate: 48000 });
            const files = { 'skin.ini': btoa('[General]\nName: Benchmark') };
            canvas.width = canvas.height = 128;
            const ctx = canvas.getContext('2d');
            for (let i = 0; i < 24; i++) {
              ctx.fillStyle = 'hsl(' + i * 15 + ' 70% 50%)';
              ctx.fillRect(0, 0, 128, 128);
              files['cursor-' + i + '.png'] = canvas.toDataURL().split(',')[1];
            }
            const cold = [],
              cached = [];
            for (let i = 0; i < 5; i++) {
              const start = performance.now();
              const skin = await window.Skin.parseSkin(files, audio);
              const middle = performance.now();
              await window.Skin.parseSkin(
                { ...files, 'skin.ini': btoa('[General]\nName: Updated') },
                audio,
                { files, skin },
              );
              cold.push(middle - start);
              cached.push(performance.now() - middle);
            }
            await audio.close();
            canvas.remove();
            return { 'skin-load-ms': cold, 'skin-reuse-ms': cached };
          }
          let draw, dispose;
          if (suite === 'atlas') {
            const ids = Uint32Array.from({ length: 65536 }, (_, i) => i);
            const model = window.AtlasView.scene(
              {
                width: 1280,
                height: 1280,
                x: Float32Array.from(ids, (i) => (i % 256) * 5 + 2),
                y: Float32Array.from(ids, (i) => Math.floor(i / 256) * 5 + 2),
                group: new Uint16Array(ids.length),
                tone: Uint8Array.from(ids, (i) => i % 8),
                districts: [],
                landmarks: [],
                regions: [
                  {
                    label: 'Synthetic',
                    mode: 'Sample',
                    x: 400,
                    y: 300,
                    count: ids.length,
                    width: 1280,
                    height: 1280,
                  },
                ],
              },
              ids,
            );
            const paint = window.AtlasPaint.painter(model);
            draw = (i) =>
              paint(canvas, { left: i * 2, top: i, w: 960, h: 540, scale: 2, zoom: 6 }, undefined);
            dispose = () => paint.dispose();
          } else {
            const { beatmap: map, replay } = window.Fixture.recording();
            const ctx = canvas.getContext('2d');
            const scene = {
              map,
              replay,
              time: 0,
              second: null,
              skin: {
                name: 'Synthetic',
                flat: false,
                colors: ['#64cde9', '#f588bc'],
                images: {},
                sounds: {},
              },
              colors: ['#64cde9', '#f588bc'],
              trails: true,
              showHidden: false,
              showFlashlight: false,
              cursorSize: 1,
            };
            draw = (i) => {
              scene.time = 36000 + i * 16;
              window.Render.paint(ctx, scene);
            };
          }
          const intervals = [],
            draws = [];
          let previous;
          for (let i = 0; i < 140; i++) {
            const now = await new Promise((resolve) => requestAnimationFrame(resolve));
            const start = performance.now();
            draw(i);
            if (i >= 20) {
              intervals.push(now - previous);
              draws.push(performance.now() - start);
            }
            previous = now;
          }
          dispose?.();
          canvas.remove();
          const sorted = intervals.slice().sort((a, b) => a - b);
          return {
            'rAF-fps': [(1000 * intervals.length) / intervals.reduce((a, b) => a + b)],
            'frame-p95-ms': [sorted[Math.ceil(sorted.length * 0.95) - 1]],
            'draw-submit-ms': draws,
          };
        }, suite);
        for (const [name, times] of Object.entries(results))
          for (const time of times) add(name, time);
        const end = await metrics();
        await gc();
        const after = await metrics();
        add('page-task-ms', (end.TaskDuration - before.TaskDuration) * 1000);
        add('JS-heap-before-MiB', before.JSHeapUsedSize / 2 ** 20);
        add('JS-heap-retained-delta-MiB', (after.JSHeapUsedSize - before.JSHeapUsedSize) / 2 ** 20);
      }),
    );
    return samples;
  } finally {
    await browser.close();
  }
}
