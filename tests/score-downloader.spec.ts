import { recording } from './replay-recording';
import { test, expect, type Page } from '@playwright/test';

async function install(
  page: Page,
  scenario: 'normal' | 'stable' | 'lazer' | 'partial' | 'offline' | 'disconnected' = 'normal',
) {
  await page.addInitScript(
    ({ data, scenario }) => {
      Object.defineProperty(navigator, 'userAgent', { value: 'Windows' });
      const requests: string[] = [];
      let failure = true;
      let firstGrant = scenario === 'normal';
      Object.assign(window, {
        isTauri: true,
        __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
        requests,
        __TAURI_INTERNALS__: {
          transformCallback: () => 1,
          unregisterCallback: () => {},
          invoke: async (name: string, args: Record<string, string | number>) => {
            if (name.startsWith('downloader_') || name === 'viewer_online')
              requests.push(name + ' ' + JSON.stringify(args));
            switch (name) {
              case 'downloader_leaderboard':
                return Array.from({ length: 7 }, (_, i) => ({
                  id: String(981000000 + i),
                  username: 'Player ' + (i + 1),
                  beatmapId: args.id,
                  beatmapsetId: null,
                  checksum: 'a'.repeat(32),
                  artist: 'Anzu',
                  title: 'Glass Horizon',
                  version: 'Prism',
                  stars: 6.8,
                  rank: 'S',
                  accuracy: 0.98,
                  combo: 1200,
                  score: 999999 - i,
                  pp: 310,
                  misses: 0,
                  mods: [],
                  endedAt: '2025-09-01T09:35:00Z',
                  hasReplay: i !== 6,
                }));
              case 'downloader_scores': {
                const { username, mode, category, offset } = args;
                if (username === 'missing') throw 'Player not found';
                if (category === 'pinned' && failure) {
                  failure = false;
                  throw 'Connection lost';
                }
                const names = [
                  'Glass Horizon',
                  'Amber Lights',
                  'Signal Bloom',
                  'After the Rain',
                  'Paper Moons',
                  'Orbit Shift',
                  'In Transit',
                  'Violet Hour',
                  'Cloud Atlas',
                ];
                const scores = Array.from({ length: category === 'best' ? 100 : 3 }, (_, i) => {
                  const n = Number(offset) + i;
                  return {
                    id: String(875000000 + n),
                    beatmapsetId: null,
                    beatmapId: 1200 + n,
                    checksum: 'a'.repeat(32),
                    title: names[n] ?? 'Track ' + (n + 1),
                    artist: ['Anzu', 'Kite', 'Mika', 'Somni'][n] ?? 'Melo',
                    version: ['Prism', 'Extra', 'Barrage', 'Insane'][n] ?? 'Nightfall',
                    rank: 'S',
                    accuracy: 0.9962 - i / 1000,
                    pp: 542 - n,
                    score: 985310,
                    combo: 1482,
                    misses: 0,
                    stars: 6.81,
                    endedAt: '2025-09-01T09:35:00Z',
                    hasReplay: n % 17 !== 3,
                    mods: i === 0 ? ['HD', 'DT'] : ['HR'],
                  };
                });
                return {
                  scores,
                  player: { username, id: 125 },
                  nextOffset: category === 'best' && offset === 0 ? 100 : null,
                };
              }
              case 'downloader_map':
                return {
                  rating:
                    args.scoreId === '875000001'
                      ? {
                          stars: 7.2,
                          mode: 0,
                          mods: 16,
                          rate: 1,
                          base: { mode: 0, cs: 4, ar: 9, od: 7, hp: 5 },
                        }
                      : null,
                };
              case 'downloader_folder':
                return { token: 'testGrant', name: 'Replays' };
              case 'downloader_save':
                if (String(args.id).startsWith('981'))
                  await new Promise((resolve) => setTimeout(resolve, 900));
                return 'score-' + args.id + '.osr';
              case 'viewer_online':
                return data;
              case 'viewer_installed_skins':
                return [];
              case 'score_sources':
                if (scenario === 'disconnected')
                  return [{ kind: 'lazer', path: 'Offline drive', available: false, id: 'game2' }];
                if (scenario === 'stable' || scenario === 'lazer')
                  return [
                    {
                      kind: scenario,
                      path: 'Single installation',
                      available: true,
                      id: scenario === 'stable' ? 'game1' : 'game2',
                    },
                  ];
                return [
                  {
                    kind: 'stable',
                    path: 'Test installation',
                    available: scenario !== 'offline',
                    id: 'game1',
                  },
                  { kind: 'stable', path: 'Old archive', available: true, id: 'archive' },
                  { kind: 'lazer', path: 'Test lazer', available: true, id: 'game2' },
                ];
              case 'downloader_authorize':
                if (firstGrant) {
                  firstGrant = false;
                  return null;
                }
                if (args.target === 'game1' && (!args.secondary || args.secondary === 'game2'))
                  return 'nativeGrant';
                if (args.target === 'game2' && !args.secondary) return 'lazerGrant';
                throw 'Unexpected installation';
              case 'downloader_import':
                if (scenario === 'stable') {
                  const progress = args.progress as unknown as {
                    onmessage: (stage: string) => void;
                  };
                  for (const stage of ['Downloading mapset', 'Installing map in stable']) {
                    progress.onmessage(stage);
                    await new Promise((resolve) => setTimeout(resolve, 600));
                  }
                }
                if (args.target === 'lazerGrant')
                  return {
                    message: 'Installed in lazer',
                    failed: false,
                    pending: false,
                    ready: true,
                  };
                if (args.target !== 'nativeGrant') throw 'Invalid destination';
                if (scenario === 'partial')
                  return {
                    message:
                      'Installed in stable · lazer: The launcher exited with an error. Check the game and retry.',
                    failed: true,
                    partial: true,
                    retry: 'lazer',
                    pending: false,
                    ready: true,
                  };
                return {
                  message: 'Installed in stable',
                  failed: false,
                  pending: false,
                  ready: true,
                };
              case 'score_storage':
                return { ready: false, choices: [] };
              case 'score_update':
                return { completed: 1, skipped: true, cancelled: false, errors: [] };
              case 'score_progress':
                return { scan: { phase: 'idle' }, calculation: { running: false, updates: [] } };
              case 'update_startup':
                return { enabled: false, installed: false, mode: 'manual', configured: false };
              case 'window_fullscreen':
                return false;
              default:
                return null;
            }
          },
        },
      });
    },
    { data: recording(), scenario },
  );
}

