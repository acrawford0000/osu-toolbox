import { chromium } from '@playwright/test';
import { createHash } from 'node:crypto';
import { existsSync } from 'node:fs';
import { dirname, resolve, join } from 'node:path';
import { build } from 'vite';
import { recording } from '../tests/replay-recording.ts';
import { example } from './engine-tools.mjs';
import { limited, pair } from './replay-parity.mjs';
import { workDir } from './work-files.mjs';

// No data files needed on a fresh checkout. Exercise the layer-count limit
// with a fan of simultaneous, distinct slider paths in the synthetic replay.
function synthetic() {
  const play = recording();
  const track = play.beatmap.objects.find((o) => o.kind === 'slider');
  for (let i = 0; i < 67; i++) {
    const a = (i * 2 * Math.PI) / 67;
    play.beatmap.objects.push({
      ...track,
      time: 84300 + i * 4,
      end: 85200 + i * 4,
      x: 256,
      y: 192,
      spans: 1,
      path: [
        [256, 192],
        [256 + 130 * Math.cos(a), 192 + 130 * Math.sin(a)],
      ],
    });
  }
  play.beatmap.objects.sort((a, b) => a.time - b.time);
  return play;
}

export function gridTargets(times) {
  if (
    !Array.isArray(times) ||
    !times.length ||
    times.length > 8 ||
    new Set(times).size !== times.length ||
    !times.every((t) => Number.isSafeInteger(t) && t >= 1600 && t <= 86400000)
  )
    throw Error(
      'Provide 1–8 distinct target times in milliseconds, at least 1600 ms into playback.',
    );
  return times;
}

function workload(forceSynthetic) {
  const config = join(workDir('benchmarks'), 'grid.local.json');
  if (forceSynthetic || !existsSync(config)) {
    console.log('Synthetic grid · solo + four workers');
    return { plays: [synthetic()], targets: [84480] };
  }
  try {
    const { manifest, targets } = JSON.parse(limited(config, 16384));
    const path = resolve(dirname(config), manifest);
    const entries = JSON.parse(limited(path, 1 << 20));
    if (!Array.isArray(entries) || !entries.length || entries.length > 4) throw Error();
    const bin = example('replay_check');
    const plays = entries.map((entry) => pair(bin, dirname(path), entry));
    const last = Math.max(...gridTargets(targets));
    if (
      plays.some(
        ({ beatmap, replay }) =>
          !replay.frames.length ||
          !beatmap.objects.length ||
          last > Math.max(replay.frames.at(-1)[0], beatmap.objects.at(-1).end),
      )
    )
      throw Error();
    console.log('Local grid · ' + plays.length + ' recording(s) · solo + four workers');
    return { plays, targets };
  } catch {
    throw Error(
      'Check grid.local.json, its target times and the 1–4 local chart/replay pairs in its manifest.',
    );
  }
}

export function gridStats(frameTimes, start, end) {
  if (frameTimes.length < 2) throw Error('Tile stopped updating during playback.');
  // Include the edges so even a pause that spans the end of the window counts.
  const gaps = frameTimes.map((t, i) => t - (frameTimes[i - 1] ?? start));
  gaps.push(end - frameTimes.at(-1));
  gaps.sort((a, b) => a - b);
  return {
    rate: (1000 * frameTimes.length) / (end - start),
    p95: gaps[Math.ceil(gaps.length * 0.95) - 1],
    worst: gaps.at(-1),
    stalls: gaps.filter((g) => g > 33).length,
  };
}

// Run inside the actual linked preview. Only the clock, replay data and
// small synthetic legacy skin come from the harness. No audio or user profile.
async function playback({ plays, targets, count }) {
  const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const channel = new BroadcastChannel('osu-toolbox.preview.' + location.hash.slice(9));
  const c = document.createElement('canvas');
  c.width = c.height = 128;
  const g = c.getContext('2d');
  g.arc(64, 64, 61, 0, Math.PI * 2);
  g.fillStyle = 'white';
  g.fill();
  const skin = {
    name: 'benchmark',
    flat: false,
    colors: ['#e88bb1', '#e7bf77'],
    images: { hitcircle: c.toDataURL() },
    animations: {},
    legacy: { sliderTrack: '#222233', sliderBorder: '#eeeeee' },
  };
  const cells = Array.from('ABCD', (id, i) => {
    const { beatmap, replay } = plays[i % plays.length];
    return {
      id,
      color: '#aaffcc',
      shift: 0,
      flag: '',
      source: 'main',
      material: 'one',
      skin: i ? undefined : skin,
      play: structuredClone({ map: beatmap, replay }),
    };
  });
  const setup = {
    cells,
    order: ['A', 'B', 'C', 'D'],
    options: cells.map(({ id }) => ({ value: id, label: id })),
    inputs: { order: 'original', layout: 'original', taiko: false, mania: false },
  };
  function tick(time, rate, first = false) {
    const clock = {
      time,
      rate,
      at: performance.now() + performance.timeOrigin,
      end: Math.max(...targets) + 3000,
      quality: 1,
      trails: true,
      cursorSize: 1,
      showHidden: true,
      showFlashlight: true,
      acceleration: 'auto',
      dim: 0.5,
    };
    if (count === 4) channel.postMessage({ type: 'grid', clock, setup: first ? setup : undefined });
    else {
      if (first) {
        channel.postMessage({
          type: 'map',
          ...cells[0].play,
          second: null,
          issues: [],
          background: '',
        });
        channel.postMessage({ type: 'skin', skin });
      }
      channel.postMessage({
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
        colors: ['#aaffcc', '#f7aaff'],
        gain: 0,
      });
    }
  }
  document.documentElement.setAttribute('data-window-fullscreen', '');
  const rest = Math.max(0, Math.min(...targets) - 4000);
  tick(rest, 0, true);
  await delay(1400);
  const nodes = [...document.querySelectorAll('canvas')].filter((c) => c.width >= 700);
  if (nodes.length !== count) throw Error('Unexpected preview canvas count.');
  let frames;
  const proto = CanvasRenderingContext2D.prototype,
    clear = proto.clearRect;
  proto.clearRect = function (...args) {
    const i = nodes.indexOf(this.canvas);
    if (frames && i >= 0 && args[2] === this.canvas.width && args[3] === this.canvas.height)
      frames[i].push(performance.now());
    return clear.apply(this, args);
  };
  const runs = [];
  for (let trial = 1; trial <= 3; trial++)
    for (const target of targets) {
      tick(target - 1600, 1);
      await delay(500);
      frames = nodes.map(() => []);
      const start = performance.now();
      await delay(1940);
      runs.push({ trial, target, start, end: performance.now(), frames });
      frames = undefined;
      tick(rest, 0);
      await delay(440);
    }
  channel.close();
  const gl = c.cloneNode().getContext('webgl2');
  const info = gl?.getExtension('WEBGL_debug_renderer_info');
  return {
    runs,
    sizes: nodes.map((c) => [c.width, c.height]),
    adapter: info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : 'unreported',
  };
}

