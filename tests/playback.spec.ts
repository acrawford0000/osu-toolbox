import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const toolbox = 'http://127.0.0.1:4420/';

test('the sidebar player follows the listener and the in-window popout docks', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto(toolbox);
  await page.getByRole('link', { name: 'Open Score Explorer' }).click();
  const idle = page.getByText('Your soundtrack');
  await expect(idle).toBeVisible();
  await expect(button(page, 'Play audio')).toBeDisabled();
  await button(page, 'Try sample').click();
  await page.getByRole('button', { name: /^Inspect Afterglow/ }).click();
  await button(page, 'Play song').click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(button(page, 'Pause audio')).toBeVisible();
  await button(page, 'Expand music controls').click();
  const position = page.getByRole('slider', { name: 'Song position' });
  const volume = page.getByRole('slider', { name: 'Music volume' });
  await expect.poll(async () => Number(await position.inputValue())).toBeGreaterThan(0);
  await volume.press('ArrowLeft');
  await expect(volume).toHaveValue('0.49');
  const level = page.getByLabel('Music volume percentage');
  await level.fill('32');
  await level.press('Enter');
  await expect(volume).toHaveValue('0.32');
  await button(page, 'Pause audio').click();
  const before = Number(await position.inputValue());
  await position.press('ArrowRight');
  await expect.poll(async () => Number(await position.inputValue())).toBeGreaterThan(before);
  await button(page, 'Play audio').click();
  await button(page, 'Float music player').click();
  const handle = button(page, 'Move music player');
  const origin = (await handle.boundingBox())!;
  await handle.press('ArrowRight');
  await expect.poll(async () => (await handle.boundingBox())!.x).toBeGreaterThan(origin.x);
  const current = Number(await position.inputValue());
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await expect(button(page, 'Pause audio')).toBeVisible();
  await expect(handle).toBeVisible();
  await page.getByRole('link', { name: 'Open Player Progress' }).click();
  await expect(page.getByRole('heading', { name: 'Players', exact: true })).toBeVisible();
  await expect.poll(async () => Number(await position.inputValue())).toBeGreaterThan(current);
  await expect(volume).toHaveValue('0.32');
  await page.setViewportSize({ width: 480, height: 420 });
  await expect(handle).toBeInViewport();
  await button(page, 'Dock music player').click();
  await expect(page.getByRole('dialog', { name: 'Navigation' })).toBeVisible();
  await button(page, 'Stop audio').click();
  await expect(idle).toBeVisible();
  await expect(button(page, 'Browse music')).toBeVisible();
  expect(await page.evaluate(() => localStorage.getItem('osu-toolbox.volume.v1'))).toBe('0.32');
});
const player = (page: Page) => page.getByRole('region', { name: 'Music player' });
const browser = (page: Page) => page.getByRole('dialog', { name: 'Music library' });