test('toolbox leaderboard exports three at a time, cancels and resumes without duplicate saves', async ({
  page,
}) => {
  await install(page);
  await page.goto('http://127.0.0.1:4420/#score-downloader');
  const button = (name: string) => page.getByRole('button', { name, exact: true });
  await button('Beatmaps').click();
  const input = page.getByRole('searchbox', { name: 'Beatmap ID or link' });
  await input.fill('https://osu.ppy.sh/beatmapsets/99');
  await input.press('Enter');
  await expect(page.getByText(/Enter a beatmap difficulty ID/)).toBeVisible();
  await input.fill('https://osu.ppy.sh/beatmapsets/99#mania/1234');
  await input.press('Enter');
  await button('Details for Player 2').click();
  const calls = () => page.evaluate(() => Reflect.get(window, 'requests') as string[]);
  expect(await calls()).toContain('downloader_leaderboard {"id":1234,"mode":3}');
  await expect(page.getByRole('checkbox', { name: '#7', exact: true })).toBeDisabled();
  await button('View replay').click();
  await expect(page.getByRole('slider', { name: 'Replay position' })).toBeVisible();
  await page.goBack();
  await expect(button('Details for Player 2')).toBeFocused();
  await button('Export all .osr').click();
  await expect(page.getByText(/3 active/)).toBeVisible();
  await button('Cancel').click();
  await expect(button('Resume')).toBeVisible();
  const saves = async () => (await calls()).filter((r) => r.startsWith('downloader_save'));
  expect(await saves()).toHaveLength(3);
  await button('Resume').click();
  await expect(page.getByText(/6 saved/)).toBeVisible();
  expect(new Set(await saves()).size).toBe(6);
  expect(await saves()).toHaveLength(6);
  await button('Player scores').click();
  await expect(page.getByRole('searchbox', { name: 'Player name' })).toHaveValue('');
  await button('Beatmaps').click();
  await expect(button('Details for Player 2')).toHaveAttribute('aria-pressed', 'true');
  const first = page.getByRole('checkbox', { name: '#1', exact: true });
  await first.check();
  await page.getByLabel('Game mode').selectOption('1');
  await expect(first).not.toBeChecked();
  await expect(button('Export all .osr')).toBeVisible();
  expect(await calls()).toContain('downloader_leaderboard {"id":1234,"mode":1}');
});
test('toolbox preserves a scrolled selection through Downloads and Replay Viewer', async ({
  page,
}) => {
  await install(page);
  await page.setViewportSize({ width: 1360, height: 850 });
  await page.goto('http://127.0.0.1:4420');
  const query = page.getByRole('searchbox', { name: 'Find an app or task' });

  await page.getByRole('link', { name: 'Open Replay Viewer' }).click();
  await page.getByRole('button', { name: 'Skins', exact: true }).click();
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await query.fill('downloader');
  await page.getByRole('link', { name: 'Open Score Downloader' }).click();

  const player = page.getByRole('searchbox', { name: 'Player name' });
  await player.fill('NoriSky');
  await player.press('Enter');
  const button = (name: string) => page.getByRole('button', { name, exact: true });
  const row = button('Details for Track 19');
  const checked = page.getByRole('checkbox', { name: '#19', exact: true });
  await checked.check();
  await row.click();
  const offset = () => row.evaluate((el) => el.closest('article')!.parentElement!.scrollTop);
  const top = await offset();
  expect(top).toBeGreaterThan(0);
  await button('Downloads').click();
  await page.goBack();
  await expect(row).toHaveAttribute('aria-pressed', 'true');
  await expect(checked).toBeChecked();
  await expect.poll(offset).toBe(top);
  await button('View replay').click();
  await expect(page.getByRole('slider', { name: 'Replay position' })).toBeVisible();
  await page.goBack();
  await expect(row).toBeFocused();
  await expect.poll(offset).toBe(top);
  await expect(player).toHaveValue('NoriSky');
  await page.goForward();
  await button('Skins').click();
  await button('Back to scores').click();
  await expect(row).toHaveAttribute('aria-pressed', 'true');
  await page.goForward();
  await expect(button('Back to scores')).toBeVisible();

  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await expect(query).toHaveValue('downloader');
  await expect(page.locator('[data-app-preview]')).toHaveAttribute(
    'data-app-preview',
    'score-downloader',
  );
});
test('toolbox downloads, retains selection and opens a score by URL', async ({ page }) => {
  await install(page);
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.setViewportSize({ width: 1360, height: 948 });
  await page.goto('http://127.0.0.1:4420');
  await page.getByRole('link', { name: 'Open Score Downloader' }).click();
  await page.getByRole('button', { name: /^Change theme,/ }).click();
  await page
    .getByRole('dialog')
    .getByRole('button', { name: 'Explorer Dark', exact: true })
    .click();
  const player = page.getByRole('searchbox', { name: 'Player name' });
  await player.fill('NoriSky');
  await player.press('Enter');
  const button = (name: string) => page.getByRole('button', { name, exact: true });
  await expect(button('Download all (188)')).toBeEnabled();
  const check = (n: number) => page.getByRole('checkbox', { name: '#' + n, exact: true });
  for (const i of [1, 2, 3]) await check(i).click();
  await expect(check(4)).toBeDisabled();
  await page.screenshot({ path: 'test-results/downloader-toolbox.png' });
  await button('Details for After the Rain').click();
  await expect(button('View replay')).toBeDisabled();
  await expect(page.getByText('Base 6.81', { exact: false })).toBeVisible();
  await button('Details for Amber Lights').click();
  await expect(page.getByText('7.20', { exact: false })).toBeVisible();
  await expect(page.getByText('10.0', { exact: true })).toBeVisible();
  await expect(page.getByText('5.2', { exact: true })).toBeVisible();
  await button('Import into game').click();
  await button('Import 1 into game').click();
  await expect(button('Save .osr')).toBeEnabled();
  await button('Import into game').click();
  await button('Import 1 into game').click();
  await expect
    .poll(() =>
      page.evaluate(() => (window as unknown as { requests: string[] }).requests.join(' ')),
    )
    .toContain('nativeGrant');
  await expect(page.getByText(/1 saved/)).toBeVisible();
  await button('Save .osr').click();
  // The shared native client paces replay requests.
  await expect(page.getByText(/1 saved/)).toBeVisible({ timeout: 12000 });
  await button('Save & watch').click();
  await expect(page.getByLabel('Game installation')).toHaveValue('game1');
  await expect(page.getByText(/Test installation.*scores.db/)).toBeVisible();
  await page.getByLabel('Game installation').selectOption('both');
  await button('Import 1 into game').click();
  await expect
    .poll(() =>
      page.evaluate(() =>
        (window as unknown as { requests: string[] }).requests
          .filter((r) => r.startsWith('downloader_authorize'))
          .at(-1),
      ),
    )
    .toContain('"secondary":"game2"');
  await expect
    .poll(
      () => page.evaluate(() => (window as unknown as { requests: string[] }).requests.join(' ')),
      { timeout: 15000 },
    )
    .toContain('https://osu.ppy.sh/scores/875000001');
  await expect(page.getByRole('slider', { name: 'Replay position' })).toBeVisible();
  await page.getByText('Back to scores', { exact: true }).click();
  await expect(button('Download selected (3)')).toBeEnabled();
  await button('Pinned').click();
  await expect(page.getByText('Connection lost')).toBeVisible();
  await button('Retry').click();
  await expect(button('Download all (3)')).toBeVisible();
  await button('#1s').click();
  for (const value of ['1', '2', '3', '0']) {
    await page.getByLabel('Game mode').selectOption(value);
    await expect(page.getByLabel('Game mode')).toHaveValue(value);
  }
  await button('Download all (3)').click();
  await button('Save as .osr files').click();
  // All three can now finish in one wave. The six-file test covers cancellation.
  await expect(page.getByText(/3 saved/)).toBeVisible();
  await page.setViewportSize({ width: 480, height: 780 });
  await expect(button('Details for Glass Horizon')).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(480);
  expect(errors).toEqual([]);
});

