import { expect, test, type Page } from '@playwright/test';

const hosts = {
  toolbox: process.env.MEDAL_TOOLBOX_PORT ?? '4420',
  standalone: process.env.MEDAL_APP_PORT ?? '4429',
};
const circuitHint = 'Complete a ranked osu! map rated 5 stars or higher with a full combo.';
const names = [
  'Star Trail',
  'Star Circuit',
  'Rising Star',
  'Starlight',
  'Starfall',
  'Twin Stars',
  'Starbound',
  'Morning Star',
  'Star Chaser',
  'Starstruck',
  'North Star',
  'Starry Night',
  'Distant Echo',
  ...Array.from({ length: 340 }, (_, i) => 'Challenge ' + (i + 1)),
];
const medals = names.map((name, index) => ({
  name,
  id: index + 1,
  category: ['Dedication', 'Skill', 'Skill', 'Hush-Hush', 'Beatmap Packs', 'Mod Introduction'][
    index % 6
  ],
  mode: ['osu!', 'osu!', 'osu!mania', 'Any', 'osu!catch', 'osu!taiko'][index % 6],
  description: index === 1 ? circuitHint : 'Keep your combo going to finish the challenge.',
}));
const progress = {
  username: 'KiteTempo',
  id: 101,
  updated: 1798209120,
  awards: [1, 3, 4, 7, 9, 10, ...Array.from({ length: 178 }, (_, i) => 14 + i)].map((id, i) => ({
    id,
    earned: '2026-0' + ((i % 9) + 1) + '-12T14:00:00Z',
  })),
};
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
async function fixture(page: Page, port: string, empty = false) {
  const state = {
    user: empty ? '' : progress.username,
    offline: false,
    hasCatalog: !empty,
    calls: [] as string[],
    delay: false,
  };
  let finish = () => {};
  await page.exposeFunction('medalTest', async (cmd: string, args: Record<string, unknown>) => {
    state.calls.push(cmd + (args.refresh ? ':refresh' : ''));
    if (cmd === 'default_username') {
      await new Promise((resolve) => setTimeout(resolve, 75));
      return state.user;
    }
    if (cmd === 'save_default_username') {
      state.user = String(args.username);
      return null;
    }
    if (cmd === 'medal_catalog') {
      expect(Object.keys(args)).toEqual(['refresh']);
      if (args.refresh && state.offline) throw Error('offline');
      if (args.refresh) state.hasCatalog = true;
      return state.hasCatalog ? { medals, updated: 1798200000 } : null;
    }
    if (cmd === 'medal_progress') {
      if (args.refresh && state.offline) throw Error('offline');
      if (args.refresh && state.delay)
        await new Promise<void>((resolve) => {
          finish = resolve;
        });
      return args.username === progress.username ? progress : null;
    }
    if (cmd === 'open_medal_reference') {
      expect(args).toEqual({});
      return;
    }
    if (cmd === 'update_startup' || cmd === 'update_preferences')
      return { enabled: false, mode: 'manual', always: false, version: '0.1.0' };
    if (cmd === 'score_sources') return [];
    if (cmd === 'osu_api_status')
      return { connected: false, saved: false, enabled: false, clientId: '' };
    return null;
  });
  await page.addInitScript(() => {
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: (cmd: string, args: unknown) =>
          (
            window as unknown as { medalTest: (c: string, a: unknown) => Promise<unknown> }
          ).medalTest(cmd, args ?? {}),
      },
    });
  });
  await page.goto('http://127.0.0.1:' + port + '/');
  if (port === hosts.toolbox) await page.getByRole('link', { name: 'Open Medal Browser' }).click();
  return { state, release: () => finish() };
}
async function capture(page: Page, name: string) {
  if (!process.env.MEDAL_EVIDENCE) return;
  await page.evaluate(async () => {
    await document.fonts.ready;
    window.scrollTo(0, 0);
  });
  await page.screenshot({
    path: process.env.MEDAL_EVIDENCE + '/' + name + '.png',
    fullPage: true,
    animations: 'disabled',
  });
}