test('an unplayed song and a collection work without importing any scores', async ({ page }) => {
  await page.goto(toolbox);
  const browse = button(page, 'Browse music');
  await browse.press('Enter');
  const search = page.getByRole('searchbox', { name: 'Search songs' });
  const collection = page.getByLabel('Collection', { exact: true });
  await search.fill('No such song');
  await button(page, 'Clear filters').click();
  await expect(search).toBeFocused();
  await collection.selectOption('sample-night');
  await search.fill('Kinu');
  await expect(browser(page).getByRole('listitem')).toHaveCount(1);
  await button(page, 'Play Nightfall by Kinu').press('Enter');
  await expect(browse).toBeFocused();
  await expect(player(page)).toContainText('Nightfall');
  await page.getByRole('link', { name: 'Open Player Progress' }).click();
  await expect(player(page)).toContainText('Nightfall');
  await browse.click();
  await expect(search).toHaveValue('Kinu');
  await search.clear();
  await collection.selectOption('sample-practice');
  await button(page, 'Play all').click();
  await expect(player(page)).toContainText('Afterglow');
  await expect(button(page, 'Previous song')).toBeDisabled();
  await browse.click();
  await collection.selectOption('sample-night');
  await expect(button(page, 'Play Nightfall by Kinu')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(browse).toBeFocused();
  await button(page, 'Next song').press('Enter');
  await expect(player(page)).toContainText('Sea of Glass');
  await expect(button(page, 'Previous song')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(player(page)).toContainText('Afterglow');
  await expect(button(page, 'Next song')).toBeFocused();
  await button(page, 'Expand music controls').click();
  await page.getByRole('slider', { name: 'Song position' }).press('End');
  await expect(player(page)).toContainText('Sea of Glass');
  await expect(button(page, 'Next song')).toBeDisabled();
});

test('shuffle visits every song once and Previous retraces the queue', async ({ page }) => {
  await page.goto(toolbox + '#score-explorer');
  await button(page, 'Browse music').click();
  await button(page, 'Play all').click();
  const count = 9;
  const title = player(page).getByRole('strong');
  await expect(button(page, 'Pause audio')).toBeVisible();
  const first = await title.innerText();
  await button(page, 'Shuffle').click();
  await expect(button(page, 'Shuffle')).toHaveAttribute('aria-pressed', 'true');
  await expect(title).toHaveText(first);
  const order = [first];
  for (let i = 2; i <= count; i++) {
    await button(page, 'Next song').click();
    await expect(player(page)).toContainText(i + ' of ' + count);
    order.push(await title.innerText());
  }
  expect(new Set(order).size).toBe(count);
  await expect(button(page, 'Next song')).toBeDisabled();
  await button(page, 'Previous song').click();
  await expect(title).toHaveText(order[count - 2]!);
  await button(page, 'Next song').click();
  await expect(title).toHaveText(order[count - 1]!);
});

test('music browser remains keyboard accessible in the drawer and floating player', async ({
  page,
}) => {
  await page.setViewportSize({ width: 375, height: 420 });
  await page.goto(toolbox);
  await button(page, 'Open navigation').click();
  await button(page, 'Browse music').click();
  await expect(browser(page).getByRole('listitem')).toHaveCount(9);
  const results = await new AxeBuilder({ page })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21aa', 'wcag22aa'])
    .analyze();
  expect(results.violations.map((v) => v.id)).toEqual([]);
  await page.keyboard.press('Escape');
  await expect(button(page, 'Browse music')).toBeFocused();
  await button(page, 'Float music player').press('Enter');
  await button(page, 'Browse music').click();
  await page.setViewportSize({ width: 240, height: 420 });
  expect(await browser(page).evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  await browser(page).getByRole('button', { name: 'Shuffle', exact: true }).press('Enter');
  await expect(button(page, 'Move music player')).toBeInViewport();
  await expect(player(page).getByRole('button', { name: 'Shuffle' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await button(page, 'Dock music player').click();
  await expect(page.getByRole('dialog', { name: 'Navigation' })).toBeVisible();
});

async function boundedLibrary(page: Page) {
  await page.addInitScript(() => {
    let revision = 1;
    let publication = 0;
    window.addEventListener('peer-published', () => publication++);
    window.addEventListener('change-revision', () => {
      revision++;
    });
    // Ten seconds of silent 8 kHz PCM for the local webview fixture.
    const wave = new ArrayBuffer(160044);
    const out = new DataView(wave);
    const tag = (offset: number, name: string) =>
      new Uint8Array(wave, offset, name.length).set(new TextEncoder().encode(name));
    tag(0, 'RIFF');
    out.setUint32(4, wave.byteLength - 8, true);
    tag(8, 'WAVEfmt ');
    out.setUint32(16, 16, true);
    out.setUint16(20, 1, true);
    out.setUint16(22, 1, true);
    out.setUint32(24, 8000, true);
    out.setUint32(28, 16000, true);
    out.setUint16(32, 2, true);
    out.setUint16(34, 16, true);
    tag(36, 'data');
    out.setUint32(40, wave.byteLength - 44, true);
    const wait = (name: string) =>
      new Promise<void>((resolve) => {
        document.documentElement.setAttribute('data-wait', name);
        window.addEventListener(name, () => resolve(), { once: true });
      });
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        async invoke(
          command: string,
          args: {
            id: string;
            kind: string;
            customSongs: boolean;
            query: { offset: number; limit: number; search: string };
          },
        ) {
          if (command === 'update_startup')
            return {
              enabled: true,
              installed: false,
              version: '0.1.0',
              mode: 'manual',
              configured: true,
            };
          if (command === 'update_preferences')
            return { mode: 'manual', always: false, configured: true };
          if (command === 'score_storage') return { ready: false, choices: [] };
          switch (command) {
            case 'music_revision':
              return String(publication);
            case 'music_collections':
              document.documentElement.dataset.publication = String(publication);
              return [];
            case 'score_sources':
              return [{ available: true }];
            case 'music_songs': {
              const { offset, limit, search } = args.query;
              if (limit > 100) throw Error('Oversized page');
              if (search === '夜') {
                document.documentElement.dataset.titleQueries = String(
                  Number(document.documentElement.dataset.titleQueries ?? 0) + 1,
                );
                return {
                  total: 2,
                  revision: 'catalog-' + revision,
                  tracks: [
                    {
                      id: '0',
                      artist: 'Mori',
                      title: '夜の歌',
                      titleReading: 'yoru no uta',
                      titleRomanized: 'Night song',
                    },
                    {
                      id: '2',
                      artist: 'Mori',
                      title: '夜に駆ける',
                      titleReading: 'yoru ni kake ru',
                      titleRomanized: '夜に駆ける',
                    },
                  ],
                };
              }
              if (search === 'slow') await wait('finish-query');
              const total = 1000000;
              return {
                total,
                revision: search === 'Other' ? 'unchanged' : 'catalog-' + revision,
                tracks: Array.from({ length: Math.min(limit, total - offset) }, (_, i) => ({
                  id: String(offset + i),
                  title: (search || 'Track') + ' ' + (offset + i),
                  artist: 'Mori',
                })),
              };
            }
            case 'music_track':
              if (args.id === '1') throw Error('A private path should never reach this screen.');
              if (args.id === '3') await wait('finish-track');
              if (['5', '6', '7'].includes(args.id)) throw Error('Unavailable');
              return wave;
            default:
              throw Error('Unexpected request ' + command);
          }
        },
      },
    });
  });
  await page.goto(toolbox);
}

test('Japanese titles switch across windows without refreshing a queue or restarting audio', async ({
  page,
  context,
}) => {
  await boundedLibrary(page);
  const settings = await context.newPage();
  await settings.goto(toolbox + '#api');
  const preference = settings.getByRole('combobox', { name: 'Japanese song titles' });
  await expect(preference).toHaveValue('original');
  await button(page, 'Browse music').click();
  const search = page.getByRole('searchbox', { name: 'Search songs' });
  await search.fill('夜');
  await expect(button(page, 'Play 夜の歌 by Mori')).toBeVisible();
  await preference.selectOption('supplied');
  await expect(button(page, 'Play yoru ni kake ru by Mori')).toBeVisible();
  await button(page, 'Play Night song by Mori').click();
  await expect(button(page, 'Pause audio')).toBeVisible();
  await expect(player(page)).toContainText('Night song');
  await preference.press('ArrowDown');
  await expect(preference).toBeFocused();
  await expect(player(page)).toContainText('yoru no uta');
  await button(page, 'Pause audio').click();
  await expect(player(page).getByTitle('夜の歌')).toBeVisible();
  await settings.reload();
  await expect(preference).toHaveValue('estimated');
  await preference.selectOption('original');
  await expect(player(page)).toContainText('夜の歌');
  await expect(button(page, 'Play audio')).toBeEnabled();
  await expect(page.locator('html')).toHaveAttribute('data-title-queries', '1');
});

test('peer publications only interrupt a pending song when its queue changes', async ({ page }) => {
  await page.clock.install();
  await boundedLibrary(page);
  const browse = button(page, 'Browse music');
  await browse.click();
  await button(page, 'Play Track 0 by Mori').click();
  await expect(player(page)).toContainText('Track 0');
  await browse.click();
  for (const publication of [1, 2]) {
    const title = publication === 1 ? 'Track' : 'Other';
    await button(page, 'Play ' + title + ' 3 by Mori').click();
    await expect(page.locator('html')).toHaveAttribute('data-wait', 'finish-track');
    await page.evaluate(() => {
      window.dispatchEvent(new Event('change-revision'));
      window.dispatchEvent(new Event('peer-published'));
    });
    await page.clock.fastForward(5100);
    await expect(page.locator('html')).toHaveAttribute('data-publication', String(publication));
    await page.evaluate(() => {
      delete document.documentElement.dataset.wait;
      window.dispatchEvent(new Event('finish-track'));
    });
    if (publication === 1) {
      await expect(player(page)).toContainText('The library changed.');
      await expect(button(page, 'Play Track 3 by Mori')).toBeEnabled();
      await expect(player(page)).toContainText('Track 0');
      // Replace the old queue with a different selection while the old one changes again.
      await button(page, 'Play Track 2 by Mori').click();
      await expect(player(page)).toContainText('Track 2');
      await browse.click();
      await page.getByRole('searchbox', { name: 'Search songs' }).fill('Other');
    }
  }
  await expect(player(page)).toContainText('Other 3');
  await expect(player(page)).not.toContainText('The library changed.');
  await expect(browser(page)).toHaveCount(0);
});

test('a bounded library survives stale pages, failed replacements and a stopped load', async ({
  page,
}) => {
  await boundedLibrary(page);
  const browse = button(page, 'Browse music');
  await browse.click();
  const rows = browser(page).getByRole('listitem');
  await expect(rows).toHaveCount(12);
  await button(page, 'Next page').click();
  await expect(rows.first()).toContainText('Track 12');
  const search = page.getByRole('searchbox', { name: 'Search songs' });
  await search.fill('slow');
  await expect(page.locator('html')).toHaveAttribute('data-wait', 'finish-query');
  await search.clear();
  await expect(rows.first()).toContainText('Track 0');
  await page.evaluate(() => window.dispatchEvent(new Event('finish-query')));
  await button(page, 'Play Track 0 by Mori').click();
  await expect(button(page, 'Pause audio')).toBeVisible();
  await button(page, 'Next song').click();
  await expect(player(page)).toContainText('unavailable');
  await expect(player(page)).not.toContainText('private path');
  await expect(player(page)).toContainText('Track 0');
  await expect(button(page, 'Pause audio')).toBeVisible();
  await button(page, 'Expand music controls').click();
  const position = page.getByRole('slider', { name: 'Song position' });
  await position.press('End');
  await expect(player(page)).toContainText('Track 2');
  await expect(player(page)).toContainText('Skipped one unavailable song.');
  await page.evaluate(() => window.dispatchEvent(new Event('toolbox-scores-updated')));
  await expect(button(page, 'Next song')).toBeEnabled();
  await page.evaluate(() => {
    window.dispatchEvent(new Event('change-revision'));
    window.dispatchEvent(new Event('toolbox-scores-updated'));
  });
  await expect(player(page)).toContainText('The library changed.');
  await expect(button(page, 'Next song')).toHaveCount(0);
  await expect(button(page, 'Pause audio')).toBeVisible();
  await browse.click();
  await button(page, 'Play Track 4 by Mori').click();
  await expect(player(page)).toContainText('Track 4');
  await position.press('End');
  await expect(player(page)).toContainText('Playback stopped.');
  await expect(player(page)).toContainText('Track 4');
  await browse.click();
  await button(page, 'Play Track 3 by Mori').click();
  await expect(page.locator('html')).toHaveAttribute('data-wait', 'finish-track');
  await page.keyboard.press('Escape');
  await button(page, 'Stop audio').click();
  await page.evaluate(() => window.dispatchEvent(new Event('finish-track')));
  await expect(player(page)).toContainText('Your soundtrack');
  await expect(button(page, 'Play audio')).toBeDisabled();
  await expect(button(page, 'Next song')).toHaveCount(0);
});

async function musicIndexFixture(page: Page) {
  const calls: string[] = [];
  let complete: () => void;
  let indexed = false;
  let scanning = false;
  const state = {
    available: 4,
    saved: 4,
    scanTotal: 0,
    offline: false,
    cancel: false,
    revision: null as string | null,
    unreadable: false,
    title: 'Afterglow',
    background: undefined as ((maintenance: boolean) => Promise<void>) | undefined,
    publish(title: string) {
      state.title = title;
      state.revision = title;
      indexed = true;
    },
    finish: () => complete(),
    calls: (command: string) => calls.filter((name) => name === command).length,
  };
  await page.exposeFunction('musicFixture', async (command: string, maintenance: boolean) => {
    calls.push(command);
    switch (command) {
      case 'music_revision':
        if (state.unreadable) throw Error('Catalog temporarily unavailable.');
        return state.revision;
      case 'score_update':
        if (!state.background) throw Error('No background check configured.');
        await state.background(maintenance);
        return { completed: 4, skipped: true, cancelled: false, errors: [] };
      case 'osu_api_status':
        return { saved: false, clientId: '', enabled: false, connected: false, message: '' };
      case 'score_sources':
        if (state.offline) throw Error('Private folder information.');
        return Array.from({ length: state.saved }, (_, i) => ({
          id: 'root-' + i,
          kind: i % 2 ? 'stable' : 'lazer',
          path: '/private/installations/' + i,
          customSongs: false,
          songsPath: null,
          available: i < state.available,
        }));
      case 'score_progress':
        return {
          scan: {
            phase: scanning ? 'running' : 'idle',
            folder: 1,
            folders: 4,
            stage: 'Checking lazer files',
            processed: 512,
            total: state.scanTotal,
          },
          calculation: { running: false, updates: [] },
        };
      case 'score_snapshot':
        return Array.from(new TextEncoder().encode(JSON.stringify({ scores: [] })));
      case 'music_collections':
        return [];
      case 'music_songs':
        return indexed
          ? { total: 1, tracks: [{ id: 'found', title: state.title, artist: 'Mori' }] }
          : { total: 0, tracks: [] };
      case 'score_scan':
      case 'music_refresh':
        scanning = command === 'score_scan';
        await new Promise<void>((resolve) => {
          complete = resolve;
        });
        scanning = false;
        if (state.cancel) return { completed: 0, errors: [], cancelled: true, newScores: 0 };
        indexed = true;
        return command === 'score_scan'
          ? { completed: 4, errors: [], cancelled: false, newScores: 0 }
          : { warnings: 0 };
      default:
        throw Error('Unexpected request ' + command);
    }
  });
  await page.addInitScript(() => {
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        invoke(command: string, args?: { maintenance?: boolean }) {
          if (command === 'update_startup')
            return Promise.resolve({
              enabled: true,
              installed: false,
              version: '0.1.0',
              mode: 'manual',
              configured: true,
            });
          if (command === 'update_preferences')
            return Promise.resolve({ mode: 'manual', always: false, configured: true });
          if (command === 'score_storage') return Promise.resolve({ ready: false, choices: [] });
          return (
            window as unknown as {
              musicFixture(name: string, maintenance: boolean): Promise<unknown>;
            }
          ).musicFixture(command, !!args?.maintenance);
        },
      },
    });
  });
  return state;
}

