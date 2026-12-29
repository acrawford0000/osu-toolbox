import { chromium } from '@playwright/test';
import { createHash } from 'node:crypto';
import { existsSync } from 'node:fs';
import { dirname, resolve, join } from 'node:path';
import { build } from 'vite';
import { recording } from '../tests/replay-recording.ts';
import { example } from './engine-tools.mjs';
import { limited, pair } from './replay-parity.mjs';
import { workDir } from './work-files.mjs';
import { linkedWebViews } from './grid-webview2.mjs';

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
    console.log('Synthetic grid · solo + four tiles');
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
    console.log('Local grid · ' + plays.length + ' recording(s) · solo + four tiles');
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
    p99: gaps[Math.ceil(gaps.length * 0.99) - 1],
    p95: gaps[Math.ceil(gaps.length * 0.95) - 1],
    worst: gaps.at(-1),
    // Only complete intervals have two known canvas commits. Count stalls
    // separately with both clipped window edges included.
    over10Pct:
      (100 * frameTimes.slice(1).filter((t, i) => t - frameTimes[i] > 10).length) /
      (frameTimes.length - 1),
    stalls: gaps.filter((g) => g > 33).length,
  };
}

// One event is a complete synchronized sample, even in a four-worker grid.
// Display commits and browser callbacks have independent clocks.
export function unlimitedStats(run, count) {
  const { start, end, completed, times, counters } = run;
  if (
    !counters ||
    completed.length < 2 ||
    counters.completed !== completed.length ||
    counters.tiles !== completed.length * count ||
    times.length !== completed.length ||
    !times.every((t, i) => Number.isFinite(t) && (!i || t >= times[i - 1])) ||
    times.at(-1) === times[0] ||
    !completed.every((t, i) => t >= start && t <= end && (!i || t >= completed[i - 1])) ||
    !Number.isSafeInteger(counters.dropped) ||
    counters.dropped < 0 ||
    !Number.isSafeInteger(counters.displayed) ||
    counters.displayed < 1
  )
    throw Error(
      'Missing or inconsistent Unlimited FPS results. Check the preview build and renderer.',
    );
  const ages = run.ages?.toSorted((a, b) => a - b);
  if (!ages || ages.length !== completed.length || ages.some((v) => !Number.isFinite(v) || v < -1))
    throw Error('Missing or inconsistent sample ages.');
  const result = gridStats(completed, start, end);

  const hz = 1000 / (end - start);
  const distinct = new Set(times).size;
  // Use the first longest gap, including the leading and trailing edges.
  const index = completed.findIndex((t, i) => t - (completed[i - 1] ?? start) === result.worst);
  const gapEnd = completed[index] ?? end;
  const gapStart = index === -1 ? completed.at(-1) : (completed[index - 1] ?? start);
  // Reciprocal throughput uses the whole window, including the edges.
  // Sample age can span several intervals when submissions overlap.
  return {
    'completed-per-s': result.rate,
    'distinct-times-per-s': distinct * hz,
    'ms-per-completion': (end - start) / completed.length,
    'ms-per-distinct-time': (end - start) / distinct,
    'age-p50-ms': ages[Math.ceil(ages.length * 0.5) - 1],
    'age-p95-ms': ages[Math.ceil(ages.length * 0.95) - 1],
    'complete-p95-ms': result.p95,
    'complete-p99-ms': result.p99,
    'complete-worst-ms': result.worst,
    'raf-during-worst-gap': run.callbacks.filter((t) => t > gapStart && t < gapEnd).length,
    'displayed-per-s': counters.displayed * hz,
    dropped: counters.dropped,
    'over-360-budget': completed.slice(1).filter((t, i) => t - completed[i] > 1000 / 360).length,
    'over-480-budget': completed.slice(1).filter((t, i) => t - completed[i] > 1000 / 480).length,
  };
}

