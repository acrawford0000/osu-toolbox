// Run only the verified preview-only release. Keep captures outside version control.
import { build } from 'vite';
import { readFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { resolve, join } from 'node:path';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { gridMetrics } from './grid-metrics.mjs';
import { autoReplay } from '../modules/replay-viewer/src/auto.ts';

const [directory, manifest, media, output, ...args] = process.argv.slice(2);
const current = directory === '--current';
// Re-run a saved build under the current workload without replacing target/
// or weakening the historic reference pin. linkedWebViews verifies both
// the digest and the preview-only startup marker before spawning it.
const paths = args.filter((arg) => arg.startsWith('--binary='));
const hashes = args.filter((arg) => arg.startsWith('--sha256='));
const flags = args.filter((arg) => !paths.includes(arg) && !hashes.includes(arg));
let saved;
if (paths.length || hashes.length) {
  const path = paths[0]?.slice('--binary='.length);
  const sha256 = hashes[0]?.slice('--sha256='.length).toLowerCase();
  if (
    !current ||
    !path ||
    paths.length !== 1 ||
    hashes.length !== 1 ||
    !/^[a-f0-9]{64}$/.test(sha256)
  )
    throw Error('A saved build requires --current, --binary=<path> and --sha256=<digest>.');
  saved = { path, sha256 };
}
const solo = flags.includes('--solo');
const unlimited = flags.includes('--unlimited');
const recovery = flags.includes('--recovery-control');
const beam = flags.includes('--beam=3')
  ? 3
  : flags.includes('--beam=2')
    ? 2
    : flags.includes('--beam=1')
      ? 1
      : current && !solo && !recovery
        ? unlimited
          ? 2
          : 1
        : 0;
const inspectLive = flags.includes('--live');
const profile = flags.includes('--profile');
const continuous = flags.includes('--continuous');
const layers = flags.includes('--layers');
const mainLayer = current && !recovery;
const artwork = flags.includes('--artwork');
const tileHeight = flags.includes('--tile-height=455') ? 455 : 540;
if (
  !output ||
  (recovery && (solo || beam || layers || flags.includes('--main-layer'))) ||
  (layers && !unlimited) ||
  (!unlimited && flags.some((flag) => flag.startsWith('--beam='))) ||
  (continuous && (!unlimited || inspectLive)) ||
  (((beam && unlimited) || inspectLive || profile) && (!unlimited || solo)) ||
  flags.filter((flag) => flag.startsWith('--beam=')).length > 1 ||
  (solo && tileHeight !== 540) ||
  new Set(flags).size !== flags.length ||
  flags.some(
    (flag) =>
      !current ||
      ![
        '--solo',
        '--recovery-control',
        '--unlimited',
        '--tile-height=455',
        '--beam=1',
        '--beam=2',
        '--beam=3',
        '--live',
        '--profile',
        '--layers',
        '--main-layer',
        '--artwork',
        '--continuous',
      ].includes(flag),
  )
)
  throw Error(
    'Use <reference directory> or --current, then <manifest> <media> <output>. Only --current accepts --solo, --recovery-control, --unlimited, --tile-height=455, --beam=1, --beam=2 or --beam=3, --live, --layers, --main-layer, --artwork, --continuous and --profile.',
  );
const read = (p) => JSON.parse(readFileSync(p, 'utf8').replace(/^\uFEFF/, ''));
const pin = current
  ? saved
  : {
      path: join(directory, 'portable', 'osu-toolbox.exe'),
      sha256: '9c9eca8e4d336b129ae2d247d614a65b92b64c5e3975ea9769dc60345914893d',
    };
const { mayday } = read(manifest);
function check(item) {
  const data = readFileSync(item.path);
  if (createHash('sha256').update(data).digest('hex') !== item.sha256.toLowerCase())
    throw Error('Fixture mismatch');
  return data;
}
const chart = check(mayday.chart);
const plays = mayday.cells.slice(0, 3).map(({ replay, skin }) => {
  check(replay);
  check(skin);
  const data = JSON.parse(
    execFileSync(
      resolve(process.env.CARGO_TARGET_DIR ?? 'target', 'release/replay-probe.exe'),
      ['--events-input', mayday.chart.path, replay.path, skin.path],
      { maxBuffer: 128 << 20, stdio: ['ignore', 'pipe', 'pipe'] },
    ),
  );
  return { beatmap: data.map, replay: data.replay };
});
const beatmap = plays[0].beatmap;
plays.push({ beatmap, replay: autoReplay(beatmap, createHash('md5').update(chart).digest('hex')) });
const skins = mayday.cells.map(({ skin }) => JSON.parse(check(skin)));
const background = 'data:image/jpeg;base64,' + check(read(media).background).toString('base64');
const bundle = await build({
  configFile: false,
  define: { __REPLAY_WASM__: String(current) },
  logLevel: 'silent',
  build: {
    write: false,
    lib: {
      entry: resolve('modules/replay-viewer/src/skin.ts'),
      name: 'fixtureLoader',
      formats: ['iife'],
    },
  },
});
const code = (Array.isArray(bundle) ? bundle[0] : bundle).output[0].code;
const environment = {
  revision: execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim(),
  skinDigests: mayday.cells.map((cell) => cell.skin.sha256),
  chartDigest: mayday.chart.sha256,
  recordingDigests: mayday.cells.slice(0, 3).map((cell) => cell.replay.sha256),
  backgroundDigest: read(media).background.sha256,
  pausedMs: 212000,
  beam,
  continuous,
  inspectLive,
  layers,
  mainLayer,
  artwork,
  observation: 'Full-canvas clear before drawing, silent linked preview',
};
mkdirSync(output);
const result = await gridMetrics(
  environment,
  false,
  true,
  {
    pin,
    recovery,
    solo,
    tileHeight,
    beam,
    continuous,
    inspectLive,
    layers,
    mainLayer,
    artwork,
    plays,
    background,
    targets: continuous ? [211100] : [212000, 226959, 230662, 239950],
    async setup(page, index) {
      await page.evaluate(code + ';globalThis.parseFixture=fixtureLoader.parseSkin;');
      await page.evaluate(
        async (files) => {
          const context = new OfflineAudioContext(2, 1, 44100);
          window.fixtureSkins = [];
          for (const dict of files) {
            const { images, animations, sounds, ...rest } = await window.parseFixture(
              dict,
              context,
            );
            const keys = new Map(Object.entries(images).map(([name, img]) => [img, name]));
            if (!keys.size || !rest.name) throw Error('Empty skin');
            window.fixtureSkins.push({
              ...rest,
              images: Object.fromEntries(
                Object.entries(images).map(([key, img]) => [key, img.src]),
              ),
              animations: Object.fromEntries(
                Object.entries(animations ?? {}).map(([key, frames]) => [
                  key,
                  frames.map((img) => keys.get(img) ?? ''),
                ]),
              ),
            });
          }
        },
        index ? skins : skins.slice(0, 1),
      );
      console.log(
        'Decoded image counts',
        await page.evaluate(() => window.fixtureSkins.map((s) => Object.keys(s.images).length)),
      );
    },
    async capture(pages, results) {
      writeFileSync(join(output, 'raw.json'), JSON.stringify(results));
      environment.matchedSizes = results.every(({ count, runs }) =>
        runs.every(
          ({ sizes }) =>
            sizes.length === count &&
            sizes.every(([w, h]) =>
              count === 4 ? w === 960 && h === tileHeight : w === 1122 && h === 631,
            ),
        ),
      );
      if (inspectLive) {
        const [main, grid] = pages;
        const records = [];
        // These seeks stay in Unlimited. Future anchors hold chart time constant
        // until the exact requested set has reached the visible canvases.
        for (const time of [...environment.targets, 238905, 212000]) {
          await Promise.all(pages.map((p) => p.evaluate((t) => window.armLive(t), time)));
          await main.evaluate((t) => window.seekLive(t), time);
          await Promise.all(
            pages.map((p) =>
              p.waitForFunction(() => window.liveCommit, undefined, { timeout: 10000 }),
            ),
          );
          const primary = await main.evaluate(() => window.captureLive());
          if (
            primary.commit.time !== time ||
            primary.commit.beam !== mainLayer ||
            primary.commit.deferred !== (mainLayer && layers) ||
            primary.tiles.length !== 1
          )
            throw Error('Wrong main renderer or time');
          const { commit, tiles } = await grid.evaluate(() => window.captureLive());
          if (
            commit.time !== time ||
            commit.beam !== !!beam ||
            commit.deferred !== (!!beam && layers) ||
            tiles.length !== 4
          )
            throw Error('Wrong live renderer or time');
          const label = records.length + '-' + time;
          writeFileSync(
            join(output, label + '-main.png'),
            Buffer.from(primary.tiles[0].split(',')[1], 'base64'),
          );
          for (const [index, tile] of tiles.entries())
            writeFileSync(
              join(output, label + '-' + index + '.png'),
              Buffer.from(tile.split(',')[1], 'base64'),
            );
          await grid.screenshot({ path: join(output, label + '-live.png') });
          records.push({ ...commit, main: primary.commit });
        }
        writeFileSync(join(output, 'live.json'), JSON.stringify(records));
        if (beam) {
          // Deliberately lose the worker-owned device only after timing and pixel capture.
          const recover = async (page, expected, name) => {
            const worker = page.workers().find((w) => w.url().includes('beam.worker'));
            if (!worker) throw Error('Missing Beam worker for recovery check');
            await worker.evaluate(() => {
              const get = GPUCanvasContext.prototype.getCurrentTexture;
              GPUCanvasContext.prototype.getCurrentTexture = function () {
                GPUCanvasContext.prototype.getCurrentTexture = get;
                this.getConfiguration().device.destroy();
                return get.call(this);
              };
            });
            await page.waitForFunction(() => window.liveCommit?.beam === false, undefined, {
              timeout: 15000,
            });
            const commit = await page.evaluate(() => window.liveCommit);
            if (
              page.workers().length !== expected ||
              commit.time !== 212000 ||
              commit.renderers.some((r) => r !== 'WebGPU')
            )
              throw Error('Failed to recover independent WebGPU workers');
            writeFileSync(join(output, name), JSON.stringify(commit));
          };
          await recover(grid, 4, 'recovery.json');
          if (mainLayer) await recover(main, 1, 'main-recovery.json');
        }
        await main.evaluate(() => window.seekForStill(212000));
        await new Promise((resolve) => setTimeout(resolve, 1000));
      }
      for (const [i, page] of pages.entries())
        await page.screenshot({ path: join(output, i ? 'grid.png' : 'main.png') });
      for (const target of environment.targets) {
        await pages[0].evaluate((time) => window.seekForStill(time), target);
        await new Promise((resolve) => setTimeout(resolve, 800));
        for (const [i, page] of pages.entries()) {
          await page.screenshot({ path: join(output, target + (i ? '-grid.png' : '-main.png')) });
        }
      }
      await pages[0].evaluate(() => window.closeStillChannel());
      if (profile) {
        const { profileGrid } = await import('./beam-profile.mjs');
        const timings = await profileGrid(pages[1], plays, tileHeight, !!beam);
        writeFileSync(join(output, 'gpu.json'), JSON.stringify(timings, null, 2));
      }
    },
  },
  unlimited,
);
writeFileSync(
  join(output, 'summary.json'),
  JSON.stringify(
    { environment, samples: result.samples, sha256: result.executableSha256 },
    null,
    2,
  ),
);
writeFileSync(join(output, 'tiles.csv'), result.csv);
console.log('Completed preview', environment.frameMode, result.executableSha256);
if (unlimited) {
  for (const scene of solo ? ['solo'] : ['solo', 'grid'])
    for (const time of environment.targets) {
      const values = (key) =>
        result.samples[scene + '-' + time + '-' + key]
          .toSorted((a, b) => a - b)
          [continuous ? 0 : 1].toFixed(2);
      console.log(
        scene,
        time,
        values('completed-per-s'),
        'completed/s',
        values('ms-per-completion'),
        'ms/completion',
        values('ms-per-distinct-time'),
        'ms/distinct time',
        values('complete-p99-ms'),
        'ms p99',
        values('displayed-per-s'),
        'displayed/s',
        values('p99-ms'),
        'ms canvas p99',
        values('canvas-over-10-pct'),
        '% canvas gaps >10 ms',
        values('raf-per-s'),
        'rAF/s',
      );
    }
}
if (!environment.matchedSizes) throw Error('Reference playfield dimensions changed. See raw.json.');