for (const scenario of ['stable', 'lazer', 'partial', 'offline', 'disconnected'] as const) {
  test('toolbox destination and retry · ' + scenario, async ({ page }) => {
    await install(page, scenario);
    await page.goto('http://127.0.0.1:4420');
    await page.getByRole('link', { name: 'Open Score Downloader' }).click();
    const player = page.getByRole('searchbox', { name: 'Player name' });
    await player.fill('NoriSky');
    await player.press('Enter');
    const button = (name: string) => page.getByRole('button', { name, exact: true });
    const grants = () =>
      page.evaluate(() =>
        (window as unknown as { requests: string[] }).requests
          .filter((r) => r.startsWith('downloader_authorize'))
          .map((r) => JSON.parse(r.slice(r.indexOf('{')))),
      );
    await button('Import into game').click();
    if (scenario === 'stable') {
      await expect(page.getByText('Downloading mapset', { exact: true })).toBeVisible();
      await expect(page.getByText('Installing map in stable', { exact: true })).toBeVisible();
    }
    if (scenario === 'disconnected') {
      await expect(page.getByText(/Your game installation is unavailable/i)).toBeVisible();
      await expect(page.getByRole('dialog')).toHaveCount(0);
      expect(await grants()).toEqual([]);
      return;
    }
    if (scenario === 'offline') {
      await expect(page.getByText(/first stable installation is unavailable/i)).toBeVisible();
      await expect(page.getByLabel('Game installation')).toHaveValue('game2');
      await expect(page.getByRole('option', { name: /archive/i })).toHaveCount(0);
      await page.keyboard.press('Escape');
      expect(await grants()).toEqual([]);
      return;
    }
    if (scenario === 'partial') {
      const select = page.getByLabel('Game installation');
      await expect(select).toHaveValue('game1');
      await select.selectOption('both');
      await button('Import 1 into game').click();
      await expect(page.getByText(/1 partial/)).toBeVisible();
      await expect(page.getByText(/The launcher exited with an error/)).toBeVisible();
      await button('Retry failed').click();
      await expect(page.getByText(/1 saved/)).toBeVisible({ timeout: 12000 });
      expect(await grants()).toEqual([
        { target: 'game1', secondary: 'game2', count: 1 },
        { target: 'game2', count: 1 },
      ]);
    } else {
      await expect(page.getByText(/1 saved/)).toBeVisible();
      await expect(page.getByRole('dialog')).toHaveCount(0);
      expect(await grants()).toEqual([
        { target: scenario === 'stable' ? 'game1' : 'game2', count: 1 },
      ]);
    }
  });
}