test('Home retries a refused startup once without resuming an interrupted import', async ({
  page,
}) => {
  const state = await musicIndexFixture(page);
  const modes: boolean[] = [];
  state.background = async (maintenance) => {
    modes.push(maintenance);
    throw Error('Writer unavailable');
  };
  await page.clock.install();
  await page.goto(toolbox);
  await expect.poll(() => state.calls('music_revision')).toBeGreaterThanOrEqual(2);
  await page.clock.fastForward(5_500);
  await expect.poll(() => modes.length).toBe(2);
  await page.clock.fastForward(30_000);
  expect(modes).toEqual([false, false]);
  expect(state.calls('score_scan') + state.calls('score_scan_control')).toBe(0);
});

test('Home observes skipped-score music changes, overdue maintenance and peer publications', async ({
  page,
}) => {
  const state = await musicIndexFixture(page);
  const checks: boolean[] = [];
  const focus = () => page.evaluate(() => window.dispatchEvent(new Event('focus')));
  let release: () => void;
  const slow = new Promise<void>((resolve) => (release = resolve));
  state.background = async (maintenance) => {
    checks.push(maintenance);
    if (maintenance) state.publish('Inventory');
    else if (checks.length === 1) state.publish('First');
    else if (checks.length === 3) await slow;
  };
  await page.clock.install();
  await page.goto(toolbox);
  await button(page, 'Browse music').click();
  const dialog = browser(page);
  await expect(dialog).toContainText('First');
  expect(checks).toEqual([false]);
  await page.clock.fastForward(7_000);
  await focus();
  await page.clock.fastForward(800);
  await expect.poll(() => checks.length).toBe(2);
  await page.clock.fastForward(4_000);
  await focus();
  await page.clock.fastForward(800);
  await expect.poll(() => checks.length).toBe(3);
  await page.clock.fastForward(4_000);
  expect(checks).toEqual([false, false, false]);
  release!();
  await expect(dialog).toContainText('Inventory');
  expect(checks).toEqual([false, false, false, true]);
  const reads = state.calls('music_songs');
  state.unreadable = true;
  state.publish('Peer');
  const probes = state.calls('music_revision');
  await page.clock.fastForward(5_000);
  await expect.poll(() => state.calls('music_revision')).toBeGreaterThan(probes);
  await expect(dialog).toContainText('Inventory');
  expect(state.calls('music_songs')).toBe(reads);
  state.unreadable = false;
  await page.clock.fastForward(5_000);
  await expect(dialog).toContainText('Peer');
  expect(state.calls('music_songs')).toBe(reads + 1);
  expect(checks).toHaveLength(4);
  expect(
    state.calls('score_snapshot') + state.calls('score_progress') + state.calls('score_scan'),
  ).toBe(0);
});

