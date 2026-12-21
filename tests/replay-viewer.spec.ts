import { expect, test, type Page } from '@playwright/test';
import { sample as scores } from '../modules/score-explorer/src/sample';
import { recording } from './replay-recording';

const routes = {
  toolbox: 'http://127.0.0.1:4420/#replay-viewer',
  standalone: 'http://127.0.0.1:4425/',
};
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const seek = (page: Page) => page.getByRole('slider', { name: 'Replay position' });
const capture = process.env.REPLAY_CAPTURE;

async function open(
  page: Page,
  host: keyof typeof routes,
  missingMap = false,
  scoreRoute: false | { local?: boolean } = false,
  audio = false,
  mode = 0,
  shortFirst = false,
) {
  await page.setViewportSize({ width: 1500, height: 960 });
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.addInitScript(
    ({ replay, beatmap, missingMap, score, audio, local, mode, shortFirst }) => {
      beatmap.mode = replay.mode = mode;
      let opened = 0,
        located = 0;
      const calls: string[] = [];
      const second = {
        ...replay,
        player: 'Kira',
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
              filters?: Record<string, unknown>;
              event?: string;
              handler?: number;
              session?: string;
              token?: number;
              kind?: string;
              hash?: string;
              id?: string;
              revision?: string;
              scoreId?: string;
              client?: string;
              query?: string;
              mode?: number;
              offset?: number;
              origin?: string;
            } = {},
          ) {
            calls.push(command + (args.kind ? '/' + args.kind : ''));
            switch (command) {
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
              case 'music_collections':
                return [
                  { id: 'list-a', revision: 'v1', name: 'Favourites', source: 'stable', count: 25 },
                  { id: 'list-b', revision: 'v1', name: 'Favourites', source: 'lazer', count: 1 },
                ];
              case 'music_refresh':
                return { warnings: 0 };
              case 'beatmap_search': {
                const query = args.query as unknown as Record<string, unknown>;
                calls.push('maps:' + JSON.stringify(query));
                if (query.collection && query.collection_revision !== 'v1')
                  throw Error('Stale collection.');
                const offset = Number(query.offset);
                return {
                  total: 25,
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
              case 'beatmap_details':
                calls.push('detail:' + args.revision);
                return args.revision === score.mapHash
                  ? {
                      mode: 0,
                      cs: 5,
                      ar: 7.25,
                      od: 7,
                      hp: 3.5,
                      bpmMin: 140,
                      bpmMax: 160,
                      stars: 5.11,
                      ssPp: 476.22,
                    }
                  : null;
              case 'score_online_replay':
                calls.push('check:' + args.id);
                return { state: args.id === score.id ? 'available' : 'no-id', retryAfter: null };
              case 'osu_api_status':
                return { saved: false, enabled: false, connected: false, message: '' };
              case 'viewer_search': {
                Object.assign(args, args.filters);
                if (args.filters?.collection)
                  calls.push('scope:' + JSON.stringify(args.filters.collection));
                const row = {
                  ...second,
                  id: 'saved',
                  title: beatmap.title,
                  artist: beatmap.artist,
                  difficulty: beatmap.version,
                  modsDisplay: 'DT',
                  source: 'lazer',
                };
                if (args.hash)
                  return {
                    rows: args.hash === replay.hash && args.mode === replay.mode ? [row] : [],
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
                return { rows: args.query ? [] : [row], next: null, unavailable: false };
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
                return {
                  'skin.ini': btoa('[General]\nName: Cloud\n[Colours]\nCombo1: 55,211,117'),
                };
              case 'open_preview_window':
                window.open('#preview-' + args.id + '-' + args.session, '_blank');
                return;
              case 'close_preview_window':
                return;
              case 'viewer_media':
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
              case 'viewer_waveform':
                return Array.from({ length: 300 }, (_, i) => (i % 9) / 9);
              case 'viewer_online':
                if (args.scoreId) calls.push('online:' + args.scoreId);
                return { replay: second, beatmap };
              case 'viewer_open':
                if (args.scoreId === score.id) {
                  calls.push('watch:' + score.id);
                  return { replay, beatmap };
                }
                if (args.scoreId === 'saved') {
                  if (args.client !== 'lazer') throw Error('The selected source was lost.');
                  return { replay: second, beatmap };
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
  await page.goto(routes[host]);
  await button(page, 'Open replay').click();
}

async function snapshot(page: Page, host: string, layout: string) {
  if (!capture) return;
  await page.evaluate(() => document.fonts.ready);
  await page.screenshot({
    path: capture + '/' + host + '-' + layout + '.png',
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

for (const host of ['toolbox', 'standalone'] as const) {
  test(
    host + ' · browse all difficulties, watch Auto, return to an exact page and filter recordings',
    async ({ page }) => {
      await open(page, host);
      await page.goto(routes[host]);
      await page.reload();
      await button(page, 'Search replays').click();
      const show = page.getByRole('checkbox', { name: 'Show maps without replays' });
      await show.click();
      const search = page.getByRole('searchbox', { name: 'Search beatmaps' });
      await search.fill('Orbits');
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
      await snapshot(page, host, 'beatmaps');
      await row(24).click();
      await expect(page.getByText(/Auto preview · Generated inputs/).first()).toBeVisible();
      await expect(page.getByText('Auto inputs')).toBeVisible();
      await seek(page).fill('84510');
      await seek(page).fill('12400');
      await expect(seek(page)).toHaveValue('12400');
      await button(page, 'Next Auto frame').click();
      await expect(seek(page)).not.toHaveValue('12400');
      await snapshot(page, host, 'auto');
      await button(page, 'Search replays').click();
      await expect(search).toHaveValue('Orbits');
      await expect(row(24)).toBeFocused();
      await expect(show).toBeChecked();
      await page.getByRole('button', { name: /Find recordings for Kinu – Orbits 24/ }).click();
      await expect(page.getByText('No matching local replays.')).toBeVisible();
      await button(page, 'Back to beatmaps').click();
      await expect(row(24)).toBeVisible();
      await show.click();
      await expect.poll(() => recordedCalls(page)).toContain('scope:["list-a","v1"]');
      await button(page, 'Reset filters').click();
      await expect(page.getByRole('searchbox', { name: 'Search replays' })).toHaveValue('');
      await expect(page.getByLabel('Collection', { exact: true })).toHaveValue('');
    },
  );

  test(
    host + ' · full-history search filters, pages, and retains the selected source',
    async ({ page }) => {
      await open(page, host);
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
      await page.getByLabel('Recordings', { exact: true }).selectOption('history');
      await expect(page.getByText('Kinu – Past A', { exact: true })).toBeVisible();
      await expect(page.getByText(/Some recordings may be missing/)).toBeVisible();
      await button(page, 'Next').click();
      await expect(page.getByText('Kinu – Past B', { exact: true })).toBeVisible();
      await button(page, 'Previous').click();
      await page.getByRole('button', { name: /Watch Kinu – Past A/ }).click();
      await expect(page.getByText(/Played by Kira/)).toBeVisible();
      await button(page, 'Search replays').click();
      await expect(search).toHaveValue('past');
      await button(page, 'Clear search replays').click();
      await expect(search).toHaveValue('');
      await expect(search).toBeFocused();
    },
  );

  test(
    host + ' · native offers require consent and preserve playback on cancel or failure',
    async ({ page }) => {
      await open(page, host);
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
      await button(page, 'Skins').click();
      const search = page.getByRole('searchbox', { name: 'Search skins' });
      await expect(page.getByRole('button', { name: /Cloud · Artist · osu!stable/ })).toBeVisible();
      await search.fill('editor');
      await expect(page.getByRole('button', { name: /Summer · osu/ })).toHaveCount(0);
      await page.getByRole('button', { name: /Cloud · Map editor/ }).click();
      await expect(page.getByText(/Applied Cloud/)).toBeVisible();
      await expect(page.getByLabel('Skin', { exact: true }).locator('option:checked')).toHaveText(
        'Cloud · osu!lazer',
      );
      await button(page, 'Back to viewer').click();
      await expect(seek(page)).toHaveValue('14321');
      await button(page, 'Skins').click();
      await expect(search).toHaveValue('editor');
      await page.reload();
      await button(page, 'Open replay').click();
      await expect(page.getByLabel('Skin', { exact: true }).locator('option:checked')).toHaveText(
        'Cloud · osu!lazer',
      );
    },
  );
  test(host + ' · study, theater and two attempts share one playhead', async ({ page }) => {
    const errors: string[] = [];
    page.on('pageerror', (e) => errors.push(e.message));
    await open(page, host);
    const position = seek(page);
    const inspector = page.getByRole('complementary', { name: 'Replay inspector' });
    const comparison = page.getByRole('complementary', { name: 'Replay comparison' });
    await expect(page.getByRole('link', { name: 'Back to Toolbox' })).toHaveCount(
      host === 'toolbox' ? 1 : 0,
    );
    await expect(inspector).toBeVisible();
    await position.fill('84375');
    await expect(inspector.getByText('Miss 2 of 3')).toBeVisible();
    await expect(inspector.getByText(/375 ms ahead/)).toBeVisible();
    await expect(inspector.getByRole('button', { name: 'K1' })).toHaveAttribute(
      'aria-pressed',
      'true',
    );
    await expect(inspector.getByText('X 181 · Y 206', { exact: true })).toBeVisible();
    await snapshot(page, host, 'A');
    await button(page, 'Breaks').click();
    await expect(inspector.getByText(/Slider break · 01:24.600/)).toBeVisible();
    await button(page, 'Misses').click();
    await button(page, 'Close inspector').click();
    await expect(inspector).toHaveCount(0);
    await expect(position).toHaveValue('84375');
    await snapshot(page, host, 'B');
    await position.press('ArrowRight');
    await expect(position).toHaveValue('84385');
    await button(page, 'Previous recorded frame').click();
    await expect(position).toHaveValue('84375');
    await button(page, 'Inspector').click();
    await button(page, 'Jump to event').click();
    await expect(position).toHaveValue('84750');
    await button(page, 'Loop section').click();
    await expect(position).toHaveValue('83250');
    await expect(button(page, 'Loop on')).toHaveAttribute('aria-pressed', 'true');
    await position.fill('84375');
    await button(page, 'Compare').click();
    await button(page, 'Open second replay').click();
    await expect(comparison.getByText('B · Recorded inputs')).toBeVisible();
    await expect(page.getByText('B · K2', { exact: true })).toBeVisible();
    await expect(position).toHaveValue('84375');
    await expect(button(page, 'Loop on')).toBeVisible();
    await button(page, 'Clear loop').click();
    await snapshot(page, host, 'C');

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
    await comparison.getByRole('combobox', { name: 'Compare with' }).selectOption('saved');
    await expect(b).toBeVisible();
    await expect(position).toHaveValue('120000');
    const calls = await page.evaluate(() => Reflect.get(window, 'replayCalls') as string[]);
    expect(calls.filter((c) => c === 'viewer_media/audio')).toHaveLength(1);
    expect(calls).not.toContain('viewer_online');
    expect(errors).toEqual([]);
  });
}

test('View Replay opens the local score and Back restores its play details', async ({ page }) => {
  await open(page, 'toolbox', false, {});
  const card = page.getByRole('button', { name: /Inspect Replay handoff/ }).first();
  await expect(card).toBeVisible();
  expect(await recordedCalls(page)).not.toContain('beatmap_details');
  await card.click();
  const modal = page.getByRole('dialog', { name: 'Play details' });
  await expect(modal).toContainText('7.25');
  await expect(modal).toContainText('3.5');
  await expect(modal).toContainText('140');
  await expect(modal).toContainText('160');
  await expect(modal).toContainText('6.22');
  await expect(modal).toContainText('Mods used · HD');
  await expect(modal).toContainText('Play rating (rosu-pp)');
  await expect(modal).toContainText('Base difficulty before mods · lazer');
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
  await open(page, 'toolbox', false, {});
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
  await open(page, 'toolbox', false, { local: false });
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

test('audio analysis is opt-in, cached, and shared with an online comparison', async ({ page }) => {
  await open(page, 'standalone', false, false, true);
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
  await page.getByLabel('osu! score URL').fill('https://osu.ppy.sh/scores/1234');
  await button(page, 'Load replay').click();
  await expect(page.getByLabel(/^B · Kira/)).toBeVisible();
  await expect(seek(page)).toHaveValue('600');
  expect(await count()).toBe(1);
});

test('a completed export index resets the page and manual refresh runs once', async ({ page }) => {
  await open(page, 'standalone');
  await button(page, 'Search replays').click();
  await page.getByRole('searchbox', { name: 'Search replays' }).fill('inventory');
  await expect(page.getByText(/Finding exported files/)).toBeVisible();
  await button(page, 'Next').click();
  await expect(page.getByText('Kinu – Signed export')).toBeVisible();
  await expect(page.getByText(/Finding exported files/)).toHaveCount(0);
  await button(page, 'Refresh').click();
  await expect
    .poll(async () => (await recordedCalls(page)).filter((c) => c === 'forced').length)
    .toBe(1);
});

test('a confirmed skin before playback is applied and restored after restart', async ({ page }) => {
  await open(page, 'standalone');
  await page.reload();
  await expect(button(page, 'Open replay')).toBeVisible();
  await drop(page, 22, 'skin');
  await button(page, 'Apply skin').click();
  await expect(page.getByText(/Applied Summer/)).toBeVisible();
  await button(page, 'Open replay').click();
  const active = page.getByLabel('Skin', { exact: true }).locator('option:checked');
  await expect(seek(page)).toBeVisible();
  await expect(active).toHaveText('Summer');
  await page.reload();
  await button(page, 'Open replay').click();
  await expect(seek(page)).toBeVisible();
  await expect(active).toHaveText('Summer');
});

test('missing revision recovery, playback scrubbing and local preferences', async ({ page }) => {
  await open(page, 'standalone', true);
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
  await expect(page.getByLabel('Skin', { exact: true }).locator('option:checked')).toHaveText(
    'Papaya',
  );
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

for (const host of ['toolbox', 'standalone'] as const) {
  test(
    host + ' · live Auto is reversible, even across a failed recording end',
    async ({ page }) => {
      await open(page, host, false, false, true, 0, true);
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
    },
  );
}
for (const [mode, name] of ['standard', 'taiko', 'catch', 'mania'].entries()) {
  test(
    name + ' · paired playfields, per-slot Auto and a longer second recording',
    async ({ page }) => {
      await open(page, 'toolbox', false, false, false, mode, true);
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
      await button(page, 'Overlay').click();
      await button(page, 'Remove B').click();
      expect(Number(await position.inputValue())).toBeLessThanOrEqual(60000);
      expect((await recordedCalls(page)).filter((x) => x === 'viewer_media/audio')).toHaveLength(1);
    },
  );
}
test('Two linked replay windows follow their own slots through swap, hide and removal', async ({
  page,
}) => {
  await open(page, 'toolbox', false, false, false, 1);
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
  await expect(a.getByText(/Nori · Recorded inputs/)).toBeVisible();
  await expect(b.getByText(/Kira · Recorded inputs/)).toBeVisible();
  await button(page, 'Hide B').click();
  await expect(b.getByText(/Kira · Recorded inputs/)).toBeVisible();
  await button(page, 'Swap A/B').click();
  await expect(b.getByText(/Nori · Recorded inputs/)).toBeVisible();
  await b.getByLabel('Window replay').selectOption('a');
  await expect(page.getByLabel('Window 2 replay')).toHaveValue('a');
  await expect(b.getByText(/Kira · Recorded inputs/)).toBeVisible();
  await button(b, 'Play').click();
  await expect(button(a, 'Pause')).toBeVisible();
  await button(a, 'Pause').click();
  await expect(button(b, 'Play')).toBeVisible();
  await button(page, 'Remove B').click();
  for (const child of [a, b]) {
    await expect(child.getByLabel('Window replay')).toHaveCount(0);
    await expect(child.getByText(/Kira · Recorded inputs/)).toBeVisible();
    await child.close();
  }
});
