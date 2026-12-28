// Real Tauri origin, frontend, worker and CSP. No live osu! installation access.
import { linkedWebViews } from '../grid-webview2.mjs';
import { limited } from '../replay-parity.mjs';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { build } from 'vite';
import assert from 'node:assert/strict';

const { GRID_MANIFEST, GRID_MODES, REPLAY_CHECK } = process.env;
const manifest = (p) => JSON.parse(readFileSync(p, 'utf8').replace(/^\uFEFF/, ''));
const mayday = manifest(GRID_MANIFEST).mayday;
const modes = manifest(GRID_MODES).cases;
const cases = [{ id: 'standard', ...mayday.cells[0], chart: mayday.chart, time: 230662 }, ...modes];
function bytes(item, max) {
  const data = limited(item.path, max);
  assert.equal(createHash('sha256').update(data).digest('hex'), item.sha256.toLowerCase());
  return data;
}
function load(c) {
  const replay = bytes(c.replay, 64 << 20);
  const size = Buffer.alloc(4);
  size.writeUInt32LE(replay.length);
  const parsed = spawnSync(resolve(REPLAY_CHECK), ['decode'], {
    input: Buffer.concat([size, replay, bytes(c.chart, 8 << 20)]),
    maxBuffer: 96 << 20,
  });
  assert.equal(parsed.status, 0);
  const [map, recording] = JSON.parse(parsed.stdout);
  const files = JSON.parse(
    bytes(c.skin, 72 << 20)
      .toString()
      .replace(/^\uFEFF/, ''),
  );
  return { id: c.id, time: c.time, play: { map, replay: recording }, files };
}
const fixture = (
  await build({
    configFile: false,
    logLevel: 'error',
    define: { __REPLAY_WASM__: 'true' },
    build: {
      write: false,
      lib: {
        entry: resolve('tooling/native-grid/viewer-fixture.ts'),
        formats: ['iife'],
        name: 'TestSkin',
      },
    },
  })
)[0].output[0].code;
const software = process.argv.includes('--software');
const standalone = process.argv.includes('--standalone');
const mixed = process.argv.includes('--mixed') && !software;
const count = process.argv.includes('--eight') ? 8 : 4;
await linkedWebViews(
  {},
  async ([main, grid]) => {
    for (const p of [main, grid]) {
      p.on('pageerror', (e) => console.error('Page error', e.message.slice(0, 180)));
      p.on('console', (m) => {
        if (m.type() === 'error') console.error('WebView error', m.text().slice(0, 180));
      });
      await p.addInitScript(() => {
        localStorage.setItem(
          'osu-toolbox.performance.v1',
          JSON.stringify({
            enabled: true,
            metrics: ['draws'],
            corner: 'br',
            size: 13,
            interval: 500,
            color: null,
            seconds: 30,
          }),
        );
        const Base = window.Worker;
        const frames = new WeakMap();
        window.tiles = [];
        window.Worker = class extends Base {
          constructor(...args) {
            super(...args);
            this.addEventListener('message', (e) => {
              if (e.data?.stats && e.data.bitmap)
                frames.set(e.data.bitmap, [this.index, e.data.stats]);
            });
            this.index = window.tiles.length;
            window.tiles.push(null);
          }
        };
        const channel = (window.channel = new BroadcastChannel(
          'osu-toolbox.preview.' + location.hash.slice(9),
        ));
        channel.onmessage = (e) => {
          if (e.data.type === 'hello') window.ready = true;
        };
        window.paints = 0;
        const draw = CanvasRenderingContext2D.prototype.drawImage;
        CanvasRenderingContext2D.prototype.drawImage = function (source, ...rest) {
          draw.call(this, source, ...rest);
          if (frames.has(source)) {
            const [i, stats] = frames.get(source);
            if (this.canvas.isConnected && stats.preference === window.desired)
              window.tiles[i] = stats;
          }
          if (
            source instanceof OffscreenCanvas &&
            source.width === this.canvas.width &&
            source.height === this.canvas.height
          )
            window.paints++;
        };
      });
      await p.reload();
      await p.waitForFunction(() => window.ready, undefined, { timeout: 12000 });
      await p.evaluate(fixture + ';window.TestSkin=TestSkin;void 0');
    }
    // Exercise the actual controller's recovery path without adding a debug API to the viewer.
    if (!software)
      await main.evaluate(async () => {
        const { Player } = await import('/replay-wgpu/web_grid_probe.js');
        const connect = Player.prototype.connect;
        Player.prototype.connect = async function (canvas, gl) {
          await connect.call(this, canvas, gl);
          window.activeEngine = this;
          window.gl = gl;
        };
      });
    const inputs = Array.from({ length: count }, (_, i) => load(cases[i % cases.length]));
    // Force only the last grid slot through the unsupported-mod path.
    if (mixed) inputs.at(-1).play.replay.mods |= 8;
    for (const p of [main, grid]) {
      await p.evaluate(() => {
        window.cells = [];
        window.audio = new AudioContext();
      });
      for (const [i, cell] of (p === main ? [inputs[0]] : inputs).entries()) {
        await p.evaluate(
          async ({ i, cell }) => {
            if (i === 5)
              cell.play.replay = TestSkin.autoReplay(
                cell.play.map,
                cell.play.replay.hash,
                cell.play.replay,
              );
            const skin = await TestSkin.parseSkin(cell.files, window.audio);
            const { images, animations, sounds, ...rest } = skin;
            if (!skin.rendererFiles || !Object.keys(skin.rendererFiles).length)
              throw Error('Missing skin payload');
            const names = new Map(Object.entries(images).map(([key, img]) => [img, key]));
            const visual = {
              ...rest,
              images: Object.fromEntries(Object.entries(images).map(([k, v]) => [k, v.src])),
              animations: Object.fromEntries(
                Object.entries(animations ?? {}).map(([k, v]) => [
                  k,
                  v.map((img) => names.get(img)),
                ]),
              ),
            };
            const id = String.fromCharCode(65 + i);
            window.cells.push({
              id,
              material: id,
              color: '#ffeecc',
              shift: cell.time - 230662,
              source: 'main',
              flag: '',
              play: cell.play,
              skin: visual,
            });
          },
          { i, cell },
        );
      }
    }
    for (const [pass, acceleration] of (software
      ? ['auto', 'canvas']
      : ['auto', 'shared-gl', 'canvas']
    ).entries()) {
      for (const p of [main, grid])
        await p.evaluate(
          ({ pass, acceleration, linked }) => {
            window.desired = acceleration;
            const send = (data) => {
              if (data.type === 'tick') window.lastTick = data;
              window.channel.postMessage(data);
            };
            const clock = {
              time: 230662 + pass * 41,
              at: performance.timeOrigin + performance.now(),
              rate: 0,
              end: 241000,
              quality: 1,
              dim: 1,
              cursorSize: 1,
              trails: true,
              showHidden: true,
              showFlashlight: true,
              acceleration,
            };
            window.paints = 0;
            if (linked) {
              window.tiles.fill(null);
              const ids = window.cells.map((c) => c.id);
              send({
                type: 'grid',
                clock,
                setup: pass
                  ? undefined
                  : {
                      cells: window.cells,
                      order: ids,
                      options: ids.map((id) => ({ label: id, value: id })),
                      inputs: { order: 'original', layout: 'original', taiko: false, mania: false },
                    },
              });
            } else {
              if (!pass) {
                send({
                  type: 'map',
                  ...window.cells[0].play,
                  second: null,
                  issues: [],
                  background: '',
                });
                send({ type: 'skin', skin: window.cells[0].skin });
              }
              send({
                type: 'tick',
                ...clock,
                chartOffset: 0,
                secondOffset: 0,
                flag: '',
                secondFlag: '',
                comparisonView: 'overlay',
                division: 0.5,
                mods: '',
                ratio: 16 / 9,
                colors: ['#ffaacc', '#aaddff'],
                gain: 0,
              });
            }
          },
          { pass, acceleration, linked: p === grid },
        );
      await grid
        .waitForFunction((n) => window.tiles.filter(Boolean).length >= n, count, { timeout: 30000 })
        .catch(() => {});
      const results = await grid.evaluate(() => window.tiles.map((s) => s?.shared ?? s?.status));
      const expected =
        acceleration === 'canvas'
          ? 'canvas'
          : software
            ? 'fallback'
            : acceleration === 'auto'
              ? 'webgpu'
              : 'webgl2';
      if (!software && acceleration !== 'canvas')
        await main
          .waitForFunction(() => window.paints > 0, undefined, { timeout: 5000 })
          .catch(() => {});
      const paints = await main.evaluate(() => window.paints);
      for (const p of [main, grid]) {
        const visible = await p.evaluate(
          () =>
            Array.from(document.querySelectorAll('canvas')).filter((c) => {
              if (!c.clientWidth || !c.width || !c.height) return false;
              const ctx = c.getContext('2d');
              if (!ctx) return false;
              const data = ctx.getImageData(0, 0, c.width, c.height).data;
              const colors = new Set();
              for (let k = 0; k < data.length; k += 64) if (data[k + 3] > 0) colors.add(data[k]);
              return colors.size > 8;
            }).length,
        );
        assert.ok(visible >= (p === main ? 1 : count), 'Not enough painted canvases: ' + visible);
      }
      const label =
        expected === 'webgpu' ? 'WebGPU' : expected === 'webgl2' ? 'WebGL 2' : 'Canvas 2D';
      for (const p of [main, grid])
        await p.waitForFunction(
          (text) =>
            document
              .querySelector('[aria-label="Performance overlay"]')
              ?.textContent.includes(text),
          'Renderer · ' +
            label +
            (p === grid
              ? mixed && acceleration !== 'canvas'
                ? ' ×' + (count - 1) + ' + Canvas 2D'
                : ' ×' + count
              : ''),
          { timeout: 5500 },
        );
      console.log({ standalone, acceleration, expected, results, paints, label });
      const wanted = Array(count).fill(expected);
      if (mixed && acceleration !== 'canvas') wanted[count - 1] = 'fallback';
      assert.deepEqual(results.filter(Boolean), wanted);
      if (!software && acceleration !== 'canvas') assert.ok(paints > 0);
      else assert.equal(paints, 0);
      if (!software && acceleration === 'auto') {
        await main.evaluate(async () => {
          if (window.gl) throw Error('Main WebGPU unexpectedly unavailable');
          window.activeEngine.destroy_device();
          await new Promise((r) => setTimeout(r, 180));
          window.paints = 0;
          window.channel.postMessage({ ...window.lastTick, time: 230680 });
        });
        await main.waitForFunction(() => window.gl && window.paints > 0, undefined, {
          timeout: 8000,
        });
        await main.waitForFunction(
          () =>
            document
              .querySelector('[aria-label="Performance overlay"]')
              ?.textContent.includes('Renderer · WebGL 2'),
          undefined,
          { timeout: 4000 },
        );
        console.log('Main WebGPU loss recovered on WebGL2 at paused seek');
      }
    }
  },
  { software, standalone },
);
