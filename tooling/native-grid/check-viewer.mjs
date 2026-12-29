// Real Tauri origin, frontend, worker and CSP. No live osu! installation access.
import { healthInput } from '../../modules/replay-viewer/src/health.ts';
import { feedback } from './feedback.mjs';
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
const standardTime = Number(
  process.argv.find((arg) => arg.startsWith('--sample-ms='))?.split('=')[1] ?? 230662,
);
assert.ok(Number.isFinite(standardTime) && standardTime >= 0 && standardTime < 240900);
const cases = [
  { id: 'standard', ...mayday.cells[0], chart: mayday.chart, time: standardTime },
  ...modes,
];
const focus = process.argv.find((arg) => arg.startsWith('--focus='))?.slice(8);
if (focus) {
  const index = cases.findIndex((c) => c.id === focus);
  assert.ok(index >= 0, 'Unknown focus fixture');
  [cases[0], cases[index]] = [cases[index], cases[0]];
}
const override = process.argv.find((arg) => arg.startsWith('--focus-ms='))?.slice(11);
if (override !== undefined) {
  const value = Number(override);
  assert.ok(Number.isFinite(value) && value >= 0 && value < 241000);
  cases[0].time = value;
}
const sample = cases[0].time;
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
  // Preview windows only display supplied data. Exercise the same bounded
  // health command through the existing offline replay checker.
  if (process.argv.includes('--health') && recording.mode === 0) {
    const input = healthInput(map, recording);
    if (input) {
      const result = spawnSync(resolve(REPLAY_CHECK), ['health'], {
        input: JSON.stringify(input),
        maxBuffer: 32 << 20,
      });
      assert.equal(result.status, 0);
      recording.health = JSON.parse(result.stdout);
    }
  }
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
// Optional local parity evidence. Hold all backends at the same replay sample.
const capture = process.env.REPLAY_PARITY_DIR;
const inspect = process.argv.includes('--feedback');
if (inspect) assert.ok(capture, 'Set a private capture directory');
const software = process.argv.includes('--software');
const standalone = process.argv.includes('--standalone');
const mixed = process.argv.includes('--mixed') && !software;
const catchMods = process.argv.includes('--catch-mods');
const hidden = process.argv.includes('--hidden');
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
        const style = Player.prototype.viewer_style;
        Player.prototype.viewer_style = function (...args) {
          const batched = style.apply(this, args);
          window.ballStyle = { frames: args[0], batched };
          return batched;
        };
        const connect = Player.prototype.connect;
        Player.prototype.connect = async function (canvas, gl) {
          await connect.call(this, canvas, gl);
          window.activeEngine = this;
          window.gl = gl;
        };
      });
    const inputs = Array.from({ length: count }, (_, i) => load(cases[i % cases.length]));
    if (process.argv.includes('--field-mods'))
      for (const {
        play: { replay },
      } of inputs) {
        replay.mods |= 16 | 64;
        replay.rate = 1.5;
        if (replay.mode === 3) {
          replay.mods |= 1 << 30;
          replay.lazer = {
            ...replay.lazer,
            mods: [...(replay.lazer?.mods ?? []), { acronym: 'CS' }, { acronym: 'MR' }],
          };
        }
      }
    if (process.argv.includes('--spinner')) {
      assert.equal(inputs[0].play.replay.mode, 0, 'Spinner requires a standard fixture');
      const map = inputs[0].play.map;
      const template = map.objects[0];
      map.objects = [
        {
          ...template,
          kind: 'spinner',
          time: sample - 800,
          end: sample + 800,
          x: 256,
          y: 192,
          path: [],
          ticks: [],
          spans: 1,
        },
      ];
    }
    if (hidden) for (const cell of inputs) cell.play.replay.mods |= 8;
    if (catchMods) {
      const attempt = inputs.find((cell) => cell.play.replay.mode === 2)?.play.replay;
      assert.ok(attempt, 'Expected a catch replay for --catch-mods');
      attempt.mods |= 8 | 16;
    }
    // Force only the last grid slot through the unsupported-mod path.
    if (mixed) {
      if (inputs.at(-1).play.replay.mode === 2)
        [inputs[1], inputs[count - 1]] = [inputs[count - 1], inputs[1]];
      inputs.at(-1).play.replay.mods |= 1 << 21;
    }
    for (const p of [main, grid]) {
      await p.evaluate(() => {
        window.cells = [];
        window.audio = new AudioContext();
      });
      for (const [i, cell] of (p === main ? [inputs[0]] : inputs).entries()) {
        await p.evaluate(
          async ({ i, cell, sample }) => {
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
            if (i === 0)
              window.feedbackNames = new Map(
                Object.entries(visual.images).map(([name, url]) => [url, name]),
              );
            const id = String.fromCharCode(65 + i);
            window.cells.push({
              id,
              material: id,
              color: '#ffeecc',
              shift: cell.time - sample,
              source: 'main',
              flag: '',
              play: cell.play,
              skin: visual,
            });
          },
          { i, cell, sample },
        );
      }
    }
    for (const [pass, acceleration] of (software
      ? ['auto', 'canvas']
      : ['auto', 'shared-gl', 'canvas']
    ).entries()) {
      for (const p of [main, grid])
        await p.evaluate(
          ({ pass, acceleration, linked, fixed, sample }) => {
            window.desired = acceleration;
            const send = (data) => {
              if (data.type === 'tick') window.lastTick = data;
              window.channel.postMessage(data);
            };
            const clock = {
              time: sample + (fixed ? 0 : pass * 41),
              at: performance.timeOrigin + performance.now(),
              rate: 0,
              end: Math.max(sample, window.cells[0].play.replay.frames.at(-1)?.[0] ?? sample),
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
          { pass, acceleration, linked: p === grid, fixed: !!capture, sample },
        );
      await grid.waitForFunction((n) => window.tiles.filter(Boolean).length >= n, count, {
        timeout: 60000,
      });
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
        await main.waitForFunction(() => window.paints > 0, undefined, { timeout: 10000 });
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
        assert.ok(
          visible >= (p === main ? 1 : count),
          acceleration + (p === main ? ' main' : ' grid') + ' painted canvases: ' + visible,
        );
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
      if (capture) {
        await grid.screenshot({ path: resolve(capture, 'grid-' + acceleration + '.png') });
        await main.screenshot({ path: resolve(capture, 'main-' + acceleration + '.png') });
      }
      const animation = paints ? await main.evaluate(() => window.ballStyle) : undefined;
      console.log({ standalone, acceleration, expected, results, paints, label, animation });
      const wanted = Array(count).fill(expected);
      if (mixed && acceleration !== 'canvas') wanted[count - 1] = 'fallback';
      assert.deepEqual(results.filter(Boolean), wanted);
      if (!software && acceleration !== 'canvas') assert.ok(paints > 0);
      else assert.equal(paints, 0);
      if (inspect && !software && acceleration !== 'shared-gl')
        await feedback(main, capture, acceleration, sample);
      if (hidden && !software && acceleration === 'auto') {
        // Paused inspection must change the painted frame without losing the device.
        const snapshot = () =>
          main.evaluate(() => {
            const canvas = document.querySelector('canvas[data-renderer="WebGPU"]');
            if (!canvas) throw Error('Missing WebGPU playfield');
            return canvas.toDataURL();
          });
        const original = await snapshot();
        for (const showHidden of [false, true]) {
          await main.evaluate((showHidden) => {
            window.paints = 0;
            window.channel.postMessage({ ...window.lastTick, showHidden });
          }, showHidden);
          await main.waitForFunction(() => window.paints > 0, undefined, { timeout: 5000 });
          const unchanged = (await snapshot()) === original;
          assert.equal(
            unchanged,
            showHidden,
            'Paused HD toggle did not restore the original frame',
          );
        }
        console.log('Paused HD toggle changed and restored WebGPU pixels');
      }
      if (!software && acceleration === 'auto') {
        await main.evaluate(async () => {
          if (window.gl) throw Error('Main WebGPU unexpectedly unavailable');
          window.activeEngine.destroy_device();
          await new Promise((r) => setTimeout(r, 180));
          window.paints = 0;
          window.channel.postMessage({ ...window.lastTick, time: window.lastTick.time + 18 });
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
