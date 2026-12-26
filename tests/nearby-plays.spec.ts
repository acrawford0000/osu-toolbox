import { expect, test, type Page } from '@playwright/test';
import { sample } from '../modules/score-explorer/src/sample';

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const earned = '2026-01-02T01:03:00+01:00';
const plays = [
  ['Nightfall', '2026-01-01T23:48:00Z', 42],
  ['Daybreak', '2026-01-02T00:18:00Z', 42],
  ['Later', '2026-01-02T00:18:00.001Z', 42],
  ['Earlier', '2026-01-01T23:47:59.999Z', 42],
  ['Wrong account', earned, 43],
  ['Name only', earned, null],
] as const;
async function start(page: Page, scenario = 'ready', standalone = false, theme = 'dark') {
  const scores = plays.map(([title, date, playerId], i) => ({
    ...sample()[i]!,
    title,
    playerId,
    date,
    player: playerId === 42 ? 'PastName' : 'NightOwl',
    mapHash: 'a'.repeat(32),
    status: 'Ready',
    hasArtwork: false,
  }));
  await page.addInitScript(
    ({ scenario, scores, earned, theme }) => {
      localStorage.setItem('osu-toolbox.theme.v1', theme);
      localStorage.setItem(
        'osu-toolbox.explorer.v1.nameLinks',
        JSON.stringify([{ from: 'id:43', to: 'id:42' }]),
      );
      const player = { username: 'NightOwl', delay: 0, unreadable: false };
      Object.assign(window, {
        player,
        isTauri: true,
        __TAURI_INTERNALS__: {
          transformCallback: () => 1,
          async invoke(cmd: string) {
            switch (cmd) {
              case 'update_startup':
              case 'update_preferences':
                return { enabled: false, mode: 'manual', always: false, version: '0.1.0' };
              case 'score_sources':
                return [];
              case 'default_username':
                if (player.unreadable) throw new Error('Unavailable');
                const name = player.username;
                if (player.delay) await new Promise((resolve) => setTimeout(resolve, player.delay));
                return name;
              case 'medal_catalog':
                return {
                  updated: 1780000000,
                  medals: ['Midnight Star', 'Hidden Star'].map((name, i) => ({
                    name,
                    id: i + 1,
                    category: 'Skill',
                    mode: 'osu!',
                    description: 'Complete a ranked map.',
                  })),
                };
              case 'medal_progress':
                return scenario === 'unknown' || player.username !== 'NightOwl'
                  ? null
                  : {
                      username: 'NightOwl',
                      id: 42,
                      updated: 1780000000,
                      awards: [{ id: 1, earned: scenario === 'invalid' ? '2026-01-02' : earned }],
                    };
              case 'score_storage':
                return { ready: scenario !== 'empty', choices: [] };
              case 'score_progress':
                return { scan: { phase: 'idle' }, calculation: { running: false, updates: [] } };
              case 'score_replays':
                return { available: [], warning: false };
              case 'score_snapshot':
                if (scenario === 'delay') await new Promise((resolve) => setTimeout(resolve, 1300));
                return new TextEncoder().encode(
                  JSON.stringify({ scores: scenario === 'other' ? scores.slice(4) : scores }),
                ).buffer;
              default:
                return null;
            }
          },
        },
      });
    },
    { scenario, scores, earned, theme },
  );
  const port = standalone
    ? (process.env.MEDAL_APP_PORT ?? '4429')
    : (process.env.MEDAL_TOOLBOX_PORT ?? '4420');
  await page.goto('http://127.0.0.1:' + port + '/' + (standalone ? '' : '#medal-browser'));
  await expect(
    page.getByText(scenario === 'unknown' ? 'Progress unknown' : '1 earned', { exact: true }),
  ).toBeVisible();
}
async function capture(page: Page, name: string) {
  if (!process.env.NEARBY_EVIDENCE) return;
  await page.evaluate(async () => {
    await document.fonts.ready;
    window.scrollTo(0, 0);
  });
  await page.screenshot({
    path: process.env.NEARBY_EVIDENCE + '/' + name + '.png',
    fullPage: true,
    animations: 'disabled',
  });
}
for (const gallery of [false, true]) {
  const mode = gallery ? 'Gallery' : 'List';
  test(
    mode + ' uses account IDs across UTC midnight and returns to the selection',
    async ({ page }) => {
      if (gallery) await page.setViewportSize({ width: 420, height: 810 });
      await start(page, 'ready', false, gallery ? 'light' : 'dark');
      if (gallery) await button(page, 'Gallery').click();
      await page.getByRole('searchbox').fill('Midnight');
      await button(page, 'Inspect Midnight Star').click();
      await capture(page, mode + '-detail');
      await button(page, 'View nearby plays').press('Enter');
      await expect(page.getByText('NightOwl · osu! ID 42')).toBeVisible();
      await expect(page.getByText('UTC · 2026-01-01 23:48:00 – 2026-01-02 00:18:00')).toBeVisible();
      await expect(page.getByText(/2 candidate plays/)).toBeVisible();
      await expect(page.getByText(/Nightfall/)).toBeVisible();
      await expect(page.getByText(/Daybreak/)).toBeVisible();
      await expect(page.getByText(/Wrong account|Name only|Earlier|Later/)).toHaveCount(0);
      await expect(page.locator('main')).toBeFocused();
      expect(await page.evaluate(() => JSON.stringify(history.state) + location.href)).not.toMatch(
        /NightOwl|Midnight|2026-/,
      );
      await capture(page, mode + '-plays');
      const interval = page.getByLabel('Time before and after');
      await interval.selectOption('5');
      await expect(page.getByText('No plays in this interval')).toBeVisible();
      await interval.selectOption('30');
      await expect(page.getByText(/4 candidate plays/)).toBeVisible();
      if (gallery) await page.goBack();
      else await button(page, 'Back to medal').click();
      await expect(button(page, 'Inspect Midnight Star')).toBeFocused();
      await expect(button(page, 'View nearby plays')).toBeVisible();
      await expect(page.getByRole('searchbox')).toHaveValue('Midnight');
      await page.goForward();
      await expect(interval).toHaveValue('30');
      await expect(page.getByText(/4 candidate plays/)).toBeVisible();
      await page.goBack();
      await expect(button(page, 'Inspect Midnight Star')).toBeFocused();
      await page.keyboard.press('Escape');
      await expect(button(page, 'View nearby plays')).toHaveCount(0);
    },
  );
}
async function changePlayer(page: Page, username: string, delay = 0, unreadable = false) {
  await page.evaluate((next) => Object.assign(Reflect.get(window, 'player'), next), {
    username,
    delay,
    unreadable,
  });
}

