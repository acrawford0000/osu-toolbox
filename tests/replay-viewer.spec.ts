import { checkSearchSession } from './search-session';
import { FramePacer } from '../modules/replay-viewer/src/frame-pacer';
import { copies, exerciseCopy, append, key } from './copy-fixture';
import { expect, test, type Page } from '@playwright/test';
import { sample as scores } from '../modules/score-explorer/src/sample';
import { recording } from './replay-recording';

test('independent replay windows pace a shared clock without drift or catch-up bursts', () => {
  const rates = [143.996, 74.973, 60, 59.94, 240, 0];
  const windows = rates.map(() => new FramePacer());
  const samples = rates.map(() => [] as number[]);
  for (let i = 0; i < 1440; i++) {
    const at = (i * 1000) / 144 + Math.sin(i) * 0.3;
    windows.forEach((window, j) => {
      if (window.due(at, rates[j]!)) samples[j]!.push(i);
    });
  }
  expect(samples.map((s) => s.length)).toEqual([1440, 750, 600, 600, 1440, 1440]);
  expect(samples[2]!.slice(1).every((v, i) => [2, 3].includes(v - samples[2]![i]!))).toBe(true);
  const clock = windows[2]!;
  expect(clock.due(10500, 60)).toBe(true);
  expect(clock.due(10507, 60)).toBe(false);
  expect(clock.due(10508, 75)).toBe(true);
  expect(clock.due(10509, 75, 1)).toBe(true);
  expect(clock.due(10510, 0)).toBe(true);
  expect(clock.due(10511, 60)).toBe(true);
});

const viewerUrl = 'http://127.0.0.1:4420/#replay-viewer';
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const seek = (page: Page) => page.getByRole('slider', { name: 'Replay position' });
const capture = process.env.REPLAY_CAPTURE;

async function open(
  page: Page,
  missingMap = false,
  scoreRoute: false | { local?: boolean } = false,
  audio = false,
  mode = 0,
  shortFirst = false,
  visualMods = false,
) {
  await page.setViewportSize({ width: 1500, height: 960 });
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.addInitScript(
    ({ replay, beatmap, missingMap, score, audio, local, mode, shortFirst }) => {
      beatmap.mode = replay.mode = mode;
      Object.assign(replay, { playerId: 42 });
      // Two consecutive misses should share one clickable target in the compact bar.
      if (mode === 1) {
        replay.frames = replay.frames.filter(([time]) => time !== 38625);
        const rims = replay.frames.find(([time]) => time === 25125);
        if (rims) rims[3] = 10;
      }
      let opened = 0,
        located = 0;
      const calls: string[] = [];
      let fullscreen = false;
      const second = {
        ...replay,
        player: 'Kira',
        playerId: 43,
        playerIdInferred: true,
        lazer: null,
        mods: 64,
        rate: 1.5,
        frames: replay.frames
          .filter(([t]) => t <= 90000)
          .map(([t, x, y, k]) => [t, x + 45, 310 - y, k ? 10 : 0]),
      };
      if (shortFirst) replay.frames = replay.frames.filter(([time]) => time <= 60000);
      let inventoryReady = false;
      const callbacks: ((e: unknown) => void)[] = [];
      Object.assign(window, {
        isTauri: true,
        replayCalls: calls,
        __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
        __TAURI_INTERNALS__: {
          transformCallback: (fn: (e: unknown) => void) => callbacks.push(fn) - 1,
          unregisterCallback() {},
          async invoke(
            command: string,
            args: {
              action?: string;
              art?: string;
              request?: { progress: { samples: { passed: number }[] } };
              input?: { events: unknown[] };
              filters?: Record<string, unknown>;
              event?: string;
              handler?: number;
              session?: string;
              token?: number;
              kind?: string;
              hash?: string;
              id?: string;
              revision?: string;
              revisions?: string[];
              scoreId?: string;
              first?: string;
              second?: string;
              client?: string;
              query?: string;
              mode?: number;
              offset?: number;
              origin?: string;
            } = {},
          ) {
            calls.push(command + (args.kind ? '/' + args.kind : ''));
            switch (command) {
              case 'window_fullscreen':
                if (args.action === 'toggle') fullscreen = !fullscreen;
                if (args.action === 'exit') fullscreen = false;
                return fullscreen;
              case 'monitor_refresh':
                return Number(localStorage.getItem('fixture-monitor')) || null;
              case 'viewer_player_flag': {
                const { target, action } = args as {
                  target: unknown;
                  action: 'refresh' | 'read' | { set: string | null } | { link: number | null };
                };
                const key = 'test-flag-' + JSON.stringify(target);
                const data = JSON.parse(localStorage.getItem(key) ?? '{}');
                if (action === 'refresh') {
                  if (data.cached) throw Error('Offline. Saved country unchanged.');
                  data.cached = 'GB';
                } else if (action !== 'read') {
                  if ('set' in action) data.manual = action.set;
                  else data.linked = action.link;
                }
                if (action !== 'read') localStorage.setItem(key, JSON.stringify(data));
                return data;
              }
              case 'plugin:event|listen':
                if (args.event === 'viewer-drop') {
                  Reflect.set(window, 'dropFile', (payload: unknown) =>
                    callbacks[args.handler!]!({ event: args.event, id: 1, payload }),
                  );
                }
                return 1;
              case 'plugin:event|unlisten':
                return;
              case 'update_startup':
                return { version: '0.2.0', installed: false };
              case 'update_preferences':
                return { mode: 'manual', always: false, configured: true };
              case 'score_sources':
                return [];
              case 'collection_manager':
                return Reflect.get(window, 'copyFixture')?.(Reflect.get(args, 'request')) ?? [];
              case 'music_collections':
                return [
                  {
                    id: 'list-a',
                    revision: 'v1',
                    name: 'Favourites',
                    client: 'stable',
                    source: 'stable',
                    count: 25,
                  },
                  {
                    id: 'list-b',
                    revision: 'v1',
                    name: 'Favourites',
                    client: 'lazer',
                    source: 'lazer',
                    count: 1,
                  },
                ];
              case 'music_refresh':
                return { warnings: 0 };
              case 'beatmap_search': {
                const query = args.query as unknown as Record<string, unknown>;
                calls.push('maps:' + JSON.stringify(query));
                if (
                  query.collection &&
                  query.collection_revision !== 'v1' &&
                  query.collection_revision !== '1'
                )
                  throw Error('Stale collection.');
                const offset = Number(query.offset);
                if (query.search === 'Unindexed' && query.comparisons)
                  return { total: 0, unknown: 4, items: [] };
                return {
                  total: 25,
                  unknown: query.comparisons ? 3 : 0,
                  items: Array.from({ length: offset ? 1 : 24 }, (_, index) => ({
                    revision: (index + offset).toString(16).padStart(32, '0'),
                    title: 'Orbits ' + (index + offset),
                    artist: 'Kinu',
                    mapper: 'Nori',
                    mode: 0,
                    difficulty: 'Beyond',
                    installations: ['stable-one', 'lazer-two'],
                  })),
                };
              }
              case 'viewer_beatmap':
                if (args.hash === '0'.repeat(32))
                  throw Error(
                    'This beatmap changed or is missing. Refresh beatmaps and try again.',
                  );
                if (args.hash === '2'.padStart(32, '0'))
                  return { ...beatmap, title: 'Orbits 2', mode: 1, version: 'Oni' };
                if (args.hash === '3'.padStart(32, '0')) {
                  const note = beatmap.objects[0]!;
                  const burst = Array.from({ length: 600 }, (_, index) => {
                    const time = 25000 + index * 2;
                    return { ...note, time, end: time };
                  });
                  return { ...beatmap, objects: [...burst, beatmap.objects.at(-1)!] };
                }
                return { ...beatmap, title: 'Orbits 24' };
              case 'score_storage':
                return { ready: false, choices: [] };
              case 'score_snapshot':
                return new TextEncoder().encode(JSON.stringify({ scores: [score] })).buffer;
              case 'score_progress':
                return { scan: { phase: 'idle' }, calculation: { running: false, updates: [] } };
              case 'score_prioritize':
                return;
              case 'score_replays':
                return { available: local ? [score.id] : [], warning: false };
              case 'score_patterns':
                return {
                  version: 'fixture-v1',
                  communityVersion: '2026-12-13',
                  items: [],
                  total: 1,
                  missing: 0,
                  abstained: 1,
                  reused: 0,
                  cancelled: false,
                };
              case 'beatmap_card_details':
              case 'beatmap_details': {
                const lookup = (revision?: string) => {
                  calls.push('detail:' + revision);
                  return revision === score.mapHash || revision?.startsWith('000000')
                    ? {
                        mode,
                        cs: 5,
                        ar: 9,
                        od: 7,
                        hp: 3.5,
                        bpmMin: 140,
                        bpmMax: 160,
                        lengthMs: 222000,
                        stars: 5.11,
                        ssPp: 476.22,
                      }
                    : null;
                };
                return command === 'beatmap_card_details'
                  ? args.revisions?.map(lookup)
                  : lookup(args.revision);
              }
              case 'score_online_replay':
                calls.push('check:' + args.id);
                return { state: args.id === score.id ? 'available' : 'no-id', retryAfter: null };
              case 'osu_api_status':
                return { saved: false, enabled: false, connected: false, message: '' };
              case 'performance_preferences':
                return null;
              case 'save_performance_preferences':
                return;
              case 'performance_sample':
                return {
                  hostBytes: 128 * 1048576,
                  hostCpu: 4.2,
                  groupBytes: 512 * 1048576,
                  runtimeProcesses: 4,
                };
              case 'viewer_search': {
                Object.assign(args, args.filters);
                calls.push('recordings:' + JSON.stringify(args.filters));
                if (args.filters?.order)
                  calls.push('sort:' + JSON.stringify(args.filters.order) + ':' + args.offset);
                if (args.filters?.collection)
                  calls.push('scope:' + JSON.stringify(args.filters.collection));
                const row = {
                  ...second,
                  n300: 351,
                  n100: 17,
                  n50: 0,
                  nGeki: 293,
                  nKatu: 4,
                  id: 'saved',
                  title: beatmap.title,
                  artist: beatmap.artist,
                  mapper: beatmap.creator,
                  difficulty: beatmap.version,
                  modsDisplay: 'DT',
                  source: 'lazer',
                  rawScore: 679355,
                  accuracy: 97.43965,
                  pp: 300.27188,
                  stars: 6.923,
                };
                if (args.query === 'stats') {
                  return {
                    rows: [
                      { ...row, filename: 'matched.osr' },
                      {
                        ...row,
                        id: 'zero',
                        pp: 0,
                        accuracy: 0,
                        rawScore: 0,
                        rate: 1,
                        mods: 0,
                        modsDisplay: 'NM',
                        stars: 5.2,
                      },
                      {
                        ...row,
                        id: 'unmatched',
                        filename: 'loose.osr',
                        rate: null,
                        pp: null,
                        stars: null,
                        accuracy: null,
                      },
                    ],
                    next: null,
                    unavailable: false,
                  };
                }
                if (args.filters?.mapset) {
                  if (args.hash || args.filters.mapset !== replay.hash || args.mode != null)
                    throw Error('Wrong mapset scope');
                  return {
                    rows: [
                      { ...row, id: 'sibling', difficulty: 'Expert', hash: 'b'.repeat(32) },
                      { ...row, id: 'mismatch', difficulty: 'Edited', hash: 'c'.repeat(32) },
                    ],
                    next: null,
                    unavailable: false,
                  };
                }
                if (args.hash)
                  return {
                    rows:
                      args.hash === replay.hash && (args.mode == null || args.mode === replay.mode)
                        ? [row]
                        : [],
                    next: null,
                    unavailable: false,
                  };
                if (args.query === 'slow') await new Promise((resolve) => setTimeout(resolve, 800));
                if (args.query === 'inventory') {
                  if (args.offset) {
                    inventoryReady = true;
                    return { rows: [], next: null, revision: 2, unavailable: false };
                  }
                  if (args.filters?.refresh) calls.push('forced');
                  return {
                    rows: [{ ...row, title: inventoryReady ? 'Signed export' : 'From history' }],
                    next: inventoryReady ? null : 1,
                    revision: inventoryReady ? 2 : 1,
                    indexing: !inventoryReady,
                    unavailable: false,
                  };
                }
                if (
                  args.query === 'past' &&
                  args.kind === 'lazer' &&
                  args.mode === 0 &&
                  args.origin === 'history'
                ) {
                  return {
                    rows: [{ ...row, title: args.offset ? 'Past B' : 'Past A' }],
                    next: args.offset ? null : 287,
                    unavailable: true,
                  };
                }
                if (args.filters?.player === 'Sora') {
                  return {
                    rows: [
                      {
                        ...row,
                        player: 'Sora',
                        mode: 1,
                        rate: 1.25,
                        title: args.offset ? 'Second' : 'First',
                      },
                    ],
                    players: ['Kira', 'Sora'],
                    next: args.offset ? null : 295,
                    unavailable: false,
                  };
                }
                return {
                  rows: args.query && args.query !== beatmap.title ? [] : [row],
                  players: ['Kira', 'Sora'],
                  next: null,
                  unavailable: false,
                };
              }
              case 'viewer_drop_active':
                return;
              case 'viewer_discard':
                calls.push('discard:' + args.token);
                return;
              case 'viewer_drop':
                calls.push('drop:' + args.token);
                if (args.token === 99)
                  throw Error('This drop expired. Drop the file again to continue.');
                return { replay: second, beatmap };
              case 'viewer_skin_drop':
                calls.push('skin:' + args.token);
                return {
                  'skin.ini': btoa('[General]\nName: Summer\n[Colours]\nCombo1: 255,111,17'),
                };
              case 'viewer_installed_skins':
                return {
                  skins: [
                    { id: 'test', name: 'Cloud', source: 'lazer', author: 'Map editor' },
                    { id: 'stable-cloud', name: 'Cloud', source: 'stable', author: 'Artist' },
                    { id: 'other', name: 'Summer', source: 'stable' },
                  ],
                  unavailable: 0,
                };
              case 'viewer_installed_skin':
                calls.push('installed:' + args.id + ':' + (args.art ?? 'full'));
                if (args.art === 'catcher') {
                  const sprite = document.createElement('canvas');
                  sprite.width = 144;
                  sprite.height = 100;
                  const ctx = sprite.getContext('2d')!;
                  ctx.fillStyle = '#77f9ee';
                  ctx.beginPath();
                  ctx.roundRect(5, 5, 134, 70, 32);
                  ctx.fill();
                  ctx.fillStyle = '#163555';
                  ctx.fillRect(42, 23, 10, 22);
                  ctx.fillRect(92, 23, 10, 22);
                  return { 'fruit-catcher-idle.png': sprite.toDataURL().split(',')[1] };
                }
                return {
                  'skin.ini': btoa('[General]\nName: Cloud\n[Colours]\nCombo1: 55,211,117'),
                };
              case 'open_preview_window':
                window.open('#preview-' + args.id + '-' + args.session, '_blank');
                return;
              case 'close_preview_window':
                return;
              case 'viewer_media':
                if (args.kind === 'background') {
                  if (Reflect.get(window, 'holdBackground')) {
                    await new Promise<void>((resolve) =>
                      Reflect.set(window, 'allowBackground', resolve),
                    );
                  }
                  return Uint8Array.from(
                    atob(
                      'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+nm9sAAAAASUVORK5CYII=',
                    ),
                    (c) => c.charCodeAt(0),
                  ).buffer;
                }
                if (audio && args.kind === 'audio') {
                  const pcm = new Uint8Array(8044);
                  const v = new DataView(pcm.buffer);
                  const put = (at: number, text: string) =>
                    pcm.set(new TextEncoder().encode(text), at);
                  put(0, 'RIFF');
                  v.setUint32(4, 8036, true);
                  put(8, 'WAVEfmt ');
                  v.setUint32(16, 16, true);
                  v.setUint16(20, 1, true);
                  v.setUint16(22, 1, true);
                  v.setUint32(24, 8000, true);
                  v.setUint32(28, 8000, true);
                  v.setUint16(32, 1, true);
                  v.setUint16(34, 8, true);
                  put(36, 'data');
                  v.setUint32(40, 8000, true);
                  pcm.fill(128, 44);
                  return pcm.buffer;
                }
                return new ArrayBuffer(0);
              case 'viewer_ranked_status':
                if (args.hash !== replay.hash) throw Error('Unexpected map revision');
                return calls.filter((c) => c === command).length === 1 ? null : 'ranked';
              case 'viewer_performance':
                return args.request!.progress.samples.map((s) => s.passed * 0.5);
              case 'viewer_score_curve':
                return args.input!.events.map((_, i) => (i + 1) * 300);
              case 'viewer_health_curve':
                return { initial: 1, points: [[0, 0.67, 0]] };
              case 'viewer_waveform':
                return Array.from({ length: 300 }, (_, i) => (i % 9) / 9);
              case 'viewer_online':
                if (args.scoreId) calls.push('online:' + args.scoreId);
                return { replay: second, beatmap };
              case 'viewer_same_audio':
                if (args.second === '2'.padStart(32, '0')) throw Error('Unverified audio');
                return args.first === replay.hash && args.second === 'b'.repeat(32);
              case 'viewer_open':
                if (args.scoreId === 'sibling' || args.scoreId === 'mismatch') {
                  const ok = args.scoreId === 'sibling';
                  return {
                    replay: { ...second, hash: (ok ? 'b' : 'c').repeat(32) },
                    beatmap: {
                      ...beatmap,
                      version: ok ? 'Expert' : 'Edited',
                      objects: beatmap.objects
                        .filter((_, i) => i % 2 === 0)
                        .map((o) => ({ ...o, x: 512 - o.x, y: 384 - o.y })),
                    },
                  };
                }
                if (args.scoreId === score.id) {
                  calls.push('watch:' + score.id);
                  return { replay, beatmap };
                }
                if (args.scoreId === 'saved') {
                  if (args.client !== 'lazer') throw Error('The selected source was lost.');
                  // Each IPC reply is a fresh snapshot. Keep the source for other
                  // revisions free of the viewer's per-attempt HUD updates.
                  return { replay: { ...second }, beatmap };
                }
                if (++opened === 1) return { replay, beatmap: missingMap ? null : beatmap };
                if (opened === 2) return { replay: second, beatmap };
                return {
                  replay: { ...second, hash: 'b'.repeat(32), player: 'Wrong revision' },
                  beatmap: null,
                };
              case 'viewer_locate':
                if (args.hash !== replay.hash) throw Error('Unexpected map request');
                if (!located++) throw Error('That file has a different map revision.');
                return beatmap;
              case 'viewer_skin':
                return {
                  'skin.ini': btoa('[General]\nName: Papaya\n[Colours]\nCombo1: 230,170,72'),
                };
              default:
                throw Error('Unexpected command ' + command);
            }
          },
        },
      });
    },
    {
      ...recording(),
      ...(visualMods
        ? {
            replay: {
              ...recording().replay,
              version: 30000000,
              mods: 0,
              lazer: { mods: [{ acronym: 'HD' }, { acronym: 'FL' }] },
            },
          }
        : {}),
      mode,
      shortFirst,
      missingMap,
      audio,
      local: !scoreRoute || scoreRoute.local !== false,
      score: {
        ...scores()[0]!,
        title: 'Replay handoff',
        titleRomanized: null,
        mapHash: 'a'.repeat(32),
        status: 'Ready',
        id: 'watch-this',
        calculationVersion: 'rosu-pp 4.0.1 / lazer / policy-1',
        hasArtwork: false,
      },
    },
  );
  if (scoreRoute) {
    await page.goto('http://127.0.0.1:4420/#score-explorer');
    await button(page, 'Open imported scores').click();
    return;
  }
  await page.goto(viewerUrl);
  await button(page, 'Open replay').click();
}