for (const duringScan of ['stay in Score Explorer', 'return to Toolbox'] as const) {
  test(
    'music follows the shared scan without local installation controls · ' + duringScan,
    async ({ page }) => {
      const state = await musicIndexFixture(page);
      await page.goto(toolbox);
      const open = button(page, 'Browse music');
      const dialog = browser(page);
      await open.click();
      await expect(dialog).not.toContainText('saved folders');
      await expect(dialog).toContainText('No songs indexed in this app');
      await expect(
        dialog.getByRole('link', { name: 'Game installations in Global Settings' }),
      ).toHaveAttribute('href', '#api');
      await expect(dialog).not.toContainText('Add an osu!');
      await expect(dialog).not.toContainText('/private/');
      await expect(button(page, 'Add installation')).toHaveCount(0);
      await expect(button(page, 'Refresh library')).toHaveCount(0);
      await dialog.getByRole('searchbox').fill('missing');
      await expect(dialog).toContainText('No matching songs');
      await button(page, 'Clear filters').click();
      await expect(dialog).toContainText('No songs indexed in this app');
      expect(state.calls('score_sources')).toBe(1);
      expect(state.calls('score_progress')).toBe(0);
      expect(state.calls('score_scan')).toBe(0);
      expect(state.calls('music_refresh')).toBe(0);
      await page.keyboard.press('Escape');

      await page.getByRole('link', { name: 'Open Score Explorer' }).click();
      await button(page, 'Import scores').click();
      await button(page, 'Scan scores').click();
      await expect.poll(() => state.calls('score_scan')).toBe(1);
      await expect(page.getByText(/Checking lazer files · 512 processed/)).toBeVisible();
      state.scanTotal = 900;
      await expect(page.getByText(/Checking lazer files · 512 of 900/)).toBeVisible();
      if (duringScan === 'return to Toolbox')
        await page.getByRole('link', { name: 'Back to Toolbox' }).click();
      await open.click();
      await expect(dialog).toContainText('Scanning game folders');
      await expect(dialog).not.toContainText('saved folders');
      await expect(button(page, 'Refresh library')).toHaveCount(0);
      await expect(dialog.getByRole('button', { name: 'Add installation' })).toHaveCount(0);
      if (duringScan === 'stay in Score Explorer') {
        await page.keyboard.press('Escape');
        state.finish();
        await expect(page.getByText(/4 folders scanned/)).toBeVisible();
        await open.click();
      } else state.finish();
      await expect(button(page, 'Play Afterglow by Mori')).toBeVisible();
      await expect(dialog).not.toContainText('Scanning game folders');
      await expect(button(page, 'Refresh library')).toHaveCount(0);
      expect(state.calls('score_scan')).toBe(1);
      expect(state.calls('music_refresh')).toBe(0);
      expect(state.calls('score_add_source')).toBe(0);
    },
  );
}

