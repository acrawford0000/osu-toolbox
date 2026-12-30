import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { recording } from '../tests/replay-recording.ts';
import { example } from './engine-tools.mjs';
import { gridStats, gridTargets, viewerBrowser } from './grid-metrics.mjs';
import { limited } from './replay-parity.mjs';
import { workDir } from './work-files.mjs';

function workload(forceSynthetic) {
  const config = join(workDir('benchmarks'), 'auto.local.json');
  if (forceSynthetic || !existsSync(config)) {
    const { beatmap } = recording();
    const circle = beatmap.objects[0];
    beatmap.objects = Array.from({ length: 4800 }, (_, i) => {
      const time = 4000 + Math.floor(i / 3);
      return { ...circle, x: 40 + ((i * 31) % 430), y: 40 + ((i * 13) % 300), time, end: time };
    });
    return { beatmap, targets: [4000] };
  }
  const bin = example('replay_check');
  try {
    const { chart, targets } = JSON.parse(limited(config, 16384));
    const input = limited(resolve(dirname(config), chart), 8 << 20);
    const result = spawnSync(bin, ['auto'], { input, maxBuffer: 96 << 20 });
    if (result.status !== 0) throw Error();
    const beatmap = JSON.parse(result.stdout);
    if (
      beatmap.mode !== 0 ||
      !beatmap.objects.length ||
      Math.max(...gridTargets(targets)) + 1500 > beatmap.objects.at(-1).end
    )
      throw Error();
    return { beatmap, targets };
  } catch {
    throw Error('Check auto.local.json, the copied standard .osu file and target windows.');
  }
}

// The linked preview misses timeline and inspector costs. Enter through the
// Toolbox search UI so the viewer generates Auto and renders the input lanes.
async function openAuto(page, beatmap) {
  await page.addInitScript((map) => {
    const song = {
      revision: '1'.repeat(32),
      title: 'Stress',
      artist: 'Test',
      mapper: 'Fixture',
      mode: 0,
      difficulty: 'Dense',
      installations: ['local'],
    };
    Object.assign(window, {
      isTauri: true,
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        unregisterCallback() {},
        async invoke(command) {
          switch (command) {
            case 'beatmap_search':
              return { total: 1, items: [song] };
            case 'viewer_beatmap':
              return map;
            case 'viewer_media':
              return new ArrayBuffer(0);
            case 'viewer_search':
              return { rows: [], next: null, unavailable: false };
            case 'viewer_installed_skins':
              return { skins: [], unavailable: 0 };
            case 'score_storage':
              return { ready: false, choices: [] };
            case 'update_startup':
              return { installed: false, version: '0.1.0' };
            case 'update_preferences':
              return { mode: 'manual', always: false, configured: false };
            case 'osu_api_status':
              return { saved: false, enabled: false, connected: false };
            case 'plugin:event|listen':
              return 1;
            case 'score_sources':
            case 'music_collections':
            case 'collection_manager':
              return [];
            case 'viewer_performance':
            case 'viewer_health_curve':
            case 'viewer_score_curve':
              throw Error('No native curves in benchmark');
            default:
              return null;
          }
        },
      },
    });
  }, beatmap);
  await page.goto('http://localhost/#replay-viewer');
  await page.getByRole('button', { name: 'Search replays', exact: true }).click();
  await page.getByRole('checkbox', { name: 'Auto only' }).check();
  await page.getByRole('button', { name: /^Watch Auto Test/ }).click();
  await page.getByText('Auto inputs', { exact: true }).waitFor();
}

export async function autoMetrics(environment, synthetic) {
  const { beatmap, targets } = workload(synthetic);
  environment.host = 'toolbox-chromium';
  environment.fixture = createHash('sha256').update(JSON.stringify(beatmap)).digest('hex');
  environment.targets = targets;
  console.log('Auto · ' + beatmap.objects.length + ' objects · Toolbox with input history');
  const { browser, open } = await viewerBrowser(environment);
  const csv = ['start_ms,trial,updates_per_s,p95_ms,worst_ms,gaps_over_33ms'],
    samples = {};
  try {
    const page = await open({ width: 1500, height: 960 });
    page.setDefaultTimeout(15000);
    await openAuto(page, beatmap);
    const seek = page.getByRole('slider', { name: 'Replay position' });
    const play = page.getByRole('button', { name: 'Play', exact: true });
    const pause = page.getByRole('button', { name: 'Pause', exact: true });
    // The canvas mounts at the browser default (300×150) before its first resize.
    const field = 'canvas[aria-label="Replay playfield"]';
    await page.waitForFunction((selector) => {
      const canvas = document.querySelector(selector);
      return canvas && canvas.width > 300 && canvas.height > 150;
    }, field);
    environment.playfield = await page.locator(field).evaluate((canvas) => {
      const ctx = canvas.getContext('2d'),
        clear = ctx.clearRect;
      ctx.clearRect = function (...args) {
        if (window.measure && args[2] === canvas.width && args[3] === canvas.height)
          window.measure.push(performance.now());
        return clear.apply(this, args);
      };
      const gl = document.createElement('canvas').getContext('webgl2'),
        info = gl?.getExtension('WEBGL_debug_renderer_info');
      return {
        width: canvas.width,
        height: canvas.height,
        adapter: info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : 'unreported',
      };
    });
    for (let trial = 1; trial <= 3; trial++)
      for (const target of targets) {
        await seek.fill(String(target - 500));
        await page.waitForTimeout(300);
        await play.click();
        const { frames, start, end } = await seek.evaluate(async (slider, target) => {
          const until = performance.now() + 5000;
          while (Number(slider.value) < target && performance.now() < until)
            await new Promise(requestAnimationFrame);
          if (Math.abs(Number(slider.value) - target) > 250)
            throw Error('Auto playback did not enter measurement window.');
          window.measure = [];
          const start = performance.now();
          await new Promise((done) => setTimeout(done, 1500));
          const end = performance.now(),
            frames = window.measure;
          window.measure = null;
          return { frames, start, end };
        }, target);
        if (await pause.isVisible()) await pause.click();
        const [width, height] = await page.locator(field).evaluate((c) => [c.width, c.height]);
        if (width !== environment.playfield.width || height !== environment.playfield.height)
          throw Error('Auto playfield resized during measurement. Repeat the benchmark.');
        const { rate, p95, worst, stalls } = gridStats(frames, start, end);
        csv.push(
          [target, trial, rate.toFixed(1), p95.toFixed(1), worst.toFixed(1), stalls].join(','),
        );
        for (const [key, value] of Object.entries({
          'updates-per-s': rate,
          'p95-ms': p95,
          'worst-ms': worst,
          'gaps-over-33ms': stalls,
        }))
          (samples['auto-' + target + '-' + key] ??= []).push(value);
      }
  } finally {
    await browser.close();
  }
  return { samples, csv: csv.join('\n') + '\n' };
}