for (const [host, port] of Object.entries(hosts)) {
  test(
    host + ' keeps the selected medal through views and remembers the view on restart',
    async ({ page }) => {
      await page.setViewportSize({ width: 1520, height: 960 });
      const { state } = await fixture(page, port);
      await expect(button(page, 'List')).toHaveAttribute('aria-pressed', 'true');
      await expect(page.getByText('184 earned', { exact: true })).toBeVisible();
      expect(state.calls.filter((c) => c.endsWith(':refresh'))).toEqual([]);
      await page.keyboard.press('/');
      const search = page.getByRole('searchbox', { name: 'Search medals' });
      await expect(search).toBeFocused();
      await search.fill('star');
      await expect(page.getByText('12 matches · 6 earned · 6 remaining')).toBeVisible();
      await button(page, 'Inspect Star Circuit').press('Enter');
      await expect(page.getByText(circuitHint)).toBeVisible();
      await capture(page, host + '-list');
      await button(page, 'Open Osekai Inex').click();
      await expect.poll(() => state.calls.includes('open_medal_reference')).toBeTruthy();
      await button(page, 'Gallery').click();
      await expect(button(page, 'Inspect Star Circuit')).toHaveAttribute('aria-pressed', 'true');
      await capture(page, host + '-gallery');
      await button(page, 'Close medal details').press('Escape');
      await expect(button(page, 'Inspect Star Circuit')).toBeFocused();
      await button(page, 'List').click();
      await button(page, 'Inspect Starry Night').click();
      await button(page, 'Gallery').click();
      await expect(button(page, 'Inspect Starry Night')).toHaveAttribute('aria-pressed', 'true');
      await search.fill('');
      await page.getByLabel('Status', { exact: true }).selectOption('remaining');
      await button(page, 'Inspect Starry Night').click();
      await page
        .getByRole('main')
        .getByRole('button', { name: 'Global Settings', exact: true })
        .click();
      await expect(page.getByLabel('Default osu! username', { exact: true })).toBeFocused();
      await button(page, 'Back to medals').click();
      await expect(button(page, 'Inspect Starry Night')).toBeFocused();
      await expect(page.getByLabel('Status', { exact: true })).toHaveValue('remaining');
      if (host === 'toolbox') {
        await page.getByRole('link', { name: 'Back to Toolbox' }).click();
        await page.getByRole('link', { name: 'Open Medal Browser' }).click();
        await expect(search).toHaveValue('');
        await expect(button(page, 'Inspect Starry Night')).toBeFocused();
        await expect(button(page, 'Inspect Starry Night')).toBeVisible();
      } else await expect(page.getByText('Back to Toolbox')).toHaveCount(0);
      const reopened = await page.context().newPage();
      await fixture(reopened, port, true);
      await expect(button(reopened, 'Gallery')).toHaveAttribute('aria-pressed', 'true');
      await reopened.close();
      state.offline = true;
      await page.reload();
      await expect(button(page, 'Gallery')).toHaveAttribute('aria-pressed', 'true');
      await button(page, 'Refresh progress').click();
      await expect(page.getByText(/Showing saved progress/)).toBeVisible();
      await button(page, 'Refresh catalog').click();
      await expect(page.getByText(/Showing the saved catalog/)).toBeVisible();
      await expect(button(page, 'Inspect Star Circuit')).toBeVisible();
      await button(page, 'List').click();
      await page.reload();
      await expect(button(page, 'List')).toHaveAttribute('aria-pressed', 'true');
      await page.setViewportSize({ width: 490, height: 740 });
      await button(page, 'Inspect Star Trail').click();
      await expect(page.getByText('12 Jan 2026')).toBeVisible();
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
        490,
      );
      await capture(page, host + '-compact');
      await button(page, 'Gallery').click();
      await expect(button(page, 'Close medal details')).toBeVisible();
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
        490,
      );
      await capture(page, host + '-compact-gallery');
      await button(page, 'List').click();
      await button(page, 'Next page').click();
      await expect(button(page, 'Next page')).toBeFocused();
      await button(page, 'Next page').press('Enter');
      await expect(button(page, 'Inspect Challenge 12')).toBeVisible();
      await search.fill('nonexistent');
      await button(page, 'Clear filters').click();
      await expect(search).toHaveValue('');
      await expect(search).toBeFocused();
    },
  );
}

for (const [host, port] of Object.entries(hosts))
  test(
    host + ' no catalog, offline retry, shared setting, late player response and unknown status',
    async ({ page }) => {
      const { state, release } = await fixture(page, port, true);
      await expect(page.getByText('No saved medal catalog')).toBeVisible();
      state.offline = true;
      await button(page, 'Download catalog').click();
      await expect(button(page, 'Retry download')).toBeVisible();
      state.offline = false;
      await button(page, 'Retry download').click();
      await expect(page.getByLabel('Status', { exact: true })).toBeDisabled();
      await expect(page.getByText('Unknown', { exact: true }).first()).toBeVisible();
      await button(page, 'Set username').click();
      await expect(page.getByLabel('Default osu! username', { exact: true })).toBeFocused();
      await page.getByLabel('Default osu! username', { exact: true }).fill(progress.username);
      await button(page, 'Save username').click();
      await expect(page.getByText('Username saved.')).toBeVisible();
      await button(page, 'Back to medals').click();
      await expect(page.getByText('184 earned', { exact: true })).toBeVisible();
      await page.getByLabel('Status', { exact: true }).selectOption('remaining');
      await expect(button(page, 'Inspect Star Trail')).toHaveCount(0);
      state.delay = true;
      await button(page, 'Refresh progress').click();
      await expect.poll(() => state.calls.includes('medal_progress:refresh')).toBeTruthy();
      state.user = 'SecondPlayer';
      await page.evaluate(() => window.dispatchEvent(new Event('focus')));
      await expect(page.getByText('SecondPlayer')).toBeVisible();
      release();
      await expect(page.getByText('Progress unknown', { exact: true })).toBeVisible();
      await expect(page.getByLabel('Status', { exact: true })).toBeDisabled();
      await expect(page.getByText('184 earned', { exact: true })).toHaveCount(0);
      await expect(button(page, 'Inspect Star Trail')).toBeVisible();
      await capture(page, 'unknown-player');
    },
  );