// Run inside the actual linked preview. Only the clock, replay data and
// small synthetic legacy skin come from the harness. No audio or user profile.
async function playback({
  plays,
  targets,
  count,
  session,
  background,
  unlimited,
  inspectLive,
  traceBeam,
  continuous,
  artwork,
}) {
  // PreviewGrid intentionally accepts only page-local object URLs. Keep the
  // original data-URL workload selectable for historical comparisons.
  if (artwork && count === 4) {
    const bytes = Uint8Array.fromBase64(background.split(',')[1]);
    const image = new Image();
    background = URL.createObjectURL(new Blob([bytes], { type: 'image/jpeg' }));
    image.src = background;
    await image.decode();
  }
  const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const channel = new BroadcastChannel('osu-toolbox.preview.' + location.hash.slice(9));
  const remote = session && count === 1 && new BroadcastChannel('osu-toolbox.preview.1-' + session);
  const c = document.createElement('canvas');
  c.width = c.height = 128;
  const g = c.getContext('2d');
  g.arc(64, 64, 61, 0, Math.PI * 2);
  g.fillStyle = 'white';
  g.fill();
  const skin = window.fixtureSkins?.[0] ?? {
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
      material: window.fixtureSkins ? id : 'one',
      background,
      skin: window.fixtureSkins?.[i] ?? (i ? undefined : skin),
      play: structuredClone({ map: beatmap, replay }),
    };
  });
  const setup = {
    cells,
    order: ['A', 'B', 'C', 'D'],
    options: cells.map(({ id }) => ({ value: id, label: id })),
    inputs: { order: 'original', layout: 'original', taiko: false, mania: false },
  };
  let anchor;
  function tick(time, rate, first = false, lead = 0) {
    const clock = {
      time,
      rate,
      at: performance.now() + performance.timeOrigin + lead,
      end: Math.max(...targets) + (continuous ? 34000 : 3000),
      quality: 1,
      trails: true,
      cursorSize: 1,
      showHidden: true,
      showFlashlight: true,
      acceleration: 'auto',
      ...(unlimited ? { unlimited: true } : {}),
      dim: 0.5,
    };
    anchor = clock;
    if (count === 4) channel.postMessage({ type: 'grid', clock, setup: first ? setup : undefined });
    else {
      if (remote && !first) remote.postMessage({ type: 'grid', clock });
      if (first) {
        channel.postMessage({
          type: 'map',
          ...cells[0].play,
          second: null,
          issues: [],
          background: background ?? '',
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
  const rest = background ? targets[0] : Math.max(0, Math.min(...targets) - 4000);
  tick(rest, 0, true);
  await delay(background && window.fixtureSkins?.[0]?.rendererFiles ? 3800 : 1400);
  const nodes = [...document.querySelectorAll('canvas')].filter((c) => c.width >= 700);
  if (nodes.length !== count) throw Error('Unexpected preview canvas count.');
  if (
    artwork &&
    count === 4 &&
    nodes.some((node) => {
      const cell = node.closest('.cell');
      return !cell || !getComputedStyle(cell).backgroundImage.includes(background);
    })
  )
    throw Error('Grid artwork missing');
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
  let hidden = document.hidden;
  if (session)
    document.addEventListener('visibilitychange', () => {
      hidden ||= document.hidden;
    });
  async function play(target) {
    if (session && count === 4) {
      const clockReceived = new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(Error('Missing linked grid clock.')), 5000);
        channel.onmessage = ({ data }) => {
          if (data.type !== 'grid' || !data.clock.rate) return;
          anchor = data.clock;
          clearTimeout(timer);
          channel.onmessage = null;
          resolve();
        };
      });
      await window.gridReady();
      await clockReceived;
    } else {
      if (session) await window.gridReady();
      tick(target - 1600, 1);
    }
  }
  // The live worker starts on play and retires on pause.
  // Warm once, then seek both live windows together for each timed sample.
  if (unlimited || traceBeam) {
    await play(targets[0]);
    const deadline = performance.now() + 10000;
    while (!(window.__replayFrames?.completed >= 4 && window.__replayFrames.displayed > 0)) {
      if (performance.now() > deadline)
        throw Error('Replay sampling did not start. Check the linked preview build.');
      await delay(30);
    }
  }
  let workers;
  const trials = continuous ? 1 : 3;
  for (let trial = 1; trial <= trials; trial++)
    for (const target of targets) {
      await play(target);
      await delay(500);
      const metrics = (unlimited || traceBeam) && window.__replayFrames;

      const completed = [],
        times = [],
        ages = [],
        callbacks = [];
      let frameId;
      const counters = {};
      const previous = metrics?.oncomplete;
      const commits = [];
      const oldPresent = metrics?.onpresent;
      if (metrics)
        metrics.onpresent = (at, time, beam, deferred, depth) => {
          commits.push([
            at,
            time,
            at + performance.timeOrigin - anchor.at - (time - anchor.time) / anchor.rate,
            beam,
            deferred,
            depth,
          ]);
        };
      if (metrics) {
        for (const name of ['completed', 'tiles', 'displayed', 'dropped'])
          counters[name] = metrics[name];
        metrics.oncomplete = (now, chartTime, tiles) => {
          completed.push(now);
          // The host anchors chart time to performance.timeOrigin. A larger
          // queue can raise throughput at the expense of older samples.
          ages.push(
            now + performance.timeOrigin - anchor.at - (chartTime - anchor.time) / anchor.rate,
          );
          times.push(tiles === count ? chartTime : NaN);
        };
      }
      const callback = () => {
        callbacks.push(performance.now());
        frameId = requestAnimationFrame(callback);
      };
      frameId = requestAnimationFrame(callback);
      frames = nodes.map(() => []);
      const start = performance.now();
      await delay(continuous ? 30600 : 1940);
      const end = performance.now();
      cancelAnimationFrame(frameId);
      if (metrics) {
        metrics.oncomplete = previous;
        metrics.onpresent = oldPresent;
        for (const name of Object.keys(counters)) counters[name] = metrics[name] - counters[name];
      }
      runs.push({
        trial,
        target,
        start,
        end,
        callbacks,
        ...(metrics ? { completed, times, ages, counters, commits } : {}),
        renderers: nodes.map((c) => c.dataset.renderer ?? 'unknown'),
        frames,
        sizes: nodes.map((c) => [c.width, c.height]),
      });
      frames = undefined;
      workers ??= await window.benchmarkWorkers();
      // Both windows must close the timing interval before the clock owner
      // pauses. Otherwise worker teardown can enter the grid's last sample.
      if (session) await window.gridReady();
      if (
        (!(unlimited || traceBeam) || (trial === trials && target === targets.at(-1))) &&
        (!session || count === 1)
      )
        tick(rest, 0);
      await delay(440);
    }
  // The verified reference can seek both windows for stills after every timing sample.
  if (background && session && count === 1) {
    window.seekForStill = (time) => tick(time, 0);
    if (inspectLive) window.seekLive = (time) => tick(time, 1, false, 15000);
    window.closeStillChannel = () => {
      channel.close();
      if (remote) remote.close();
    };
  } else {
    channel.close();
    if (remote) remote.close();
  }
  if (inspectLive) {
    window.armLive = (target) => {
      window.liveCommit = undefined;
      window.__replayFrames.onpresent = (at, time, beam, deferred, depth) => {
        window.liveCommit =
          time === target
            ? { at, time, beam, deferred, depth, renderers: nodes.map((n) => n.dataset.renderer) }
            : undefined;
      };
    };
    window.captureLive = () => ({
      commit: window.liveCommit,
      tiles: nodes.map((node) => node.toDataURL()),
    });
  }
  if (session && hidden) throw Error('A WebView2 window was hidden during playback.');
  const gl = c.cloneNode().getContext('webgl2');
  const info = gl?.getExtension('WEBGL_debug_renderer_info');
  return {
    runs,
    workers,
    timeOrigin: performance.timeOrigin,
    sizes: nodes.map((c) => [c.width, c.height]),
    adapter: info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : 'unreported',
  };
}

export async function viewerBrowser(environment, toolbox = false) {
  const built = await build({
    root: resolve(toolbox ? 'apps/desktop/toolbox' : 'apps/desktop/replay-viewer'),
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

export async function gridMetrics(
  environment,
  forceSynthetic,
  webview2 = false,
  reference,
  unlimited = false,
) {
  environment.frameMode = unlimited ? 'unlimited' : 'refresh';
  environment.host = webview2 ? 'toolbox-linked-webview2' : 'standalone-chromium';
  const { plays, targets } = reference ?? workload(forceSynthetic);
  environment.fixture = createHash('sha256').update(JSON.stringify(plays)).digest('hex');
  environment.targets = targets;
  const samples = {},
    csv = ['tiles,target_ms,trial,tile,width,height,updates_per_s,p95_ms,worst_ms,gaps_over_33ms'];
  const timing = ['raf-per-s', 'raf-p99-ms', 'raf-worst-ms'];
  if (unlimited)
    timing.push(
      'completed-per-s',
      'distinct-times-per-s',
      'ms-per-completion',
      'ms-per-distinct-time',
      'age-p50-ms',
      'age-p95-ms',
      'complete-p95-ms',
      'complete-p99-ms',
      'complete-worst-ms',
      'raf-during-worst-gap',
      'displayed-per-s',
      'dropped',
      'over-360-budget',
      'over-480-budget',
    );
  csv[0] += ',p99_ms,renderer,canvas_over_10_pct,' + timing.join(',');
  const viewports = [
    { width: reference ? 1150 : 1124, height: reference ? 733 : 632 },
    { width: 1920, height: 2 * (reference?.tileHeight ?? 540) },
  ];
  async function measure(page, index, session) {
    const count = index ? 4 : 1;
    const scene = index ? 'grid' : 'solo';
    if (session) {
      const cdp = await page.context().newCDPSession(page);
      const viewport = viewports[index];
      await cdp.send('Emulation.setDeviceMetricsOverride', {
        ...viewport,
        deviceScaleFactor: 1,
        mobile: false,
        scale: Math.min(1, 1260 / viewport.width, 690 / viewport.height),
      });
    }
    await page.addInitScript(
      ({ unlimited, beam, layers, recovery }) => {
        // Exercise the production recovery path without a shipping opt-out.
        if (recovery) {
          window.Worker = class extends Worker {
            constructor(url, options) {
              if (options?.name?.startsWith('Beam '))
                throw Error('Simulated worker startup failure');
              super(url, options);
            }
          };
        }
        if ((unlimited && (beam === 1 || beam === 3)) || layers)
          window.__replayTraceOptions = { depth: beam, layers };
        if (unlimited) localStorage.setItem('replay.unlimited', 'true');
        localStorage.setItem('replay.grid.inputs.dock', '"float"');
        const channel = new BroadcastChannel('osu-toolbox.preview.' + location.hash.slice(9));
        channel.onmessage = ({ data }) => {
          if (data.type === 'hello') {
            window.previewReady = true;
            channel.close();
          }
        };
      },
      {
        unlimited,
        beam: reference?.beam,
        layers: reference?.layers,
        recovery: reference?.recovery,
      },
    );
    if (session) await page.reload();
    else await page.goto('http://localhost/#preview-1-11111111-1111-1111-1111-111111111111');
    await page.waitForFunction(() => window.previewReady);
    if (reference) await reference.setup(page, index);
    const traceBeam = !!(count === 4 ? reference?.beam : reference?.mainLayer);
    await page.exposeFunction('benchmarkWorkers', () => ({
      count: page.workers().length,
      packed: page.workers().some((worker) => worker.url().includes('beam.worker')),
    }));
    const {
      runs,
      sizes,
      adapter,
      timeOrigin,
      workers: activeWorkers,
    } = await page.evaluate(playback, {
      plays,
      background: reference?.background,
      inspectLive: reference?.inspectLive,
      traceBeam,
      continuous: reference?.continuous,
      artwork: reference?.artwork,
      unlimited,
      targets,
      count,
      session,
    });
    const workers = activeWorkers.count;
    if (traceBeam) {
      if (
        workers !== 1 ||
        runs.some(
          (r) =>
            !r.commits?.length ||
            r.commits.length !== r.counters.displayed ||
            r.commits.some(
              (row) =>
                !row[3] ||
                row[4] !== !!reference.layers ||
                row[5] !== (!unlimited ? 1 : count === 1 ? 2 : reference.beam),
            ) ||
            r.renderers.some((name) => name !== 'WebGPU'),
        )
      )
        throw Error('Missing live single-worker Beam sets or unexpected fallback.');
    } else if (count === 4) {
      const packed = !reference && activeWorkers.packed;
      if (
        workers !== (packed ? 1 : 4) ||
        (packed && runs.some((r) => r.renderers.some((name) => name !== 'WebGPU')))
      )
        throw Error('Unexpected worker count or backend for the active grid.');
    }
    return { scene, count, sizes, workers, adapter, runs, timeOrigin };
  }
  function record({ scene, count, sizes, workers, adapter, runs }) {
    environment[scene] = { sizes, workers, adapter };
    environment[scene].renderers = [...new Set(runs.flatMap((r) => r.renderers))].sort();
    for (const run of runs) {
      const { trial, target, start, end, frames, renderers } = run;
      const raf = gridStats(run.callbacks, start, end);
      const results = {
        'raf-per-s': raf.rate,
        'raf-p99-ms': raf.p99,
        'raf-worst-ms': raf.worst,
        ...(unlimited ? unlimitedStats(run, count) : {}),
      };
      for (const [name, value] of Object.entries(results))
        (samples[scene + '-' + target + '-' + name] ??= []).push(value);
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
            row.p99.toFixed(2),
            renderers[i],
            row.over10Pct.toFixed(2),
            ...timing.map((name) => results[name].toFixed(2)),
          ].join(','),
        );
        return row;
      });
      for (const [name, metric, reduce] of [
        ['updates-per-s', 'rate', Math.min],
        ['p95-ms', 'p95', Math.max],
        ['p99-ms', 'p99', Math.max],
        ['worst-ms', 'worst', Math.max],
        ['canvas-over-10-pct', 'over10Pct', Math.max],
        ['gaps-over-33ms', 'stalls', Math.max],
      ])
        (samples[scene + '-' + target + '-' + name] ??= []).push(
          reduce(...stats.map((row) => row[metric])),
        );
    }
  }
  let executableSha256;
  if (webview2) {
    executableSha256 = await linkedWebViews(
      environment,
      async (windows, session) => {
        const pages = reference?.solo ? windows.slice(0, 1) : windows;
        if (reference?.solo) environment.host = 'toolbox-solo-webview2';
        // Both measured windows finish warming up before the owner sends each seek.
        let waiting;
        function ready() {
          if (pages.length === 1) return;
          if (!waiting) {
            waiting = Promise.withResolvers();
            return waiting.promise;
          }
          waiting.resolve();
          waiting = undefined;
        }
        await Promise.all(pages.map((p) => p.exposeFunction('gridReady', ready)));
        const results = await Promise.all(pages.map((page, i) => measure(page, i, session)));
        results.forEach(record);
        if (reference) await reference.capture(pages, results);
      },
      reference?.pin,
    );
  } else {
    const { browser, open } = await viewerBrowser(environment);
    try {
      for (const [index, viewport] of viewports.entries()) {
        const page = await open(viewport);
        record(await measure(page, index));
        await page.close();
      }
    } finally {
      await browser.close();
    }
  }
  return { samples, executableSha256, csv: csv.join('\n') + '\n' };
}