export async function viewerBrowser(environment) {
  const built = await build({
    root: resolve('apps/desktop/replay-viewer'),
    logLevel: 'error',
    build: { write: false },
  });
  const assets = new Map(
    [built].flat().flatMap((b) => b.output.map((o) => ['/' + o.fileName, o.code ?? o.source])),
  );
  const browser = await chromium.launch({
    channel: 'chromium',
    args: ['--enable-gpu', '--disable-background-timer-throttling'],
  });
  environment.browser = browser.version();
  async function open(viewport) {
    const page = await browser.newPage({ viewport, serviceWorkers: 'block' });
    await page.route('**/*', (route) => {
      const url = new URL(route.request().url());
      const body = assets.get(url.pathname === '/' ? '/index.html' : url.pathname);
      if (url.origin !== 'http://localhost' || body == null) return route.abort();
      const contentType = url.pathname.endsWith('.js')
        ? 'text/javascript'
        : url.pathname.endsWith('.css')
          ? 'text/css'
          : url.pathname === '/'
            ? 'text/html'
            : 'application/octet-stream';
      return route.fulfill({
        body: typeof body === 'string' ? body : Buffer.from(body),
        contentType,
      });
    });
    return page;
  }
  return { browser, open };
}

export async function gridMetrics(environment, forceSynthetic) {
  const { plays, targets } = workload(forceSynthetic);
  environment.fixture = createHash('sha256').update(JSON.stringify(plays)).digest('hex');
  environment.targets = targets;
  const { browser, open } = await viewerBrowser(environment);
  const samples = {},
    csv = ['tiles,target_ms,trial,tile,width,height,updates_per_s,p95_ms,worst_ms,gaps_over_33ms'];
  try {
    for (const count of [1, 4]) {
      const scene = count === 1 ? 'solo' : 'grid';
      const page = await open(
        count === 1 ? { width: 1124, height: 632 } : { width: 1920, height: 1080 },
      );
      await page.addInitScript(() => {
        localStorage.setItem('replay.grid.inputs.dock', '"float"');
        const channel = new BroadcastChannel('osu-toolbox.preview.' + location.hash.slice(9));
        channel.onmessage = ({ data }) => {
          if (data.type === 'hello') {
            window.previewReady = true;
            channel.close();
          }
        };
      });
      await page.goto('http://localhost/#preview-1-11111111-1111-1111-1111-111111111111');
      await page.waitForFunction(() => window.previewReady);
      const { runs, sizes, adapter } = await page.evaluate(playback, { plays, targets, count });
      const workers = page.workers().length;
      if (count === 4 && workers !== 4)
        throw Error('Grid did not retain four independent workers.');
      environment[scene] = { sizes, workers, adapter };
      for (const { trial, target, start, end, frames } of runs) {
        const stats = frames.map((f, i) => {
          const row = gridStats(f, start, end);
          csv.push(
            [
              count,
              target,
              trial,
              i + 1,
              ...sizes[i],
              row.rate.toFixed(1),
              row.p95.toFixed(1),
              row.worst.toFixed(1),
              row.stalls,
            ].join(','),
          );
          return row;
        });
        for (const [name, metric, reduce] of [
          ['updates-per-s', 'rate', Math.min],
          ['p95-ms', 'p95', Math.max],
          ['worst-ms', 'worst', Math.max],
          ['gaps-over-33ms', 'stalls', Math.max],
        ])
          (samples[scene + '-' + target + '-' + name] ??= []).push(
            reduce(...stats.map((row) => row[metric])),
          );
      }
      await page.close();
    }
  } finally {
    await browser.close();
  }
  return { samples, csv: csv.join('\n') + '\n' };
}