test('toolbox · per-window refresh pacing follows monitor changes and pause', async ({ page }) => {
  await page.addInitScript(() => {
    localStorage.setItem('fixture-monitor', '30');
    localStorage.setItem(
      'osu-toolbox.performance.v1',
      JSON.stringify({
        enabled: true,
        metrics: ['fps', 'draws'],
        corner: 'br',
        size: 13,
        interval: 500,
        color: null,
        seconds: 30,
      }),
    );
  });
  await open(page);
  const overlay = page.getByRole('complementary', { name: 'Performance overlay' });
  await expect(overlay).toContainText('30.00 Hz · display');
  await button(page, 'Play').click();
  await expect(overlay).toContainText('FPS paced');
  await expect(overlay).toContainText('FPS · rAF');
  await page.evaluate(() => {
    localStorage.setItem('fixture-monitor', '74.973');
    window.dispatchEvent(new Event('focus'));
  });
  await expect(overlay).toContainText('74.97 Hz · display');
  await button(page, 'Pause').click();
  await expect(overlay).not.toContainText('FPS paced');
  await page.evaluate(() => {
    localStorage.removeItem('fixture-monitor');
    window.dispatchEvent(new Event('focus'));
  });
  await expect(overlay).not.toContainText('Hz · display');
});
test('toolbox · Unlimited FPS is opt-in, persists and stops on pause', async ({ page }) => {
  await open(page);
  await button(page, 'Viewer options').click();
  const option = page.getByRole('checkbox', { name: 'Unlimited FPS' });
  await expect(option).not.toBeChecked();
  await option.press('Space');
  await expect(option).toBeChecked();
  await page.evaluate(() =>
    localStorage.setItem(
      'osu-toolbox.performance.v1',
      JSON.stringify({
        enabled: true,
        metrics: ['fps', 'draws'],
        corner: 'br',
        size: 13,
        interval: 500,
        color: null,
        seconds: 30,
      }),
    ),
  );
  await page.reload();
  await button(page, 'Open replay').click();
  await button(page, 'Viewer options').click();
  await expect(option).toBeChecked();
  await page.keyboard.press('Escape');
  await button(page, 'Play').click();
  const count = () => page.evaluate(() => window.__replayFrames?.completed ?? 0);
  await expect.poll(count).toBeGreaterThan(3);
  await expect
    .poll(() => page.evaluate(() => window.__replayFrames?.displayed ?? 0))
    .toBeGreaterThan(0);
  const overlay = page.getByRole('complementary', { name: 'Performance overlay' });
  await expect(overlay).toContainText('FPS · render complete');
  await expect(overlay).toContainText('FPS · rAF');
  await expect(overlay).toContainText('draws/s');
  await button(page, 'Pause').click();
  await expect(overlay).not.toContainText('FPS · render complete');
  const paused = await count();
  await seek(page).fill('25000');
  await expect(seek(page)).toHaveValue('25000');
  expect(await count()).toBe(paused);
  await button(page, 'Viewer options').click();
  await option.uncheck();
  await page.keyboard.press('Escape');
  await button(page, 'Play').click();
  await expect.poll(async () => Number(await seek(page).inputValue())).toBeGreaterThan(25200);
  // Paced WebGPU still uses the renderer. It must not refill the queue
  // between display ticks. Compatibility builds draw without a worker.
  const paced = await page.evaluate(async () => {
    const samples = window.__replayFrames!;
    const start = samples.completed;
    for (let tick = 0; tick < 24; tick++) {
      await new Promise(requestAnimationFrame);
    }
    return samples.completed - start;
  });
  expect(paced).toBeLessThanOrEqual(25);
});
test('toolbox · Unlimited FPS falls back when workers are blocked', async ({ page }) => {
  await open(page);
  await page.evaluate(() => {
    window.Worker = class extends Worker {
      constructor(url: string | URL, options?: WorkerOptions) {
        if (options?.name === 'Replay tile' || options?.name?.startsWith('Beam '))
          throw Error('Worker unavailable');
        super(url, options);
      }
    };
  });
  await button(page, 'Viewer options').click();
  await page.getByRole('checkbox', { name: 'Unlimited FPS' }).check();
  await page.keyboard.press('Escape');
  await button(page, 'Play').click();
  const start = Number(await seek(page).inputValue());
  await expect.poll(async () => Number(await seek(page).inputValue())).toBeGreaterThan(start + 250);
  await button(page, 'Viewer options').click();
  await expect(page.getByText(/Refresh synced · worker unavailable/)).toBeVisible();
  expect(await page.evaluate(() => window.__replayFrames?.completed)).toBe(0);
});
test('toolbox · player flag survives offline reopening and keeps overrides separate', async ({
  page,
}) => {
  await open(page);
  await button(page, 'Viewer options').click();
  const select = page.getByLabel('Flag country');
  await button(page, 'Get flag from osu!').click();
  await expect(select.locator('option:checked')).toContainText('United Kingdom');
  await select.selectOption('JP');
  await expect(select).toHaveValue('JP');
  await expect
    .poll(() =>
      page.evaluate(
        () => JSON.parse(localStorage.getItem('test-flag-{"account":42}') ?? '{}').manual,
      ),
    )
    .toBe('JP');
  await page.reload();
  await button(page, 'Open replay').click();
  await button(page, 'Viewer options').click();
  await expect(select).toHaveValue('JP');
  await button(page, 'Refresh from osu!').click();
  await expect(page.getByText('Offline. Saved country unchanged.')).toBeVisible();
  await expect(select).toHaveValue('JP');
  await select.selectOption('');
  await expect(select.locator('option:checked')).toContainText('United Kingdom');
});
test('toolbox · replay cards distinguish unavailable stats, reuse covers and preserve zero', async ({
  page,
}) => {
  await open(page);
  await page.evaluate(() => Reflect.set(window, 'holdBackground', true));
  await button(page, 'Search replays').click();
  const search = page.getByRole('searchbox', { name: 'Search replays' });
  await expect(search).toBeFocused();
  const results = page.getByRole('region', { name: 'Search results' });
  await expect(results.getByText('2:28 · 210–240 BPM')).toBeVisible();
  await page.waitForFunction(() => typeof Reflect.get(window, 'allowBackground') === 'function');
  await page.evaluate(() => {
    Reflect.set(window, 'holdBackground', false);
    Reflect.get(window, 'allowBackground')();
  });
  await expect(results.locator('article img')).toHaveCount(1);
  const backgrounds = async () =>
    (await recordedCalls(page)).filter((c) => c === 'viewer_media/background').length;
  const before = await backgrounds();
  const details = async () =>
    (await recordedCalls(page)).filter((c) => c === 'detail:' + 'a'.repeat(32)).length;
  await expect(results.getByText('2:28 · 210–240 BPM')).toBeVisible();
  const beforeDetails = await details();
  const batches = async () =>
    (await recordedCalls(page)).filter((c) => c === 'beatmap_card_details').length;
  const beforeBatches = await batches();
  expect(beforeBatches).toBeGreaterThan(0);
  await search.fill('stats');
  const cards = results.getByRole('article');
  await expect(cards).toHaveCount(3);
  await expect(results.locator('article img')).toHaveCount(3);
  expect(await backgrounds()).toBe(before + 1);
  await expect.poll(details).toBe(beforeDetails + 1);
  expect(await batches()).toBe(beforeBatches + 1);
  expect(await recordedCalls(page)).not.toContain('beatmap_details');
  const sources = await results
    .locator('article img')
    .evaluateAll((images) => images.map((img) => img.getAttribute('src')));
  expect(new Set(sources).size).toBe(1);
  for (const text of ['Exported file', '300.3 pp', '97.44%', '6.92', '679,355'])
    await expect(cards.nth(0)).toContainText(text);
  for (const text of ['Score history', '0.0 pp', '0.00%'])
    await expect(cards.nth(1)).toContainText(text);
  await expect(cards.nth(2)).toContainText('PP unavailable');
  await expect(cards.nth(2)).not.toContainText('0.0 pp');
  await expect(cards.nth(2)).not.toContainText('★');
  await expect(cards.nth(0)).toContainText('Map stats · Played');
  await expect(cards.nth(1)).toContainText('AR 9.0');
  await expect(cards.nth(1)).toContainText('★ 5.20');
  await expect(cards.nth(2)).toContainText('Map stats · Base');
  for (const stat of ['AR 10.3', 'CS 5.0', 'OD 9.1', 'HP 3.5', '2:28 · 210–240 BPM'])
    await expect(cards.nth(0)).toContainText(stat);
  await expect(cards.nth(0).getByText('2:28 · 210–240 BPM')).toHaveAttribute(
    'title',
    /1\.5× speed · Base 3:42/,
  );
  await expect(cards.nth(2)).toContainText('— · — BPM');
  await snapshot(page, 'search');
  await search.fill('none');
  await expect(cards).toHaveCount(0);
  await expect
    .poll(() =>
      page.evaluate(async (url) => {
        try {
          return (await fetch(url!)).ok;
        } catch {
          return false;
        }
      }, sources[0]),
    )
    .toBe(false);
});
test('toolbox · filter by player before paging and keep the selected mode and sort', async ({
  page,
}) => {
  await page.addInitScript(() =>
    localStorage.setItem(
      'osu-toolbox.explorer.v1.nameLinks',
      JSON.stringify([
        { from: 'name:former', to: 'id:50' },
        { from: null, to: 'id:32' },
        { from: 'name:' + '歌'.repeat(100), to: 'id:32' },
      ]),
    ),
  );
  await open(page);
  await button(page, 'Search replays').click();
  const results = page.getByRole('region', { name: 'Search results' });
  await expect(results.getByRole('article')).toContainText('Kira');
  await button(page, 'Player').click();
  const picker = page.getByRole('searchbox', { name: 'Search players' });
  await expect(picker).toBeFocused();
  await picker.fill('sora');
  await picker.press('Enter');
  await expect(results.getByRole('article')).toContainText('Sora');
  await expect(results.getByRole('article')).toContainText('2:57 · 175–200 BPM');
  const mode = page.getByLabel('Mode', { exact: true });
  const sort = page.getByLabel('Sort by', { exact: true });
  await mode.selectOption('1');
  await sort.selectOption('stars');
  await button(page, 'Next').click();
  await expect(results.getByRole('article')).toContainText('Kinu – Second');
  const requests = (await recordedCalls(page)).filter((c) => c.startsWith('recordings:'));
  expect(JSON.parse(requests.at(-1)!.slice('recordings:'.length))).toMatchObject({
    player: 'Sora',
    nameLinks: [{ from: 'name:former', to: 'id:50' }],
    mode: 1,
    order: { by: 'stars', ascending: false },
    offset: 295,
  });
  await button(page, 'Reset filters').click();
  await expect(mode).toHaveValue('');
  await expect(sort).toHaveValue('date');
  await expect(button(page, 'Player')).toContainText('All players');
  await expect(results.getByRole('article')).toContainText('Kira');
  await page.getByRole('checkbox', { name: 'Include Auto maps' }).check();
  await expect(results.getByRole('article')).toHaveCount(25);
  await expect(results.getByRole('article').nth(1)).toContainText('★ 5.11');
  await button(page, 'Next').click();
  await expect(results.getByRole('article')).toHaveCount(1);
  await expect(results.getByRole('article')).toContainText('Orbits 24');
  await button(page, 'Previous').click();
  await expect(results.getByRole('article')).toHaveCount(25);
  await page.setViewportSize({ width: 420, height: 800 });
  await expect(mode).toBeVisible();
  await expect
    .poll(() => page.evaluate(() => document.documentElement.scrollWidth))
    .toBeLessThanOrEqual(420);
});
test('toolbox · compact Escape dismisses navigation before replay B search', async ({ page }) => {
  await open(page);
  await button(page, 'Compare').click();
  const comparison = page.getByRole('complementary', { name: 'Replay comparison' });
  await comparison.getByRole('button', { name: 'Search replays' }).click();
  const chooser = page.getByRole('heading', { name: 'Choose replay · B' });
  await expect(chooser).toBeVisible();
  await page.setViewportSize({ width: 1024, height: 800 });
  const navigation = button(page, 'Open navigation');
  await navigation.press('Enter');
  await expect(page.getByRole('dialog', { name: 'Navigation' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(navigation).toBeFocused();
  await expect(chooser).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(chooser).toHaveCount(0);
  await expect(comparison).toBeVisible();
});
test('toolbox · add replay B from search and compare a different difficulty on one clock', async ({
  page,
}) => {
  await open(page);
  await seek(page).fill('25000');
  const checkStatus = button(page, 'Check online');
  await checkStatus.click();
  await checkStatus.click();
  await expect(page.getByText('Map status · Ranked')).toBeVisible();
  await button(page, 'Search replays').click();
  await page.getByRole('button', { name: /Use as B/ }).click();
  await expect(page.getByText('Map status · Ranked')).toHaveCount(2);
  await expect(page.getByLabel(/^B · Kira/)).toBeVisible();
  await expect(seek(page)).toHaveValue('25000');
  await expect(button(page, 'Overlay')).toBeEnabled();
  expect(await recordedCalls(page)).not.toContain('viewer_same_audio');
  const compare = page.getByRole('complementary', { name: 'Replay comparison' });
  await compare.getByRole('button', { name: 'Search replays' }).click();
  const heading = page.getByRole('heading', { name: 'Choose replay · B' });
  await expect(heading).toBeVisible();
  const query = page.getByRole('searchbox', { name: 'Search replays' });
  await expect(query).toBeFocused();
  await expect(query).toHaveValue('Afterglow');
  await expect(page.getByLabel('Mode', { exact: true })).toHaveValue('');
  await expect(page.getByRole('checkbox', { name: 'Include Auto maps' })).toBeChecked();
  const match = page.getByRole('article').filter({ hasText: 'Kira' });
  await expect(match).toContainText('351× 300');
  await expect(match).toContainText('Highest combo 512×');
  await expect(match.getByRole('button', { name: /Use as B · Beyond/ })).toBeVisible();
  await snapshot(page, 'choose');
  await button(page, 'Filters').click();
  const difficulty = page.getByLabel('Difficulty', { exact: true });
  await expect(difficulty).toHaveValue('song');
  await page.getByLabel('Game client').selectOption('lazer');
  await difficulty.selectOption('set');
  await page.getByRole('button', { name: /Use as B · Edited/ }).click();
  await expect(page.getByText(/same playable audio file/)).toBeVisible();
  await button(page, 'Cancel').click();
  await expect(button(page, 'Overlay')).toBeEnabled();
  await expect(page.getByLabel(/^B · Kira/)).toBeVisible();
  await compare.getByRole('button', { name: 'Search replays' }).click();
  await expect(page.getByLabel('Game client')).toHaveValue('lazer');
  await expect(difficulty).toHaveValue('set');
  await page.getByRole('button', { name: /Use as B · Expert/ }).click();
  await expect(heading).toHaveCount(0);
  await expect(compare.getByText('Map status · Ranked')).toHaveCount(1);
  await expect(compare.getByText('Map status · Unknown')).toHaveCount(1);
  await expect(button(page, 'Split view')).toHaveAttribute('aria-pressed', 'true');
  await expect(button(page, 'Overlay')).toBeDisabled();
  const experimental = page.getByLabel('Experimental difficulty overlay');
  await experimental.check();
  await button(page, 'Hidden visuals').click();
  await snapshot(page, 'difficulty-overlay');
  await expect(button(page, 'Overlay')).toHaveAttribute('aria-pressed', 'true');
  await page.getByLabel('Tint hitcircles by player').uncheck();
  await experimental.uncheck();
  await expect(compare).toContainText('A · Beyond / B · Expert');
  await expect(seek(page)).toHaveValue('25000');
  await button(page, 'Auto for B').click();
  await button(page, 'Restore B').click();
  await button(page, 'Swap A/B').click();
  await expect(compare).toContainText('A · Expert / B · Beyond');
  await expect(seek(page)).toHaveValue('25000');
  await button(page, 'Remove B').click();
  await expect(page.getByLabel(/^A · Kira/)).toBeVisible();
  await expect(button(page, 'Open second replay')).toBeVisible();
});

test('two Auto previews across modes, review audio and keep A on cancel', async ({ page }) => {
  await open(page);
  await button(page, 'Search replays').click();
  await page.getByRole('checkbox', { name: 'Auto only' }).click();
  await button(page, 'Watch Auto Kinu – Orbits 1 [Beyond]').click();
  await expect(page.getByText('Auto inputs', { exact: true })).toBeVisible();
  await button(page, 'Compare').click();
  const side = page.getByRole('complementary', { name: 'Replay comparison' });
  // The quick search result widens the panel and moves the Auto button on macOS.
  await expect(side.getByRole('combobox', { name: 'Compare with' })).toHaveText(
    'No replays on this difficulty',
  );
  await side.getByRole('button', { name: 'Compare with Auto' }).click();
  await expect(side.getByText('B · Auto inputs')).toBeVisible();
  await side.getByRole('button', { name: 'Search replays' }).click();
  await page.getByRole('checkbox', { name: 'Auto only' }).click();
  await page.getByLabel('Mode', { exact: true }).selectOption('1');
  const choose = page.getByRole('button', { name: 'Watch Auto as B · Kinu – Orbits 2 [Beyond]' });
  const dialog = page.getByRole('dialog', { name: 'Align replay B' });
  await choose.click();
  await expect(dialog.getByLabel('B offset (ms)')).toBeVisible();
  await dialog.getByRole('button', { name: 'Cancel', exact: true }).click();
  await choose.click();
  const waveform = dialog.getByRole('slider', { name: 'Drag waveform B' });
  await waveform.press('ArrowRight');
  await dialog.getByLabel('B offset (ms)').fill('250');
  await dialog.getByRole('button', { name: 'Apply offset' }).click();
  await expect(side.getByText('B · Auto inputs')).toBeVisible();
  await expect(side.getByRole('button', { name: /Align audio · B \+250 ms/ })).toBeVisible();
  await expect(button(page, 'Split view')).toHaveAttribute('aria-pressed', 'true');
  await button(page, 'Viewer options').click();
  await page.getByLabel('Timeline order').selectOption('kddk');
  await page.getByLabel('Recorded input layout').selectOption('drums');
  await page.getByRole('checkbox', { name: /Flash blue rims/ }).check();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('group', { name: /Inputs · 4 seconds/ })).toContainText('Rim L');
  await button(page, 'Swap A/B').click();
  await expect(side.getByRole('button', { name: /Align audio · B -250 ms/ })).toBeVisible();
});
test('float transport, event inspector and window mixer and rejoin them', async ({ page }) => {
  await open(page);
  const detach = async (name: string) => {
    const popup = page.waitForEvent('popup');
    await button(page, 'Pop out ' + name).click();
    const child = await popup;
    await expect(button(child, 'Dock ' + name)).toBeVisible();
    return child;
  };
  const inspector = await detach('event inspector');
  await expect(page.getByRole('complementary', { name: 'Replay inspector' })).toHaveCount(0);
  await expect(inspector.getByText('Recorded inputs', { exact: true })).toBeVisible();
  const t = await detach('replay timeline');
  await expect(seek(page)).toHaveCount(0);
  await seek(t).fill('10000');
  await expect(inspector.getByText(/00:10\.000/)).toBeVisible();
  await button(t, 'Dock replay timeline').click();
  await expect(seek(page)).toHaveValue('10000');
  await inspector.close();
  await expect(page.getByRole('complementary', { name: 'Replay inspector' })).toBeVisible();
  await button(page, 'Linked windows (0)').click();
  const mixer = await detach('linked windows');
  await expect(button(mixer, 'New window skin')).toBeVisible();
  await expect(button(page, 'New window skin')).toHaveCount(0);
  await button(page, 'Dock linked windows').click();
  await expect(button(page, 'New window skin')).toBeVisible();
});
test('mania speed hotkeys stay in the focused replay window', async ({ page }) => {
  await open(page, false, false, false, 3);
  const speed = (p: Page) => p.getByRole('slider', { name: 'Mania scroll speed' });
  await speed(page).fill('22');
  await page.locator('canvas').first().click();
  await page.keyboard.press('F4');
  await expect(speed(page)).toHaveValue('23');
  await button(page, 'Linked windows (0)').click();
  const popup = page.waitForEvent('popup');
  await button(page, 'Pop out replay').click();
  const child = await popup;
  await speed(child).fill('27');
  await child.locator('canvas').first().click();
  await child.keyboard.press('Control+Minus');
  await expect(speed(child)).toHaveValue('26');
  await child.keyboard.press('Control+Equal');
  await child.keyboard.press('F3');
  await expect(speed(child)).toHaveValue('26');
  await expect(speed(page)).toHaveValue('23');
  await child.close();
});

async function snapshot(page: Page, layout: string) {
  if (!capture) return;
  await page.evaluate(() => document.fonts.ready);
  await page.screenshot({
    path: capture + '/toolbox-' + layout + '.png',
    animations: 'disabled',
  });
}

async function paintColors(page: Page) {
  return page
    .locator('canvas[aria-label="Replay playfield"]')
    .evaluate((canvas: HTMLCanvasElement) => {
      const ctx = canvas.getContext('2d')!;
      const { data } = ctx.getImageData(0, 0, canvas.width, canvas.height);
      let green = false,
        violet = false;
      for (let i = 0; i < data.length; i += 4) {
        if (data[i + 3] !== 255) continue;
        if (data[i] === 0 && data[i + 1] === 255 && data[i + 2] === 0) green = true;
        if (data[i] === 255 && data[i + 1] === 0 && data[i + 2] === 255) violet = true;
      }
      return { green, violet };
    });
}

async function drop(page: Page, token: number, kind = 'replay') {
  const name =
    kind === 'replay' ? 'Try ' + token + '.osr' : kind === 'skin' ? 'Fresh.osk' : 'Summer';
  await page.evaluate((payload) => Reflect.get(window, 'dropFile')(payload), { token, kind, name });
  await expect(page.getByRole('dialog').getByText(name, { exact: true })).toBeVisible();
}
async function recordedCalls(page: Page) {
  return page.evaluate(() => Reflect.get(window, 'replayCalls') as string[]);
}

test('toolbox · browse all difficulties, watch Auto, return to an exact page and filter recordings', async ({
  page,
}) => {
  await open(page);
  await page.goto(viewerUrl);
  await page.reload();
  await button(page, 'Search replays').click();
  const show = page.getByRole('checkbox', { name: 'Auto only' });
  await show.click();
  await expect(page.getByLabel('Sort by', { exact: true })).toHaveCount(0);
  const search = page.getByRole('searchbox', { name: 'Search beatmaps' });
  await search.fill('Orbits');
  await button(page, 'Filters').click();
  await page.getByLabel('Game client').selectOption('stable');
  await page.getByLabel('Mode', { exact: true }).selectOption('0');
  await page.getByLabel('Collection', { exact: true }).selectOption('list-a');
  const row = (n: number) =>
    page.getByRole('button', {
      name: 'Watch Auto Kinu – Orbits ' + n + ' [Beyond]',
      exact: true,
    });
  await row(0).click();
  await expect(page.getByText(/This beatmap changed/)).toBeVisible();
  await button(page, 'Dismiss').click();
  await button(page, 'Refresh beatmaps').click();
  await expect.poll(() => recordedCalls(page)).toContain('music_refresh');
  await button(page, 'Next').click();
  await expect(row(24)).toBeVisible();
  const requests = (await recordedCalls(page)).filter((s) => s.startsWith('maps:'));
  expect(JSON.parse(requests.at(-1)!.slice(5))).toMatchObject({
    collection: 'list-a',
    collection_revision: 'v1',
    offset: 24,
    search: 'Orbits',
    mode: 0,
    kind: 'stable',
  });
  await snapshot(page, 'beatmaps');
  await row(24).click();
  await expect(page.getByText(/Auto preview · Generated inputs/).first()).toBeVisible();
  await expect(page.getByText('Auto inputs')).toBeVisible();
  await seek(page).fill('84510');
  await seek(page).fill('12400');
  await expect(seek(page)).toHaveValue('12400');
  await button(page, 'Next Auto frame').click();
  await expect(seek(page)).not.toHaveValue('12400');
  await snapshot(page, 'auto');
  await button(page, 'Search replays').click();
  await expect(search).toHaveValue('Orbits');
  await expect(search).toBeFocused();
  await expect(row(24)).toBeVisible();
  await expect(show).toBeChecked();
  await page.getByRole('button', { name: /Find recordings for Kinu – Orbits 24/ }).click();
  await expect(page.getByRole('searchbox', { name: 'Search attempts' })).toBeFocused();
  await expect(page.getByText('No matching local replays.')).toBeVisible();
  await button(page, 'Back to beatmaps').click();
  await expect(
    page.getByRole('button', { name: /Find recordings for Kinu – Orbits 24/ }),
  ).toBeFocused();
  await show.click();
  await expect.poll(() => recordedCalls(page)).toContain('scope:["list-a","v1"]');
  await button(page, 'Reset filters').click();
  await expect(page.getByRole('searchbox', { name: 'Search replays' })).toHaveValue('');
  await expect(page.getByLabel('Collection', { exact: true })).toHaveValue('');
});

test('toolbox · search survives Home and resets with keyboard focus', async ({ page }) => {
  await open(page);
  await button(page, 'Search replays').click();
  await checkSearchSession(page, 'Search replays');
});

test('toolbox · Auto only uses base values, pages independently and restores the picker', async ({
  page,
}) => {
  await open(page);
  await button(page, 'Search replays').click();
  const only = page.getByRole('checkbox', { name: 'Auto only' });
  await page.getByRole('searchbox', { name: 'Search replays' }).fill('Orbits ar>9 sr<=5');
  await only.check();
  const search = page.getByRole('searchbox', { name: 'Search beatmaps' });
  const latest = async () => {
    const request = (await recordedCalls(page)).filter((s) => s.startsWith('maps:')).at(-1);
    return request && JSON.parse(request.slice(5));
  };
  await expect(page.getByText(/3 skipped for missing base/)).toBeVisible();
  await expect(page.getByText(/25 difficulties/)).toBeVisible();
  await button(page, 'Next').click();
  const recordings = button(page, 'Find recordings for Kinu – Orbits 24 [Beyond]');
  await expect(recordings).toBeVisible();
  expect(await latest()).toMatchObject({
    search: 'Orbits',
    offset: 24,
    comparisons: [
      { field: 'ar', operator: '>', value: 9 },
      { field: 'stars', operator: '<=', value: 5 },
    ],
  });
  await recordings.click();
  await expect(page.getByRole('searchbox', { name: 'Search attempts' })).toHaveValue('');
  await button(page, 'Back to beatmaps').click();
  await expect(recordings).toBeFocused();
  await expect(search).toHaveValue('Orbits ar>9 sr<=5');
  await button(page, 'Filters').click();
  const ar = page.getByLabel('Approach rate (AR)');
  await ar.fill('>=8');
  await expect.poll(latest).toMatchObject({
    offset: 0,
    comparisons: [
      { field: 'stars', operator: '<=', value: 5 },
      { field: 'ar', operator: '>=', value: 8 },
    ],
  });
  await ar.press('Escape');
  await expect(button(page, 'Filters')).toBeFocused();
  await search.fill('Unindexed stars!=5');
  await expect(page.getByText(/4 skipped for missing base/)).toBeVisible();
  await expect(button(page, 'Next')).toHaveCount(0);
  await only.uncheck();
  await expect(page.getByRole('searchbox', { name: 'Search replays' })).toHaveValue(
    'Unindexed stars!=5',
  );
  await expect(page.getByText(/Played difficulty ·/)).toBeVisible();
});

test('toolbox · replay filters send played bounds separately and restore Auto after clearing', async ({
  page,
}) => {
  await open(page);
  await button(page, 'Search replays').click();
  const search = page.getByRole('searchbox', { name: 'Search replays' });
  const auto = page.getByLabel('Include Auto maps');
  await auto.check();
  await button(page, 'Filters').click();
  const panel = page.getByRole('region', { name: 'Filters' });
  const ar = panel.getByLabel('Approach rate (AR)');
  await search.fill('past ar>10 sr>=5');
  await expect(auto).toBeDisabled();
  await expect(ar).toHaveValue('>10');
  await expect(panel.getByLabel('Stars', { exact: true })).toHaveValue('>=5');
  const lastRequest = async () => {
    const raw = (await recordedCalls(page)).filter((c) => c.startsWith('recordings:')).at(-1);
    return raw ? JSON.parse(raw.slice('recordings:'.length)) : undefined;
  };
  await expect.poll(lastRequest).toMatchObject({
    query: 'past',
    offset: 0,
    comparisons: [
      { field: 'ar', operator: '>', value: 10 },
      { field: 'stars', operator: '>=', value: 5 },
    ],
  });
  await ar.fill('>10.3');
  await expect(search).toHaveValue('past sr>=5 ar>10.3');
  await ar.press('Escape');
  await expect(button(page, 'Filters')).toBeFocused();
  await expect(search).toHaveValue('past sr>=5 ar>10.3');
  await search.fill('past');
  await expect(auto).toBeEnabled();
  await expect(auto).toBeChecked();
  await expect.poll(async () => (await lastRequest())?.comparisons).toBeUndefined();
  await search.clear();
  await button(page, 'Filters').click();
  await button(page, 'DT / NC').click();
  await expect(auto).toBeDisabled();
  await expect.poll(lastRequest).toMatchObject({ mods: { values: ['DT'], strict: false } });
  await button(page, 'Strict match').click();
  await expect.poll(lastRequest).toMatchObject({ mods: { values: ['DT'], strict: true } });
  await button(page, 'Clear mods').click();
  await expect(auto).toBeChecked();
  await expect(auto).toBeEnabled();
  await ar.fill('>');
  await button(page, 'Reset filters').click();
  await expect(ar).toHaveValue('');
});

test('toolbox · full-history search filters, pages, and retains the selected source', async ({
  page,
}) => {
  await open(page);
  await button(page, 'Search replays').click();
  const search = page.getByRole('searchbox', { name: 'Search replays' });
  await page.keyboard.press('/');
  await expect(search).toBeFocused();
  await search.fill('slow');
  await expect
    .poll(async () => (await recordedCalls(page)).filter((c) => c === 'viewer_search').length)
    .toBeGreaterThanOrEqual(2);
  await search.fill('past');
  await page.getByLabel('Game client').selectOption('lazer');
  await page.getByLabel('Mode', { exact: true }).selectOption('0');
  await button(page, 'Filters').click();
  await page.getByLabel('Recordings', { exact: true }).selectOption('history');
  await expect(page.getByText('Kinu – Past A', { exact: true })).toBeVisible();
  await expect(page.getByText(/Some recordings may be missing/)).toBeVisible();
  await button(page, 'Next').click();
  await expect(page.getByText('Kinu – Past B', { exact: true })).toBeVisible();
  const sort = page.getByLabel('Sort by', { exact: true });
  await expect(sort).toHaveValue('date');
  await sort.selectOption('pp');
  await expect.poll(() => recordedCalls(page)).toContain('sort:{"by":"pp","ascending":false}:0');
  await expect(page.getByText('Kinu – Past A', { exact: true })).toBeVisible();
  await sort.selectOption('misses');
  await expect.poll(() => recordedCalls(page)).toContain('sort:{"by":"misses","ascending":true}:0');
  await button(page, 'Sort descending').click();
  await expect
    .poll(() => recordedCalls(page))
    .toContain('sort:{"by":"misses","ascending":false}:0');
  await button(page, 'Next').click();
  await expect
    .poll(() => recordedCalls(page))
    .toContain('sort:{"by":"misses","ascending":false}:287');
  await button(page, 'Previous').click();
  await page.getByRole('button', { name: /Watch Kinu – Past A/ }).click();
  await expect(page.getByText(/Played by Kira/)).toBeVisible();
  await button(page, 'Search replays').click();
  await expect(search).toHaveValue('past');
  await expect(sort).toHaveValue('misses');
  await expect(button(page, 'Sort ascending')).toBeVisible();
  await button(page, 'Clear search replays').click();
  await expect(search).toHaveValue('');
  await expect(search).toBeFocused();
});

test('toolbox · native offers require consent and preserve playback on cancel or failure', async ({
  page,
}) => {
  await open(page);
  await seek(page).fill('14321');
  await drop(page, 1);
  await expect(page.getByRole('dialog')).toHaveAccessibleName('Load replay?');
  expect(await recordedCalls(page)).not.toContain('viewer_drop');
  await page.keyboard.press('Escape');
  await expect.poll(() => recordedCalls(page)).toContain('discard:1');
  await expect(seek(page)).toHaveValue('14321');
  await drop(page, 2);
  await drop(page, 3);
  await button(page, 'Cancel').click();
  await expect.poll(() => recordedCalls(page)).toContain('discard:3');
  expect(await recordedCalls(page)).not.toContain('viewer_drop');
  await drop(page, 99);
  await button(page, 'Load replay').click();
  await expect(page.getByText(/This drop expired/)).toBeVisible();
  await expect(seek(page)).toHaveValue('14321');
  await button(page, 'Dismiss').click();
  await button(page, 'Compare').click();
  await drop(page, 4);
  await button(page, 'Load replay B').click();
  await expect(page.getByLabel(/^B · Kira/)).toBeVisible();
  await expect(seek(page)).toHaveValue('14321');
  await drop(page, 5, 'skin');
  expect(await recordedCalls(page)).not.toContain('viewer_skin_drop');
  await button(page, 'Apply skin').click();
  await expect(page.getByText(/Applied Summer/)).toBeVisible();
  await drop(page, 6, 'folder');
  await button(page, 'Apply skin').click();
  await expect.poll(() => recordedCalls(page)).toContain('skin:6');
  await expect(seek(page)).toHaveValue('14321');
  await expect(page.getByRole('combobox', { name: 'Skin' })).toHaveCount(0);
  await button(page, 'Change skins').click();
  const search = page.getByRole('searchbox', { name: 'Search skins' });
  await expect(search).toBeFocused();
  await expect(page.getByRole('button', { name: /Cloud · Artist · osu!stable/ })).toBeVisible();
  await page.getByLabel('Skins per page').selectOption('100');
  await page.getByLabel('Game client').selectOption('lazer');
  await search.fill('editor');
  await expect(page.getByRole('button', { name: /Summer · osu/ })).toHaveCount(0);
  await page.getByRole('button', { name: /Cloud · Map editor/ }).click();
  await expect(page.getByText(/Applied Cloud/)).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Cloud · osu!lazer' })).toBeVisible();
  await expect(page.getByRole('button', { name: /Cloud · Map editor/ })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await button(page, 'Back to viewer').click();
  await expect(seek(page)).toHaveValue('14321');
  await button(page, 'Skins').click();
  await expect(search).toHaveValue('editor');
  await expect(page.getByLabel('Game client')).toHaveValue('lazer');
  await expect(page.getByLabel('Skins per page')).toHaveValue('100');
  await page.reload();
  await expect(page.getByText('Cloud · osu!lazer', { exact: true })).toBeVisible();
  await button(page, 'Open replay').click();
  await expect(button(page, 'Change skins')).toHaveAttribute('title', /Cloud · osu!lazer/);
});
test('toolbox · ranked status retries and follows a revision across attempts and detached inspection', async ({
  page,
}) => {
  await open(page);
  await seek(page).fill('1875');
  const check = button(page, 'Check online');
  await check.click();
  await expect(page.getByText('Map status · Unavailable')).toBeVisible();
  await expect(page.getByText('≈1.0 pp · 0.0 UR')).toBeVisible();
  await button(page, 'Compare').click();
  await button(page, 'Open second replay').click();
  await expect(check).toHaveCount(2);
  await check.last().click();
  await expect(page.getByText('Map status · Ranked')).toHaveCount(2);
  await expect(check).toHaveCount(0);
  const finalLabels = await page.getByText(/^Recorded final · /).allTextContents();
  expect(finalLabels).toHaveLength(2);
  expect(finalLabels.every((text) => text.endsWith('No recorded PP'))).toBe(true);
  const popup = page.waitForEvent('popup');
  await button(page, 'Pop out event inspector').click();
  const detached = await popup;
  await expect(detached.getByText('Map status · Ranked')).toHaveCount(2);
  await expect(detached.getByText('≈1.0 pp · 0.0 UR')).toBeVisible();
  await expect(detached.getByText(/^Recorded final · /)).toHaveText(finalLabels);
  await expect(detached.getByText(/^Simulated · .*Estimate$/)).toHaveCount(2);
  await expect(detached.getByText('stable · emulated', { exact: true })).toHaveCount(2);
  if (process.env.TOURNEY_SHOTS)
    await detached.screenshot({ path: process.env.TOURNEY_SHOTS + '/toolbox-detached-finals.png' });
  await expect(seek(page)).toHaveValue('1875');
  expect((await recordedCalls(page)).filter((c) => c === 'viewer_ranked_status')).toHaveLength(2);
});

test('toolbox · study, theater and two attempts share one playhead', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await open(page);
  const position = seek(page);
  const inspector = page.getByRole('complementary', { name: 'Replay inspector' });
  const comparison = page.getByRole('complementary', { name: 'Replay comparison' });
  await expect(page.getByRole('link', { name: 'Back to Toolbox' })).toHaveCount(1);
  await expect(inspector).toBeVisible();
  await position.fill('1875');
  await expect(inspector.getByText('≈1.0 pp · 0.0 UR', { exact: true })).toBeVisible();
  await position.fill('1500');
  await expect(inspector.getByText('≈0.5 pp · — UR', { exact: true })).toBeVisible();
  await expect(inspector.getByText(/Simulated · .* points/)).toBeVisible();
  await position.fill('84375');
  await expect(inspector.getByText('Slider break', { exact: true })).toBeVisible();
  await expect(inspector.getByText(/225 ms ahead/)).toBeVisible();
  await expect(inspector.getByRole('button', { name: /Miss 2 ·/ })).toBeVisible();
  await expect(inspector.getByRole('button', { name: 'All' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect(inspector.getByRole('button', { name: 'K1' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect(inspector.getByText('X 181 · Y 206', { exact: true })).toBeVisible();
  await snapshot(page, 'A');
  const issueMarker = page
    .getByRole('region', { name: 'Replay timeline' })
    .getByRole('button', { name: /^Estimated slider break/ });
  await expect(issueMarker).toBeVisible();
  await button(page, 'Collapse timeline').click();
  await issueMarker.click();
  await expect(position).toHaveValue('84600');
  await button(page, 'Expand timeline').click();
  await position.fill('84375');
  await button(page, 'Breaks').click();
  await expect(inspector.getByText(/Slider break · 01:24.600/)).toBeVisible();
  await button(page, 'Misses').click();
  await expect(inspector.getByText('Miss 2 of 3')).toBeVisible();
  await button(page, 'Close inspector').click();
  await expect(inspector).toHaveCount(0);
  await expect(position).toHaveValue('84375');
  await snapshot(page, 'B');
  await position.press('ArrowRight');
  await expect(position).toHaveValue('84385');
  await button(page, 'Previous recorded frame').click();
  await expect(position).toHaveValue('84375');
  await button(page, 'Inspector').click();
  await button(page, 'Jump to event').click();
  await expect(position).toHaveValue('84600');
  await button(page, 'Loop section').click();
  await expect(position).toHaveValue('83100');
  await expect(button(page, 'Loop on')).toHaveAttribute('aria-pressed', 'true');
  await position.fill('84375');
  await button(page, 'Compare').click();
  // The quick picker can change the file button's position as matches arrive.
  await expect(
    comparison
      .getByRole('combobox', { name: 'Compare with' })
      .getByRole('option', { name: /^Kira/ }),
  ).toHaveCount(1);
  await button(page, 'Open second replay').click();
  await expect(comparison.getByText('B · Recorded inputs')).toBeVisible();
  await expect(page.getByRole('group', { name: 'B · K2', exact: true })).toBeVisible();
  await expect(position).toHaveValue('84375');
  await expect(button(page, 'Loop on')).toBeVisible();
  await button(page, 'Clear loop').click();
  await snapshot(page, 'C');

  const a = comparison.getByLabel(/^A · Nori/),
    b = comparison.getByLabel(/^B · Kira/);
  const originalB = await b.inputValue();
  await a.fill('#00ff00');
  await expect(b).toHaveValue(originalB);
  await b.fill('#ff00ff');
  await expect.poll(() => paintColors(page)).toEqual({ green: true, violet: true });
  await button(page, 'Compare').click();
  await expect.poll(() => paintColors(page)).toEqual({ green: true, violet: false });
  await button(page, 'Close inspector').click();
  await expect.poll(() => paintColors(page)).toEqual({ green: true, violet: false });
  await button(page, 'Compare').click();
  await expect.poll(() => paintColors(page)).toEqual({ green: true, violet: true });
  await expect(position).toHaveValue('84375');
  await button(page, 'Hide B').click();
  await expect.poll(() => paintColors(page)).toEqual({ green: true, violet: false });
  await button(page, 'Show B').click();
  await button(page, 'Replace replay B').click();
  await expect(page.getByText(/same difficulty and map revision/)).toBeVisible();
  await expect(position).toHaveValue('84375');
  await expect(a).toHaveValue('#00ff00');
  await expect(b).toHaveValue('#ff00ff');
  await button(page, 'Dismiss').click();
  await button(page, 'Swap A/B').click();
  await expect(comparison.getByLabel(/^A · Kira/)).toHaveValue('#ff00ff');
  await expect(position).toHaveValue('84375');
  await button(page, 'Swap A/B').click();
  await position.fill('120000');
  await expect(comparison.getByText('Replay ended')).toBeVisible();
  await button(page, 'Remove B').click();
  await expect(page.getByRole('button', { name: /Sample .* from desktop/ })).toHaveCount(0);
  await comparison.getByRole('combobox', { name: 'Compare with' }).selectOption('saved');
  await expect(b).toBeVisible();
  await expect(position).toHaveValue('120000');
  await button(page, 'Remove B').click();
  await comparison.getByRole('button', { name: 'Search replays' }).click();
  await page.getByRole('button', { name: /Split with A · Beyond/ }).click();
  await expect(b).toBeVisible();
  await expect(position).toHaveValue('120000');
  const calls = await page.evaluate(() => Reflect.get(window, 'replayCalls') as string[]);
  expect(calls.filter((c) => c === 'viewer_media/audio')).toHaveLength(1);
  expect(calls).not.toContain('viewer_online');
  expect(errors).toEqual([]);
});

test('View Replay opens the local score and Back restores its play details', async ({ page }) => {
  await open(page, false, {});
  const card = page.getByRole('button', { name: /Inspect Replay handoff/ }).first();
  await expect(card).toBeVisible();
  expect(await recordedCalls(page)).not.toContain('beatmap_details');
  await card.click();
  const modal = page.getByRole('dialog', { name: 'Play details' });
  await expect(modal).toContainText('9.0');
  await expect(modal).toContainText('3.5');
  await expect(modal).toContainText('140');
  await expect(modal).toContainText('160');
  await expect(modal).toContainText('6.22');
  await expect(modal).toContainText('Mods used · HD');
  await expect(modal).toContainText('Play rating (rosu-pp)');
  await expect(modal).toContainText('Play difficulty');
  await expect(modal).not.toContainText('5.11');
  await expect(modal).not.toContainText('SS PP');
  expect(await recordedCalls(page)).toContain('detail:' + 'a'.repeat(32));
  await modal.getByRole('button', { name: 'View Replay' }).click();
  await expect(seek(page)).toBeVisible();
  await expect(modal).toHaveCount(0);
  const calls = await recordedCalls(page);
  expect(calls).toContain('watch:watch-this');
  expect(calls).not.toContain('score_online_replay');
  expect(calls).not.toContain('viewer_online');
  await page.goBack();
  await expect(modal).toContainText('Replay handoff');
});

test('Score map keeps the selected play and camera when returning from Replay Viewer', async ({
  page,
}) => {
  await open(page, false, {});
  await button(page, 'Score map').click();
  const search = page.getByRole('searchbox', { name: 'Search score map' });
  await search.fill('Replay handoff');
  const selected = page.getByRole('article').filter({ hasText: 'Replay handoff' });
  await expect(selected).toBeVisible();
  await button(page, 'Zoom in').click();
  const zoom = page.getByRole('main').getByText(/^\d+%$/);
  await expect(zoom).not.toHaveText('100%');
  const level = await zoom.innerText();
  await selected.getByRole('button', { name: 'Play details' }).click();
  const modal = page.getByRole('dialog', { name: 'Play details' });
  await modal.getByRole('button', { name: 'View Replay' }).click();
  await expect(seek(page)).toBeVisible();
  expect(await recordedCalls(page)).toContain('watch:watch-this');
  await page.goBack();
  await expect(modal).toContainText('Replay handoff');
  await page.keyboard.press('Escape');
  await expect(modal).toBeHidden();
  await expect(search).toHaveValue('Replay handoff');
  await expect(selected).toBeVisible();
  await expect(zoom).toHaveText(level);
});

test('View Replay uses the explicit online check when no local recording is available', async ({
  page,
}) => {
  await open(page, false, { local: false });
  const card = page.getByRole('button', { name: /Inspect Replay handoff/ }).first();
  await card.click();
  const modal = page.getByRole('dialog', { name: 'Play details' });
  const view = modal.getByRole('button', { name: 'View Replay' });
  await expect(modal).toContainText('No local replay');
  await expect(view).toBeDisabled();
  expect(await recordedCalls(page)).not.toContain('score_online_replay');
  await modal.getByRole('button', { name: 'Check online' }).click();
  await view.click();
  await expect(seek(page)).toBeVisible();
  const calls = await recordedCalls(page);
  expect(calls).toContain('check:watch-this');
  expect(calls).toContain('online:watch-this');
  expect(calls).not.toContain('watch:watch-this');
});

test('recorded visibility mods, numeric dim and the effects preview use live viewer state', async ({
  page,
}) => {
  await open(page, false, false, false, 0, false, true);
  await seek(page).fill('84375');
  const canvas = page.locator('canvas[aria-label="Replay playfield"]');
  const pixels = () => canvas.evaluate((el: HTMLCanvasElement) => el.toDataURL());
  const fl = button(page, 'Flashlight visuals'),
    hd = button(page, 'Hidden visuals');
  await expect(fl).toHaveAttribute('aria-pressed', 'true');
  await expect(hd).toHaveAttribute('aria-pressed', 'true');
  await expect(seek(page)).toHaveValue('84375');
  // The paused playfield is transparent outside the objects until Flashlight shades it.
  await expect
    .poll(() =>
      canvas.evaluate((el: HTMLCanvasElement) =>
        Array.from(el.getContext('2d')!.getImageData(el.width - 4, el.height - 4, 1, 1).data),
      ),
    )
    .toEqual([0, 0, 0, 255]);
  const initial = await pixels();
  await fl.click();
  await expect(fl).toHaveAttribute('aria-pressed', 'false');
  await expect.poll(async () => (await pixels()) !== initial).toBe(true);
  await fl.click();
  await expect(fl).toHaveAttribute('aria-pressed', 'true');
  await expect.poll(async () => (await pixels()) === initial).toBe(true);
  await hd.click();
  await expect(hd).toHaveAttribute('aria-pressed', 'false');
  await expect(seek(page)).toHaveValue('84375');
  await button(page, 'Viewer options').click();
  const modal = page.getByRole('dialog');
  await expect(modal.getByRole('checkbox', { name: /Hidden|Flashlight/ })).toHaveCount(0);
  const quality = modal.getByLabel('Render quality');
  await quality.selectOption('0.5');
  await expect
    .poll(() => canvas.evaluate((el: HTMLCanvasElement) => Math.abs(el.clientWidth - 2 * el.width)))
    .toBeLessThanOrEqual(1);
  const dim = modal.getByRole('slider', { name: 'Background dim' });
  const number = modal.getByRole('spinbutton', { name: 'Background dim percentage' });
  await number.fill('83');
  await expect(dim).toHaveValue('0.83');
  await number.fill('103');
  await number.press('Enter');
  await expect(dim).toHaveValue('1');
  await dim.fill('0');
  await expect(number).toHaveValue('0');
  await number.fill('');
  await number.blur();
  await expect(number).toHaveValue('0');
  await dim.fill('0.42');
  await expect(modal.getByRole('checkbox', { name: 'Flying notes' })).toHaveCount(0);
  await modal.getByRole('checkbox', { name: 'Cursor trails' }).uncheck();
  await modal.getByRole('slider', { name: 'Cursor size' }).fill('1.25');
  await modal.getByRole('slider', { name: 'Hitsounds' }).fill('0');
  await expect(button(page, 'Test hit')).toBeDisabled();
  await modal.getByRole('slider', { name: 'Hitsounds' }).fill('0.25');
  await button(page, 'Test hit').click();
  await expect(modal.getByText(/Built-in hitsound/)).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(button(page, 'Open replay')).toHaveCount(0);
  await button(page, 'Search replays').click();
  await button(page, 'Open replay').click();
  await expect(hd).toHaveCount(0);
  await expect(fl).toHaveCount(0);
  await page.reload();
  await button(page, 'Open replay').click();
  await expect(hd).toHaveAttribute('aria-pressed', 'true');
  await button(page, 'Viewer options').click();
  await expect(number).toHaveValue('42');
  await expect(modal.getByRole('checkbox', { name: 'Cursor trails' })).not.toBeChecked();
  await expect(modal.getByRole('slider', { name: 'Cursor size' })).toHaveValue('1.25');
  await expect(quality).toHaveValue('0.5');
  await page.setViewportSize({ width: 420, height: 710 });
  expect(await modal.evaluate((el) => el.scrollWidth <= el.clientWidth + 1)).toBeTruthy();
  await snapshot(page, 'options-compact');
});

test('audio analysis is opt-in, cached, and shared with an online comparison', async ({ page }) => {
  await open(page, false, false, true);
  const count = () =>
    page.evaluate(
      () =>
        (Reflect.get(window, 'replayCalls') as string[]).filter((k) => k === 'viewer_waveform')
          .length,
    );
  await seek(page).fill('600');
  expect(await count()).toBe(0);
  for (const show of [true, false, true]) {
    await button(page, 'Viewer options').click();
    await button(page, show ? 'Show audio waveform' : 'Show object density').click();
    await expect(page.getByText(show ? /Waveform ·/ : /Object density ·/)).toBeVisible();
  }
  await button(page, 'Compare').click();
  await button(page, 'Score link').click();
  const dialog = page.getByRole('dialog');
  const padding = await dialog.evaluate((el) => {
    const body = el.getBoundingClientRect();
    const field = el.querySelector('input')!.getBoundingClientRect();
    const submit = [...el.querySelectorAll('button')]
      .find((b) => b.textContent?.includes('Load replay'))!
      .getBoundingClientRect();
    return [field.left - body.left, body.right - field.right, body.bottom - submit.bottom];
  });
  expect(padding.every((n) => n >= 15 && n <= 19)).toBe(true);
  await snapshot(page, 'score-link');
  await button(page, 'Cancel').click();
  await button(page, 'Score link').click();
  await page.getByLabel('osu! score URL').fill('https://osu.ppy.sh/scores/1234');
  await button(page, 'Load replay').click();
  await expect(page.getByLabel(/^B · Kira/)).toBeVisible();
  await expect(seek(page)).toHaveValue('600');
  expect(await count()).toBe(1);
});

test('a completed export index resets the page and manual refresh runs once', async ({ page }) => {
  await open(page);
  await button(page, 'Search replays').click();
  await page.getByRole('searchbox', { name: 'Search replays' }).fill('inventory');
  await expect(page.getByText(/Finding exported files/)).toBeVisible();
  await button(page, 'Next').click();
  await expect(page.getByText('Kinu – Signed export')).toBeVisible();
  await expect(page.getByText(/Finding exported files/)).toHaveCount(0);
  await button(page, 'Filters').click();
  await button(page, 'Refresh').click();
  await expect
    .poll(async () => (await recordedCalls(page)).filter((c) => c === 'forced').length)
    .toBe(1);
});

test('a confirmed skin before playback is applied and restored after restart', async ({ page }) => {
  await open(page);
  await page.reload();
  await expect(button(page, 'Open replay')).toBeVisible();
  await drop(page, 22, 'skin');
  await button(page, 'Apply skin').click();
  await expect(page.getByText(/Applied Summer/)).toBeVisible();
  await button(page, 'Open replay').click();
  const active = button(page, 'Change skins');
  await expect(seek(page)).toBeVisible();
  await expect(active).toHaveAttribute('title', /Summer/);
  const mania = await page.context().newPage();
  await open(mania, false, false, false, 3);
  await expect(seek(mania)).toBeVisible();
  await expect(button(mania, 'Change skins')).toHaveAttribute('title', /Toolbox Default/);
  await button(mania, 'Change skins').click();
  await button(mania, 'Mint').click();
  await button(mania, 'Back to viewer').click();
  await expect(button(mania, 'Change skins')).toHaveAttribute('title', /Mint/);
  await page.reload();
  await button(page, 'Open replay').click();
  await expect(seek(page)).toBeVisible();
  await expect(active).toHaveAttribute('title', /Summer/);
  await mania.reload();
  await button(mania, 'Open replay').click();
  await expect(seek(mania)).toBeVisible();
  await expect(button(mania, 'Change skins')).toHaveAttribute('title', /Mint/);
  await mania.close();
});

test('missing revision recovery, playback scrubbing and local preferences', async ({ page }) => {
  await open(page, true);
  const position = seek(page);
  await expect(page.getByText('a'.repeat(32))).toBeVisible();
  await button(page, 'Locate beatmap').click();
  await expect(page.getByText('That file has a different map revision.')).toBeVisible();
  await expect(position).toHaveCount(0);
  await button(page, 'Locate beatmap').click();
  await expect(position).toBeVisible();
  const timeline = page.getByRole('region', { name: 'Replay timeline' });
  await timeline.getByRole('button', { name: 'Play', exact: true }).click();
  await expect.poll(async () => Number(await position.inputValue())).toBeGreaterThan(0);
  await position.scrollIntoViewIfNeeded();
  const bounds = await position.boundingBox();
  if (!bounds) throw Error('Missing replay seek control');
  const y = bounds.y + bounds.height / 3;
  await page.mouse.move(bounds.x + bounds.width * 0.3, y);
  await page.mouse.down();
  await page.mouse.move(bounds.x + bounds.width * 0.6, y, { steps: 4 });
  await expect(timeline.getByRole('button', { name: 'Play', exact: true })).toBeVisible();
  expect(Number(await position.inputValue())).toBeGreaterThan(100000);
  await page.mouse.up();
  await timeline.getByRole('button', { name: 'Pause', exact: true }).click();
  await button(page, 'Viewer options').click();
  await page.getByLabel('Jump to time').fill('1:24.375');
  await button(page, 'Go').click();
  await expect(position).toHaveValue('84375');
  await button(page, 'Viewer options').click();
  await page.getByLabel('Bookmark note').fill('Bridge');
  await button(page, 'Bookmark').click();
  await position.fill('0');
  await button(page, 'Bookmarks').click();
  await button(page, '01:24.375 · Bridge').click();
  await expect(position).toHaveValue('84375');
  await button(page, 'Skins').click();
  await button(page, 'Import .osk').click();
  await expect(page.getByText(/Papaya · 1 combo/)).toBeVisible();
  await button(page, 'Back to viewer').click();
  await expect(button(page, 'Change skins')).toHaveAttribute('title', /Papaya/);
  await expect(position).toHaveValue('84375');
  await page.setViewportSize({ width: 480, height: 820 });
  await expect(position).toBeVisible();
  await page.getByRole('main').focus();
  await page.keyboard.press('ArrowRight');
  await expect(position).toHaveValue('85375');
  await button(page, 'Open navigation').click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.keyboard.press('ArrowLeft');
  await expect(position).toHaveValue('85375');
  await page.keyboard.press('Escape');
  await expect
    .poll(() => page.evaluate(() => document.documentElement.scrollWidth))
    .toBeLessThanOrEqual(480);
});

test('toolbox · live Auto is reversible, even across a failed recording end', async ({ page }) => {
  await open(page, false, false, true, 0, true);
  const position = seek(page);
  await position.fill('15000');
  await button(page, 'Set A').click();
  await position.fill('22000');
  await button(page, 'Set B').click();
  await button(page, 'Loop off').click();
  await button(page, 'Watch Auto').click();
  await expect(position).toHaveValue('15000');
  await expect(button(page, 'Loop on')).toBeVisible();
  await button(page, 'Return to replay').click();
  await expect(position).toHaveValue('15000');
  await button(page, 'Clear loop').click();
  await button(page, 'Play').click();
  await page.keyboard.press('v');
  await expect(button(page, 'Return to replay')).toBeVisible();
  await expect.poll(async () => Number(await position.inputValue())).toBeGreaterThan(15000);
  await page.keyboard.press('v');
  await expect(button(page, 'Watch Auto')).toBeVisible();
  await button(page, 'Pause').click();
  const end = await position.getAttribute('max');
  await button(page, 'Watch Auto').click();
  await position.fill('120000');
  await button(page, 'Return to replay').click();
  await expect(position).toHaveValue(end!);
  await expect(button(page, 'Play')).toBeVisible();
  await expect(page.getByText(/Playback paused at the last available frame/)).toBeVisible();
  expect((await recordedCalls(page)).filter((x) => x === 'viewer_media/audio')).toHaveLength(1);
});

for (const [mode, grades] of [
  ['351× 300', '17× 100', '0× 50'],
  ['351× 300', '17× 150'],
  ['351× fruits', '17× droplets', '0× tiny droplets', '4× tiny droplet misses'],
  ['293× MAX', '351× 300', '4× 200', '17× 100', '0× 50'],
].entries()) {
  test(
    'replay search · saved mode ' + mode + ' grades, misses and achieved combo before loading',
    async ({ page }) => {
      await open(page, false, false, false, mode);
      await button(page, 'Search replays').click();
      const row = page.getByRole('region', { name: 'Search results' }).getByRole('article');
      for (const grade of [...grades, '3× Miss', 'Highest combo 512×']) {
        await expect(row).toContainText(grade);
      }
      if (mode === 1) await expect(row).not.toContainText('0× 50');
      await expect(row).toContainText(mode === 0 ? 'OD 9.1' : mode === 1 ? 'OD 10.2' : 'OD 7.0');
      await expect(row).toContainText('HP 3.5');
      if (mode === 1 || mode === 3) {
        await expect(row.getByText('CS', { exact: true })).toHaveCount(0);
        await expect(row.getByText('AR', { exact: true })).toHaveCount(0);
      }
      if (mode === 3) await expect(row).toContainText('Keys 5K');
      expect((await recordedCalls(page)).filter((c) => c === 'viewer_open')).toHaveLength(1);
      await button(page, 'Back to viewer').click();
      await button(page, 'Compare').click();
      const option = page
        .getByRole('combobox', { name: 'Compare with' })
        .locator('option[value=saved]');
      await expect(option).toContainText(grades[0]!);
      await expect(option).toContainText('Highest combo 512×');
      await expect(option).toContainText('300.3 pp');
      await expect(option).toContainText('97.44%');
      await page.getByRole('combobox', { name: 'Compare with' }).selectOption('saved');
      await expect(page.getByLabel(/^B · Kira/)).toBeVisible();
    },
  );
}

test('toolbox · comparison roster, markers and skin shortcuts', async ({ page }) => {
  await open(page);
  await button(page, 'Compare').click();
  await button(page, 'Open second replay').click();
  await seek(page).fill('25000');
  await page.getByLabel('Comparison misses', { exact: true }).check();
  await page.getByLabel('Tint misses', { exact: true }).check();
  const rail = page.getByRole('region', { name: 'Replay timeline' });
  await page.getByLabel('A misses', { exact: true }).uncheck();
  await expect(rail.getByRole('button', { name: /miss .* · b · kira/i }).first()).toBeVisible();
  await page.getByLabel('A misses', { exact: true }).check();
  await snapshot(page, 'roster');
  await button(page, 'Hide players · 2/10').click();
  await button(page, 'Manage comparison skins').click();
  await expect(button(page, 'Skin for A')).toBeFocused();
  await expect(button(page, 'Skin for B')).toBeVisible();
  await snapshot(page, 'skins');
  await button(page, 'Back to viewer').click();
  await expect(button(page, 'Show players · 2/10')).toBeVisible();
  await button(page, 'Show players · 2/10').click();
  await button(page, 'Remove B · Kira').click();
  await expect(button(page, 'Hide players · 1/10')).toBeVisible();
});
test('toolbox · dense Auto input lanes repaint after seeking and resizing', async ({ page }) => {
  await open(page);
  await button(page, 'Search replays').click();
  await page.getByRole('checkbox', { name: 'Auto only' }).check();
  await page
    .getByRole('button', { name: 'Watch Auto Kinu – Orbits 3 [Beyond]', exact: true })
    .click();
  await expect(page.getByText(/Auto preview · Generated inputs/).first()).toBeVisible();
  const history = page.getByRole('group', { name: 'Inputs · 4 seconds' }).first();
  const bars = history.locator('canvas');
  await seek(page).fill('25000');
  await expect(bars).toHaveCount(2);
  const ink = () =>
    bars.first().evaluate((node: HTMLCanvasElement) => {
      const row = node
        .getContext('2d')!
        .getImageData(0, Math.floor(node.height / 2), node.width, 1).data;
      return row.findIndex((v, i) => i % 4 === 3 && v > 0) / (4 * node.width);
    });
  await expect.poll(ink).toBeCloseTo(0.5, 1);
  await seek(page).fill('26000');
  await expect.poll(ink).toBeCloseTo(0.25, 1);
  // Resize the track even when the host uses a fixed-width inspector.
  const expected = await bars.first().evaluate((node: HTMLCanvasElement) => {
    node.parentElement!.style.width = '75%';
    return Math.round(node.getBoundingClientRect().width * devicePixelRatio);
  });
  await expect(bars.first()).toHaveAttribute('width', String(expected));
  await expect.poll(ink).toBeCloseTo(0.25, 1);
  await seek(page).fill('10000');
  await expect(bars).toHaveCount(0);
  await seek(page).fill('25000');
  await expect.poll(ink).toBeCloseTo(0.5, 1);
});
test('toolbox · Flying notes remembers the taiko viewer preference', async ({ page }) => {
  await open(page, false, false, false, 1);
  await button(page, 'Viewer options').click();
  const flight = page.getByRole('checkbox', { name: 'Flying notes' });
  await expect(flight).toBeChecked();
  await flight.press('Space');
  await expect(flight).not.toBeChecked();
  await page.reload();
  await button(page, 'Open replay').click();
  await button(page, 'Viewer options').click();
  await expect(flight).not.toBeChecked();
  await flight.check();
});

test('toolbox · single replay shows recorded taiko holds before Compare', async ({ page }) => {
  await open(page, false, false, false, 1);
  const history = page
    .getByRole('complementary', { name: 'Replay inspector' })
    .getByRole('group', { name: 'Inputs · 4 seconds' });
  await expect(history).toBeVisible();
  await seek(page).fill('25000');
  for (const label of ['Don L', 'Don R', 'Rim L', 'Rim R'])
    await expect(history.getByRole('group', { name: label, exact: true })).toBeInViewport({
      ratio: 1,
    });
  await expect(history.locator('i[style*="width"]').first()).toBeVisible();
  await snapshot(page, 'taiko-holds');
  const bar = (label: string) =>
    history
      .getByRole('group', { name: 'A · ' + label, exact: true })
      .locator('i')
      .first();
  const original = await bar('Don L').evaluate((el) => getComputedStyle(el).backgroundColor);
  const colors = page.getByRole('checkbox', { name: /Flash blue rims/ });
  await button(page, 'Viewer options').click();
  await page.getByLabel('Timeline order').selectOption('kddk');
  await colors.check();
  await page.keyboard.press('Escape');
  for (const side of ['L', 'R']) {
    await expect(bar('Rim ' + side)).toHaveCSS('background-color', 'rgb(85, 186, 250)');
    await expect(bar('Don ' + side)).toHaveCSS('background-color', 'rgb(255, 137, 69)');
  }
  await expect(history.locator('i').first()).toHaveCSS('background-color', original);
  await button(page, 'Viewer options').click();
  await colors.uncheck();
  await page.keyboard.press('Escape');
  await expect(bar('Rim L')).toHaveCSS('background-color', original);
  await expect(bar('Don R')).toHaveCSS('background-color', original);
  await button(page, 'Float recorded inputs').click();
  const move = button(page, 'Move recorded inputs');
  await expect(move).toBeFocused();
  await expect(history).toHaveCount(0);
  const start = await move.boundingBox();
  await move.press('Shift+ArrowLeft');
  await expect.poll(async () => (await move.boundingBox())!.x).toBeLessThan(start!.x);
  await move.hover();
  await page.mouse.down();
  await page.mouse.move(12, 940, { steps: 8 });
  await page.mouse.up();
  await expect.poll(async () => (await move.boundingBox())!.x).toBeLessThan(20);
  await move.hover();
  await page.mouse.down();
  await page.mouse.move(1330, 660, { steps: 8 });
  await page.mouse.up();
  const field = await page.getByLabel('Replay playfield').boundingBox();
  await expect
    .poll(async () => (await move.boundingBox())!.x)
    .toBeGreaterThan(field!.x + field!.width);
  await snapshot(page, 'floating');
  await button(page, 'Full screen').click();
  await expect(move).toBeVisible();
  await button(page, 'Exit full screen').click();
  await button(page, 'Dock recorded inputs').click();
  await expect(history).toBeVisible();
  const hold = history.locator('i[style*="width"]').first();
  const before = await hold.getAttribute('style');
  await seek(page).fill('25040');
  await expect(hold).not.toHaveAttribute('style', before!);
  await button(page, 'Viewer options').click();
  await page
    .getByRole('checkbox', { name: 'Show input hold history in the main viewer' })
    .uncheck();
  await page.keyboard.press('Escape');
  await expect(history).toHaveCount(0);
  expect(await page.evaluate(() => localStorage.getItem('replay.inputHistory'))).toBe('false');
  await button(page, 'Compare').click();
  await expect(
    page
      .getByRole('region', { name: 'Replay timeline' })
      .getByRole('group', { name: 'Inputs · 4 seconds' }),
  ).toBeVisible();
});

test('taiko · four paired input rows fit without scrolling and the compact playhead retains misses', async ({
  page,
}) => {
  await open(page, false, false, false, 1);
  await button(page, 'Compare').click();
  await button(page, 'Open second replay').click();
  const timeline = page.getByRole('region', { name: 'Replay timeline' });
  const inputs = timeline.getByRole('group', { name: 'Inputs · 4 seconds' });
  const position = seek(page);
  await position.fill('25000');
  for (const label of ['Don L', 'Rim L', 'Don R', 'Rim R']) {
    const row = inputs.getByRole('group', { name: label, exact: true });
    await expect(inputs.getByText(label, { exact: true })).toHaveCount(1);
    const top = await row.getByRole('group', { name: 'A · ' + label }).boundingBox();
    const bottom = await row.getByRole('group', { name: 'B · ' + label }).boundingBox();
    expect(top!.y + top!.height).toBeCloseTo(bottom!.y, 1);
  }
  await expect(inputs.getByRole('group', { name: /^A ·/ })).toHaveCount(4);
  await expect(inputs.getByRole('group', { name: /^B ·/ })).toHaveCount(4);
  expect(await inputs.evaluate((e) => e.scrollHeight <= e.clientHeight)).toBe(true);
  const initial = (await timeline.boundingBox())!.height;
  expect(await timeline.evaluate((e) => e.getBoundingClientRect().bottom <= innerHeight)).toBe(
    true,
  );
  const misses = timeline.getByRole('button', { name: /^Estimated miss/ });
  const count = await misses.count();
  expect(count).toBeGreaterThan(0);
  await button(page, 'Collapse timeline').click();
  await expect(button(page, 'Expand timeline')).toHaveAttribute('aria-expanded', 'false');
  expect((await timeline.boundingBox())!.height).toBeLessThan(initial - 40);
  await expect(position).toHaveValue('25000');
  await expect(misses).toHaveCount(count);
  await misses.last().click();
  await expect(misses.last()).toHaveAttribute('aria-pressed', 'true');
  const grouped = timeline.getByRole('button', { name: /cycle through/ }).first();
  await position.fill('25000');
  await grouped.click();
  await expect(position).toHaveValue('38250');
  await grouped.click();
  await expect(position).toHaveValue('38625');
  await position.fill('25000');
  await position.press('ArrowRight');
  await expect(position).toHaveValue('25010');
  await position.scrollIntoViewIfNeeded();
  const rail = (await position.boundingBox())!;
  await page.mouse.move(rail.x + rail.width * 0.2, rail.y + 10);
  await page.mouse.down();
  await page.mouse.move(rail.x + rail.width * 0.6, rail.y + 10, { steps: 4 });
  await page.mouse.up();
  expect(Number(await position.inputValue())).toBeGreaterThan(100000);
  await snapshot(page, 'taiko-compact');
  await button(page, 'Hide B').click();
  await expect(inputs.getByRole('group', { name: /^B ·/ })).toHaveCount(0);
  await button(page, 'Show B').click();
  await page.setViewportSize({ width: 550, height: 640 });
  expect(
    await inputs.evaluate(
      (e) => e.scrollHeight <= e.clientHeight && e.scrollWidth <= e.clientWidth,
    ),
  ).toBe(true);
  await page.reload();
  await button(page, 'Open replay').click();
  await button(page, 'Expand timeline').click();
  await expect(button(page, 'Collapse timeline')).toHaveAttribute('aria-expanded', 'true');
});

for (const [mode, name] of ['standard', 'taiko', 'catch', 'mania'].entries()) {
  test(
    name + ' · paired playfields, per-slot Auto and a longer second recording',
    async ({ page }) => {
      await open(page, false, false, false, mode, true);
      await button(page, 'Compare').click();
      await button(page, 'Open second replay').click();
      const split = mode === 1 || mode === 3;
      await expect(button(page, split ? 'Split view' : 'Overlay')).toHaveAttribute(
        'aria-pressed',
        'true',
      );
      await button(page, 'Split view').click();
      const position = seek(page);
      await position.fill('25000');
      await page
        .getByRole('slider', { name: mode === 1 ? 'Lane divider' : 'View divider' })
        .fill('0.6');
      await button(page, 'Auto for B').click();
      await expect(page.getByText('B · Auto inputs')).toBeVisible();
      await button(page, 'Watch Auto').click();
      await button(page, 'Swap A/B').click();
      await button(page, 'Restore B').click();
      await expect(page.getByLabel(/^B · Nori/)).toBeVisible();
      await button(page, 'Return to replay').click();
      await expect(page.getByLabel(/^A · Kira/)).toBeVisible();
      await expect(position).toHaveValue('25000');
      await button(page, 'Swap A/B').click();
      await position.fill('77000');
      await expect(page.getByText('Replay ended', { exact: true })).toBeVisible();
      await expect(position).toHaveValue('77000');
      await button(page, 'Watch Auto').click();
      await button(page, 'Return to replay').click();
      await expect(position).toHaveValue('77000');
      if (mode === 3) {
        await expect(button(page, 'Overlay')).toBeDisabled();
        await expect(page.getByRole('slider', { name: 'Second mania scroll speed' })).toBeVisible();
      } else await button(page, 'Overlay').click();
      await button(page, 'Remove B').click();
      expect(Number(await position.inputValue())).toBeLessThanOrEqual(60000);
      expect((await recordedCalls(page)).filter((x) => x === 'viewer_media/audio')).toHaveLength(1);
    },
  );
}
test('performance overlay and profiler follow live previews and release them on close', async ({
  page,
}) => {
  await open(page);
  const overlay = (win: Page) => win.getByRole('complementary', { name: 'Performance overlay' });
  const enabled = page.getByRole('checkbox', { name: 'Show performance overlay' });
  await expect(overlay(page)).toHaveCount(0);
  expect(await recordedCalls(page)).not.toContain('performance_sample');
  await button(page, 'Linked windows (0)').click();
  const popup = page.waitForEvent('popup');
  await button(page, 'Pop out replay').click();
  const child = await popup;
  await expect(button(child, 'Window skin')).toBeVisible();
  await button(page, 'Global Settings').click();
  await enabled.click();
  await button(page, 'Customize overlay').click();
  await button(page, 'Detailed').click();
  await page.getByLabel('Corner', { exact: true }).selectOption('tl');
  await page.getByLabel('Text size', { exact: true }).selectOption('16');
  await expect(overlay(child)).toHaveCSS('font-size', '16px');
  await expect(overlay(child)).toHaveCSS('pointer-events', 'none');
  await expect(overlay(page)).toContainText('128.0 MiB');
  await expect(overlay(page)).toContainText('512.0 MiB');
  await expect(overlay(child)).not.toContainText('Host RAM');
  await expect(overlay(child)).toContainText('Renderer · Canvas 2D');
  await button(page, 'Compact').click();
  await expect(overlay(child)).toContainText('Renderer · Canvas 2D');
  await button(page, 'Detailed').click();
  await expect(overlay(page)).toContainText(/Previews\s+1/);
  await button(page, 'Start recording').click();
  await button(page, 'Search replays').click();
  await page.getByRole('searchbox', { name: 'Search replays' }).fill('stats');
  await expect(
    page.getByRole('region', { name: 'Search results' }).getByRole('article'),
  ).toHaveCount(3);
  await button(page, 'Global Settings').click();
  await page.getByRole('button', { name: /Stop recording · 2[0-7] s/ }).click();
  await expect(page.getByText(/Last capture ·/)).toBeVisible();
  await page.getByLabel('Profile metric', { exact: true }).selectOption('commit');
  await expect(page.getByText('Selected · 512.0 MiB')).toBeVisible();
  await expect(page.getByText(/Longest operations · .*Replay search/)).toBeVisible();
  await page.getByRole('slider', { name: 'Profile sample' }).press('End');
  await expect(page.getByText(/^Preview 1 · /)).toBeVisible();
  await child.close();
  await expect(overlay(page)).toContainText(/Previews\s+0/);
  await page.reload();
  await expect(overlay(page)).toHaveCSS('font-size', '16px');
  await button(page, 'Global Settings').click();
  await enabled.click();
  await expect(overlay(page)).toHaveCount(0);
});

test('linked skins search names, authors and clients without committing until selected', async ({
  page,
}) => {
  await open(page);
  await button(page, 'Linked windows (0)').click();
  const target = button(page, 'New window skin');
  await target.click();
  const search = page.getByRole('searchbox', { name: 'Search skins' });
  await expect(search).toBeFocused();
  await search.fill('no skin');
  await expect(page.getByText(/No matches\. Try/)).toBeVisible();
  await search.press('Escape');
  await expect(target).toContainText('Follow current skin');
  await target.click();
  await expect(search).toHaveValue('no skin');
  await search.fill('Cloud');
  const client = page.getByLabel('Game client', { exact: true });
  await client.selectOption('lazer');
  await expect(page.getByRole('button', { name: /Cloud · osu!stable/ })).toHaveCount(0);
  await expect(page.getByRole('button', { name: /Cloud · osu!lazer/ })).toBeVisible();
  await search.press('Escape');
  await target.click();
  await expect(search).toHaveValue('Cloud');
  await expect(client).toHaveValue('lazer');
  await client.selectOption('');
  await search.fill('CLOUD editor lazer');
  await expect(page.getByRole('button', { name: /Cloud · osu!stable/ })).toHaveCount(0);
  await search.press('Enter');
  await expect(target).toContainText('Cloud · osu!lazer');
  await expect(button(page, 'Linked windows (0)')).toBeVisible();
  await target.click();
  await search.fill('artist stable');
  await search.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(target).toContainText('Cloud · osu!stable');
  await button(page, 'Linked windows').click();
  await button(page, 'Skin for A').click();
  const slot = page.getByRole('searchbox', { name: 'Search skins for A' });
  await expect(slot).toHaveValue('artist stable');
  await client.selectOption('stable');
  await slot.press('Escape');
  await button(page, 'Back to viewer').click();
  await button(page, 'Linked windows (0)').click();
  await target.click();
  await expect(client).toHaveValue('stable');
  await expect(search).toHaveValue('artist stable');
  await search.press('Escape');
  await expect(target).toContainText('Cloud · osu!stable');
});

test('replacing the primary replay clears only the main skin search', async ({ page }) => {
  await open(page, false, false, false, 1);
  const linked = button(page, 'Linked windows (1)');
  await button(page, 'Linked windows (0)').click();
  const popup = page.waitForEvent('popup');
  await button(page, 'Pop out replay').click();
  const child = await popup;
  const picker = (win: Page) => ({
    toggle: button(win, win === page ? 'New window skin' : 'Window skin'),
    search: win.getByRole('searchbox', { name: 'Search skins' }),
    client: win.getByLabel('Game client', { exact: true }),
  });
  const main = picker(page);
  const detached = picker(child);
  async function filter(target: ReturnType<typeof picker>, query: string, client: string) {
    await target.toggle.click();
    await expect(target.search).toBeFocused();
    await target.search.fill(query);
    await target.client.selectOption(client);
    await target.search.press('Escape');
    await expect(target.toggle).toBeFocused();
  }
  await filter(detached, 'editor', 'lazer');
  await filter(main, 'artist', 'stable');
  await drop(page, 4);
  await button(page, 'Load replay').click();
  await expect(page.getByText(/Played by Kira/)).toBeVisible();
  if ((await linked.getAttribute('aria-expanded')) === 'false') await linked.click();
  await main.toggle.click();
  await expect(main.search).toHaveValue('');
  await expect(main.client).toHaveValue('');
  await detached.toggle.click();
  await expect(detached.search).toHaveValue('editor');
  await expect(detached.client).toHaveValue('lazer');
  await expect(child.getByRole('button', { name: /Cloud · osu!lazer/ })).toBeVisible();
  await child.close();
});

test('a popout recovers a lost opening message without repeatedly loading the map', async ({
  page,
}) => {
  await open(page);
  // Drop the first message on the receiving side. A popup may initially
  // be about:blank before its #preview fragment becomes available.
  await page.evaluate(() => {
    window.BroadcastChannel = class extends BroadcastChannel {
      constructor(name: string) {
        super(name);
        let greetings = 0;
        this.addEventListener('message', (event) => {
          if (event.data?.type === 'hello') {
            document.documentElement.dataset.greetings = String(++greetings);
            if (greetings === 1) event.stopImmediatePropagation();
          }
          if (event.data?.type === 'alive') document.documentElement.dataset.linked = 'yes';
        });
      }
    };
  });
  await button(page, 'Linked windows (0)').click();
  const popup = page.waitForEvent('popup');
  await button(page, 'Pop out replay').click();
  const child = await popup;
  await expect(child.getByRole('slider', { name: 'Window hitsounds' })).toBeVisible({
    timeout: 9000,
  });
  await expect(page.locator('html')).toHaveAttribute('data-linked', 'yes');
  await expect(page.locator('html')).toHaveAttribute('data-greetings', '2');
  await child.close();
});

test('three linked windows collapse without squashing the playfield or resetting their mix', async ({
  page,
}) => {
  await open(page);
  await page.setViewportSize({ width: 1920, height: 1040 });
  const stage = page.getByLabel('Replay playfield', { exact: true });
  // Wait for the dynamic viewport units to reflect the resize from 1500 × 960.
  await expect.poll(async () => (await stage.boundingBox())?.height ?? 0).toBeGreaterThan(630);
  const before = (await stage.boundingBox())!;
  expect(before.width / before.height).toBeCloseTo(16 / 9, 2);
  await button(page, 'Linked windows (0)').click();
  const children: Page[] = [];
  for (let i = 0; i < 3; i++) {
    const popup = page.waitForEvent('popup');
    await button(page, 'Pop out replay').click();
    children.push(await popup);
  }
  const mix = page.getByLabel('Window 2 hitsounds percentage');
  await mix.fill('27');
  await mix.press('Enter');
  const expanded = (await stage.boundingBox())!;
  expect(expanded.height).toBeCloseTo(before.height, 0);
  await button(page, 'Collapse').click();
  const toggle = button(page, 'Linked windows (3)');
  await expect(toggle).toHaveAttribute('aria-expanded', 'false');
  await expect(page.getByLabel('New window skin')).toHaveCount(0);
  expect((await stage.boundingBox())!.y).toBeCloseTo(before.y, 0);
  await expect(children[1]!.getByRole('slider', { name: 'Window hitsounds' })).toHaveValue('0.27');
  await toggle.click();
  await expect(mix).toHaveValue('27');
  for (const child of children) await child.close();
});

test('A linked replay can seek to the same slider break as the main timeline', async ({ page }) => {
  await open(page);
  await button(page, 'Linked windows (0)').click();
  const popup = page.waitForEvent('popup');
  await button(page, 'Pop out replay').click();
  const child = await popup;
  await child.setViewportSize({ width: 1024, height: 640 });
  await expect(button(child, 'Play')).toHaveCount(1);
  await expect(child.getByText(/Recorded inputs/)).toHaveCount(0);
  const volume = child.getByRole('slider', { name: 'Window hitsounds' });
  const track = child.getByRole('slider', { name: 'Seek' });
  await expect(track).toBeVisible();
  const controls = await Promise.all(
    [button(child, 'Play'), track, volume].map((el) => el.boundingBox()),
  );
  expect(controls[0]!.x).toBeLessThan(controls[1]!.x);
  expect(controls[1]!.x).toBeLessThan(controls[2]!.x);
  expect(controls[2]!.width).toBeLessThan(256);
  expect(Math.abs(controls[1]!.y - controls[2]!.y)).toBeLessThan(6);
  const gain = child.getByLabel('Window hitsounds percentage');
  await gain.fill('36');
  await gain.press('Enter');
  await expect(volume).toHaveValue('0.36');
  const clock = child.getByLabel('Replay position time');
  await clock.fill('0:12.375');
  await clock.press('Enter');
  await expect(seek(page)).toHaveValue('12375');
  await button(child, 'Next recorded frame').click();
  await expect.poll(async () => Number(await seek(page).inputValue())).toBeGreaterThan(12375);
  const events = child.getByRole('region', { name: 'Replay events' });
  await events.getByRole('button', { name: 'Slider break · 01:24.600' }).click();
  await expect(seek(page)).toHaveValue('84600');
  await expect(events.getByRole('button', { name: 'Slider break · 01:24.600' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  for (const [width, height] of [
    [1024, 640],
    [380, 280],
  ] as const) {
    await child.setViewportSize({ width, height });
    await expect
      .poll(() =>
        child.evaluate(() => {
          const root = document.querySelector('canvas')!.closest('.preview-window')!;
          return Math.max(
            root.scrollWidth - root.clientWidth,
            root.scrollHeight - root.clientHeight,
          );
        }),
      )
      .toBeLessThanOrEqual(1);
  }
  await child.close();
});

test('Two linked replay windows follow their own slots through swap, hide and removal', async ({
  page,
}) => {
  await open(page, false, false, false, 1);
  await button(page, 'Compare').click();
  await button(page, 'Open second replay').click();
  await button(page, 'Linked windows (0)').click();
  const pop = async (value: string) => {
    await page.getByLabel('New window replay').selectOption(value);
    const event = page.waitForEvent('popup');
    await button(page, 'Pop out replay').click();
    const child = await event;
    await expect(child.getByLabel('Window replay')).toHaveValue(value);
    return child;
  };
  const a = await pop('a'),
    b = await pop('b');
  const chosen = (w: Page) => w.getByLabel('Window replay').locator('option:checked');
  await expect(chosen(a)).toHaveText('A · Nori');
  await expect(chosen(b)).toHaveText('B · Kira');
  await button(page, 'Hide B').click();
  await expect(chosen(b)).toHaveText('B · Kira');
  await button(page, 'Swap A/B').click();
  await expect(chosen(b)).toHaveText('B · Nori');
  await b.getByLabel('Window replay').selectOption('a');
  await expect(page.getByLabel('Window 2 replay')).toHaveValue('a');
  await expect(chosen(b)).toHaveText('A · Kira');
  await button(b, 'Play').click();
  await expect(button(a, 'Pause')).toBeVisible();
  await button(a, 'Pause').click();
  await expect(button(b, 'Play')).toBeVisible();
  await button(page, 'Remove B').click();
  for (const child of [a, b]) {
    await expect(child.getByLabel('Window replay')).toHaveCount(0);
    await expect(child.getByText(/Recorded inputs/)).toHaveCount(0);
    await expect(child.getByLabel('Linked replay')).toBeVisible();
    await child.close();
  }
});

for (const mode of [0, 2]) {
  test('toolbox · selective overlay art for mode ' + mode, async ({ page }) => {
    await open(page, false, false, false, mode);
    await button(page, 'Compare').click();
    await button(page, 'Open second replay').click();
    await seek(page).fill('25000');
    const toggle = page.getByLabel(
      mode ? 'Generic colored catchers' : 'Use each skin’s cursor and trail',
    );
    await expect(toggle).not.toBeChecked();
    if (!mode) await toggle.check();
    await button(page, 'Skin for B').click();
    const search = page.getByRole('searchbox', { name: 'Search skins' });
    await search.fill('CLOUD editor lazer');
    await search.press('Enter');
    await expect
      .poll(() => recordedCalls(page))
      .toContain('installed:test:' + (mode ? 'catcher' : 'cursor'));
    expect(await recordedCalls(page)).not.toContain('installed:test:full');
    if (mode) {
      await expect(button(page, 'Skin for B')).toContainText('Cloud');
      await page.setViewportSize({ width: 1680, height: 1120 });
      await button(page, 'Hide players · 2/10').click();
      await toggle.evaluate((el) => el.scrollIntoView({ block: 'center' }));
      const catcherPixels = () =>
        page
          .locator('canvas[aria-label="Replay playfield"]')
          .evaluate((canvas: HTMLCanvasElement) => canvas.toDataURL());
      await page.evaluate(
        () => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))),
      );
      const custom = await catcherPixels();
      await snapshot(page, 'catch-skin');
      await toggle.check();
      await expect.poll(catcherPixels).not.toBe(custom);
      await snapshot(page, 'catch');
    }
    await button(page, 'Split view').click();
    await expect.poll(() => recordedCalls(page)).toContain('installed:test:full');
  });
}
test('toolbox · migrate viewer values independently and remember options after restart', async ({
  page,
}) => {
  await page.addInitScript(() => {
    if (localStorage.getItem('replay.preferencesVersion')) return;
    Object.assign(localStorage, {
      'replay.colors': '["#ffee44","bad"]',
      'replay.slotColor.B': '"#ff2233"',
      'replay.music': '"0.42"',
      'replay.studio.dim': '0.7',
    });
  });
  await open(page);
  await expect
    .poll(() => page.evaluate(() => localStorage.getItem('replay.preferencesVersion')))
    .toBe('1');
  await button(page, 'Compare').click();
  await button(page, 'Open second replay').click();
  await page.getByLabel('Use each skin’s cursor and trail').check();
  await page.reload();
  await button(page, 'Open replay').click();
  await button(page, 'Compare').click();
  await button(page, 'Open second replay').click();
  await expect(page.getByLabel('Use each skin’s cursor and trail')).toBeChecked();
  expect(
    await page.evaluate(() =>
      ['slotColor.A', 'slotColor.B', 'music', 'studio.dim'].map((k) =>
        JSON.parse(localStorage.getItem('replay.' + k)!),
      ),
    ),
  ).toEqual(['#ffee44', '#ff2233', 0.42, 0.7]);
});

test('toolbox · shared Toolbox copies', async ({ page }) => {
  const file = 'toolbox-replay-viewer';
  await copies(page);
  await open(page);
  await page.goto(viewerUrl);
  await button(page, 'Search replays').click();
  await button(page, 'Filters').click();
  await exerciseCopy(page, file);
  await expect.poll(() => recordedCalls(page)).toContain('scope:' + JSON.stringify([key, '1']));
  await page.getByRole('checkbox', { name: 'Auto only' }).click();
  await expect
    .poll(async () =>
      (await recordedCalls(page)).some((call) => call.startsWith('maps:') && call.includes(key)),
    )
    .toBe(true);
  await append(page, file);
});
