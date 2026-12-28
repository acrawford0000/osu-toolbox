import { linkedWebViews } from '../../grid-webview2.mjs';
import { createServer } from 'node:http';
import { readFileSync } from 'node:fs';
import assert from 'node:assert/strict';
import { join } from 'node:path';

const software = process.argv.includes('--software');
if (process.env.GRID_TIMESTAMPS && (!process.env.GRID_MANIFEST || software)) {
  throw Error('Timestamp comparisons require GRID_MANIFEST and hardware WebGPU.');
}
const root = process.env.GRID_WASM_DIR || join(import.meta.dirname, 'pkg');
const files = new Map([
  ['/probe.js', ['text/javascript', readFileSync(join(import.meta.dirname, 'probe.js'))]],
  ['/web_grid_probe.js', ['text/javascript', readFileSync(join(root, 'web_grid_probe.js'))]],
  [
    '/web_grid_probe_bg.wasm',
    ['application/wasm', readFileSync(join(root, 'web_grid_probe_bg.wasm'))],
  ],
  ['/', ['text/html', '<!doctype html><body></body>']],
]);
const server = createServer((req, res) => {
  if (req.url === '/favicon.ico') {
    res.writeHead(204);
    res.end();
    return;
  }
  const asset = files.get(req.url);
  if (!asset) {
    res.writeHead(404);
    res.end();
    return;
  }
  res.writeHead(200, { 'Content-Type': asset[0] });
  res.end(asset[1]);
});
await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
const environment = {};
try {
  await linkedWebViews(
    environment,
    async ([grid]) => {
      const session = await grid.context().browser().newBrowserCDPSession();
      const { gpu } = await session.send('SystemInfo.getInfo');
      console.log(environment.browser, gpu.featureStatus);
      if (software) {
        assert.match(gpu.featureStatus.rasterization, /software/);
        assert.match(gpu.featureStatus.gpu_compositing, /software/);
      }
      grid.on('pageerror', (e) => console.error(e.message));
      grid.on('console', (m) => {
        if (m.type() === 'error') console.error(m.text().slice(0, 320));
      });
      if (process.env.GRID_MANIFEST && !software) {
        const { roster } = await import('./roster.mjs');
        for (const backend of process.env.GRID_TIMESTAMPS
          ? ['scalar', 'batch', 'batch', 'scalar']
          : ['webgpu', 'webgl2']) {
          await roster(
            grid,
            'http://127.0.0.1:' + server.address().port + '/',
            process.env.GRID_MANIFEST,
            backend,
          );
        }
      }
      if (process.env.GRID_TIMESTAMPS) return;
      const demo = readFileSync(
        new URL('../../../crates/replay-renderer/src/demo.osu', import.meta.url),
        'utf8',
      );
      // Span multiple rows of the browser segment texture.
      const tracks = [60, 140, 220, 300].map((y, index) => {
        const line = Array.from({ length: 90 }, (_, i) => 101 + i * 3 + ':' + (y + (i % 2))).join(
          '|',
        );
        return '100,' + y + ',' + (1800 + index * 10) + ',2,0,L|' + line + ',1,280';
      });
      const chart = Buffer.from(
        demo.replace('256,192,1800,2,0,L|396:192,2,140', tracks.join('\n')),
      );
      for (const backend of software ? ['auto'] : ['webgpu', 'webgl2', 'software']) {
        await grid.goto('http://127.0.0.1:' + server.address().port + '/');
        const result = await grid.evaluate(
          async ({ bytes, backend }) => {
            const { start } = await import('/probe.js');
            const player = await start(new Uint8Array(bytes), 960, 540, backend);
            const sleep = () => new Promise((r) => setTimeout(r, 180));
            await player.draw(1200);
            await sleep();
            const before = await player.draw(1600);
            const canvas = document.querySelector('canvas');
            const copy = document.createElement('canvas');
            copy.width = 960;
            copy.height = 540;
            const ctx = copy.getContext('2d');
            ctx.drawImage(canvas, 0, 0);
            const pixels = ctx.getImageData(0, 0, 960, 540).data;
            const bright = pixels.filter((v, i) => i % 4 !== 3 && v > 128).length;
            const digest = Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256', pixels)))
              .map((n) => n.toString(16).padStart(2, '0'))
              .join('');
            player.lose();
            await sleep();
            await player.draw(1800);
            await sleep();
            const after = await player.draw(2100);
            ctx.drawImage(document.querySelector('canvas'), 0, 0);
            const recovered = ctx
              .getImageData(0, 0, 960, 540)
              .data.filter((v, i) => i % 4 !== 3 && v > 128).length;
            player.close();
            return { before, after, bright, recovered, digest };
          },
          { bytes: Array.from(chart), backend },
        );
        console.log(backend, JSON.stringify(result));
        assert.equal(result.before.backend, software ? 'software' : backend);
        assert.ok(result.bright > 100 && result.recovered > 100);
        if (backend === 'webgl2') assert.equal(result.after.backend, 'software');
        if (backend === 'webgpu') assert.equal(result.after.backend, 'webgl2');
      }
    },
    { software },
  );
} finally {
  server.close();
}
