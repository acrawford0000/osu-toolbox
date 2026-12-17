import { expect, test, type Page } from '@playwright/test';

const toolbox = 'http://127.0.0.1:4420/';
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const link = (page: Page, name: string) => page.getByRole('link', { name, exact: true });
const title = (page: Page, name: string) =>
  expect(page.getByRole('heading', { level: 1, name, exact: true })).toBeVisible();

// Playwright's mouse API exposes only the three primary buttons. Send the side
// buttons through Chromium so the browser performs the default history action.
async function mouseHistory(page: Page, button: 'back' | 'forward') {
  const session = await page.context().newCDPSession(page);
  try {
    const click = { button, x: 640, y: 420, clickCount: 1 };
    await session.send('Input.dispatchMouseEvent', {
      ...click,
      type: 'mousePressed',
      buttons: button === 'back' ? 8 : 16,
    });
    await session.send('Input.dispatchMouseEvent', { ...click, type: 'mouseReleased', buttons: 0 });
  } finally {
    await session.detach();
  }
}

for (const embedded of [true, false]) {
  const host = embedded ? 'Toolbox' : 'Standalone';
  test(host + ' · Chart opens on Players and tracks tab changes once', async ({ page }) => {
    await page.goto(embedded ? toolbox : 'http://127.0.0.1:4423/');
    if (embedded) await link(page, 'Open osu! Chart').click();
    await title(page, 'Players');
    await button(page, 'Settings').click();
    await button(page, 'Back to players').click();
    await button(page, 'Chart').click();
    await button(page, 'Chart').click();
    await button(page, 'Settings').click();
    await expect(button(page, 'Back to chart')).toBeVisible();
    await mouseHistory(page, 'back');
    await title(page, 'Compare players');
    await mouseHistory(page, 'back');
    await title(page, 'Players');
    await mouseHistory(page, 'forward');
    await title(page, 'Compare players');
    await page.goForward();
    await title(page, 'Settings');
    await expect(button(page, 'Back to chart')).toBeVisible();
    await page.goBack();
    await page.goBack();
    await page.goBack();
    await expect(button(page, 'Back to players')).toBeVisible();
    await button(page, 'Chart').click();
    await title(page, 'Compare players');
    await page.goBack();
    await expect(button(page, 'Back to players')).toBeVisible();
  });

  test(host + ' · Score Explorer restores tabs, presets and the last search', async ({ page }) => {
    await page.goto(embedded ? toolbox : 'http://127.0.0.1:4422/');
    if (embedded) await link(page, 'Open Score Explorer').click();
    await button(page, 'Try sample').click();
    const search = page.getByRole('searchbox');
    await search.fill('glow');
    const play = page.getByRole('button', { name: /^Inspect Afterglow/ });
    await expect(play).toBeVisible();
    await play.click();
    const details = page.getByRole('dialog', { name: 'Play details' });
    await expect(details).toBeVisible();
    await mouseHistory(page, 'back');
    await expect(details).toBeHidden();
    await expect(play).toBeFocused();
    await mouseHistory(page, 'forward');
    await expect(details).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(play).toBeFocused();
    await button(page, 'Full combos').click();
    await button(page, 'Progression').click();
    await button(page, 'Retry list').click();
    await button(page, 'Compare players').click();
    await button(page, 'Library & settings').click();
    await title(page, 'Library & settings');
    for (const expected of ['Compare players', 'Retry list', 'Progression', 'Explore scores']) {
      await mouseHistory(page, 'back');
      await title(page, expected);
    }
    await expect(button(page, 'Full combos')).toHaveAttribute('aria-current', 'page');
    await page.goBack();
    await expect(button(page, '1× miss chokes')).toHaveAttribute('aria-current', 'page');
    await expect(search).toHaveValue('glow');
    await expect(play).toBeVisible();
    await expect(details).toBeHidden();
    await page.goForward();
    await expect(button(page, 'Full combos')).toHaveAttribute('aria-current', 'page');
  });
}

test('Toolbox · explicit home, Global Settings and app sessions share browser history', async ({
  page,
}) => {
  await page.goto(toolbox);
  const start = await page.evaluate(() => history.length);
  await link(page, 'Tools').click();
  expect(await page.evaluate(() => history.length)).toBe(start);
  await link(page, 'Open osu! Chart').click();
  await button(page, 'View chart').click();
  await link(page, 'Back to Toolbox').click();
  await link(page, 'Global Settings').click();
  await link(page, 'Back to Toolbox').click();
  await link(page, 'Open Score Explorer').click();
  await button(page, 'Library & settings').click();
  for (const expected of [
    'Explore scores',
    'Tools',
    'Global Settings',
    'Tools',
    'Compare players',
    'Players',
    'Tools',
  ]) {
    await page.goBack();
    await title(page, expected);
    await expect(page.getByRole('main')).toBeFocused();
  }
  for (const expected of [
    'Players',
    'Compare players',
    'Tools',
    'Global Settings',
    'Tools',
    'Explore scores',
    'Library & settings',
  ]) {
    await page.goForward();
    await title(page, expected);
  }
});