test('music distinguishes read failures, offline drives and no installations', async ({ page }) => {
  const state = await musicIndexFixture(page);
  state.offline = true;
  state.saved = 1;
  state.available = 0;
  await page.goto(toolbox);
  const open = button(page, 'Browse music');
  const dialog = browser(page);
  await open.click();
  await expect(dialog).toContainText('Couldn’t check saved folders');
  await expect(dialog).not.toContainText('Private folder information');
  state.offline = false;
  await button(page, 'Try again').click();
  await expect(dialog).toContainText('Saved folders unavailable');
  await page.keyboard.press('Escape');
  state.saved = 0;
  await open.click();
  await expect(dialog).toContainText('No songs yet');
  await dialog.getByRole('link', { name: 'Game installations in Global Settings' }).click();
  await expect(page).toHaveURL(/#api$/);
  await expect(dialog).toHaveCount(0);
  expect(state.calls('music_refresh')).toBe(0);
  expect(state.calls('score_scan')).toBe(0);
});

test('cancelling a score scan does not launch another scan from music', async ({ page }) => {
  const state = await musicIndexFixture(page);
  state.cancel = true;
  await page.goto(toolbox + '#score-explorer');
  await button(page, 'Import scores').click();
  await button(page, 'Scan scores').click();
  await expect.poll(() => state.calls('score_scan')).toBe(1);
  await button(page, 'Browse music').click();
  await expect(browser(page)).toContainText('Scanning game folders');
  state.finish();
  await expect(browser(page)).toContainText('No songs indexed in this app');
  await expect(button(page, 'Refresh library')).toHaveCount(0);
  expect(state.calls('music_refresh')).toBe(0);
});

test('music scopes same-name collections by client and keeps search independent of the app', async ({
  page,
}) => {
  await page.goto(toolbox + '#score-explorer');
  await button(page, 'Try sample').click();
  const scores = page.getByRole('searchbox', { name: 'Search scores' });
  await scores.fill('Afterglow');
  await button(page, 'Browse music').click();
  const dialog = browser(page);
  const search = dialog.getByRole('searchbox', { name: 'Search songs' });
  const client = dialog.getByLabel('Collection client');
  const collection = dialog.getByLabel('Collection', { exact: true });
  await dialog.getByRole('button', { name: 'Play all' }).focus();
  await page.keyboard.press('/');
  await expect(search).toBeFocused();
  await expect(collection.locator('option').filter({ hasText: 'Practice' })).toHaveCount(2);
  await search.fill('Kinu');
  await client.selectOption('stable');
  await expect(collection.locator('option').filter({ hasText: 'Practice' })).toHaveCount(1);
  await collection.selectOption('sample-practice');
  await client.selectOption('lazer');
  await expect(collection).toHaveValue('');
  await expect(search).toHaveValue('Kinu');
  await collection.selectOption('sample-practice-lazer');
  await expect(dialog.getByRole('listitem')).toHaveCount(1);
  await expect(button(page, 'Play Nightfall by Kinu')).toBeVisible();
  await button(page, 'Play all').click();
  await expect(player(page)).toContainText('Nightfall');
  await expect(scores).toHaveValue('Afterglow');
  await button(page, 'Browse music').click();
  await expect(client).toHaveValue('lazer');
  await expect(collection).toHaveValue('sample-practice-lazer');
  await expect(search).toHaveValue('Kinu');
  await button(page, 'Clear search songs').click();
  await expect(search).toBeFocused();
  await dialog.getByRole('button', { name: 'Shuffle', exact: true }).click();
  await expect(dialog).toHaveCount(0);
});