for (const username of ['OtherPlayer', '']) {
  test(
    'Forward hides the previous award after the player is ' + (username ? 'changed' : 'cleared'),
    async ({ page }) => {
      await start(page);
      await button(page, 'Inspect Midnight Star').click();
      await button(page, 'View nearby plays').click();
      await expect(page.getByText(/2 candidate plays/)).toBeVisible();
      await page.goBack();
      await expect(button(page, 'View nearby plays')).toBeVisible();
      await changePlayer(page, username, 750);
      await page.goForward();
      await expect(page.getByText('Checking default player…')).toBeVisible();
      const privateDetails = page.getByText(/NightOwl|Midnight Star|Nightfall|Daybreak|osu! ID 42/);
      await expect(privateDetails).toHaveCount(0);
      await expect(page.getByText('Nearby plays unavailable')).toBeVisible();
      await expect(privateDetails).toHaveCount(0);
      await button(page, 'Back to medal').click();
      await expect(button(page, 'Inspect Midnight Star')).toBeVisible();
      await expect(button(page, 'View nearby plays')).toHaveCount(0);
    },
  );
}

test('Nearby plays rechecks the shared player on focus and while open', async ({ page }) => {
  await start(page);
  await button(page, 'Inspect Midnight Star').click();
  await button(page, 'View nearby plays').click();
  await expect(page.getByText(/2 candidate plays/)).toBeVisible();
  await changePlayer(page, 'NightOwl', 750);
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await expect(page.getByText('Checking default player…')).toBeVisible();
  await expect(page.getByText(/NightOwl|Nightfall/)).toHaveCount(0);
  await changePlayer(page, '', 0, true);
  await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
  await expect(page.getByText('Nearby plays unavailable')).toBeVisible();
  await changePlayer(page, 'NightOwl');
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await expect(page.getByText(/2 candidate plays/)).toBeVisible();
  await changePlayer(page, 'OtherPlayer');
  await expect(page.getByText('Nearby plays unavailable')).toBeVisible({ timeout: 6000 });
  await expect(page.getByText(/NightOwl|Midnight Star|Nightfall|Daybreak/)).toHaveCount(0);
});

for (const scenario of ['empty', 'other', 'delay']) {
  test(scenario + ' history keeps return available', async ({ page }) => {
    await start(page, scenario);
    await button(page, 'Inspect Midnight Star').click();
    await button(page, 'View nearby plays').click();
    await expect(
      page.getByText(
        scenario === 'empty'
          ? 'No local scores open'
          : scenario === 'other'
            ? 'No local plays assigned to this account'
            : 'Opening library…',
        { exact: true },
      ),
    ).toBeVisible();
    await capture(page, scenario);
    if (scenario === 'empty') {
      await page.getByRole('main').getByRole('button', { name: 'Library & settings' }).click();
      await expect(page.getByRole('heading', { name: 'Library & settings' })).toBeVisible();
      await page.goBack();
      await expect(page.getByText('No local scores open')).toBeVisible();
    }
    await button(page, 'Back to medal').click();
    await expect(button(page, 'Inspect Midnight Star')).toBeFocused();
    await page.getByRole('link', { name: 'Back to Toolbox' }).click();
    await page.getByRole('link', { name: 'Open Score Explorer' }).click();
    await expect(page.getByRole('heading', { name: 'Explore scores' })).toBeVisible();
    await expect(button(page, 'Back to medal')).toHaveCount(0);
  });
}
for (const scenario of ['standalone', 'unknown', 'invalid', 'remaining']) {
  test(scenario + ' offers no nearby shortcut', async ({ page }) => {
    await start(page, scenario, scenario === 'standalone');
    await button(
      page,
      scenario === 'remaining' ? 'Inspect Hidden Star' : 'Inspect Midnight Star',
    ).click();
    await expect(button(page, 'Open Osekai Inex')).toBeVisible();
    await expect(button(page, 'View nearby plays')).toHaveCount(0);
    if (scenario === 'standalone') await capture(page, 'standalone');
  });
}

test('sample scores stay separate until the player explicitly opens local history', async ({
  page,
}) => {
  await start(page, 'empty');
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Open Score Explorer' }).click();
  await button(page, 'Try sample').click();
  await expect(page.getByText('Fictional sample', { exact: true })).toBeVisible();
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Open Medal Browser' }).click();
  await button(page, 'Inspect Midnight Star').click();
  await button(page, 'View nearby plays').click();
  await expect(page.getByText('Sample scores are excluded')).toBeVisible();
  await button(page, 'Open imported scores').click();
  await expect(page.getByText(/2 candidate plays/)).toBeVisible();
  await button(page, 'Back to medal').click();
  await expect(button(page, 'Inspect Midnight Star')).toBeFocused();
});
