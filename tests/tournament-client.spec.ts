import { expect, test, type Page } from '@playwright/test';
const toolbox = process.env.TOURNAMENT_TOOLBOX_PORT ?? '4420';
const standalone = process.env.TOURNAMENT_APP_PORT ?? '4434';
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const input = (page: Page, name: string) => page.getByRole('textbox', { name, exact: true });
for (const embedded of [true, false]) {
  const host = embedded ? 'Toolbox' : 'Standalone';
  const url = 'http://127.0.0.1:' + (embedded ? toolbox + '/#tournament-client' : standalone + '/');
  test(host + ' restores a match draft across Settings history', async ({ page }) => {
    await page.goto(url);
    const team = input(page, 'Left team');
    await team.fill('Northwind');
    await button(page, 'Settings').click();
    await page.goBack();
    await expect(team).toHaveValue('Northwind');
    await page.goForward();
    await expect(button(page, 'Settings')).toHaveAttribute('aria-current', 'page');
    await page.goBack();
    await expect(team).toHaveValue('Northwind');
  });
  test(
    host + ' runs a local series and keeps the capture window in sync',
    async ({ page, context }) => {
      await page.goto(url);
      const click = (name: string) => button(page, name).click();
      await expect(button(page, 'Start match')).toBeDisabled();
      await input(page, 'Left team').fill('Northwind');
      await input(page, 'Right team').fill('Orbit');
      await page.getByLabel('Series', { exact: true }).selectOption('3');
      await button(page, 'Start match').press('Enter');
      const left = input(page, 'Northwind total');
      const right = input(page, 'Orbit total');
      await expect(left).toBeFocused();
      const record = button(page, 'Record result');
      await click('Edit teams');
      await page.keyboard.press('Escape');
      await expect(button(page, 'Edit teams')).toBeFocused();
      await right.fill('0');
      for (const invalid of ['-1', '1.2', '1000000000000', '']) {
        await left.fill(invalid);
        await expect(record).toBeDisabled();
      }
      await left.fill('820000');
      await record.press('Enter');
      await expect(left).toBeFocused();
      const opened = page.waitForEvent('popup');
      await click('Open scoreboard');
      const output = await opened;
      const board = output.getByRole('region', { name: 'Scoreboard' });
      await expect(board).toContainText('820,000');
      await expect(output.getByRole('button')).toHaveCount(0);
      await output.reload();
      await expect(board).toContainText('Map 2');
      await context.setOffline(true);
      await left.fill('710123');
      await right.fill('730999');
      await click('Swap sides');
      await expect(left).toHaveValue('710123');
      await expect(board).not.toContainText('710');
      await expect(board).toContainText(/Orbit.*Northwind/);
      await left.fill('730999');
      await record.click();
      await expect(board).toContainText('Replay map 2');
      await left.fill('600001');
      await right.fill('599999');
      await click('Pause');
      await expect(record).toBeDisabled();
      await expect(board).toContainText('Intermission');
      await page.getByLabel('Layout', { exact: true }).selectOption('Score strip');
      await expect(board).not.toContainText('730,999');
      await page.getByRole('button', { name: /Change theme/ }).click();
      await click('Nord');
      await expect(output.locator('html')).toHaveAttribute('data-theme', 'nord');
      if (embedded) {
        await page.getByRole('link', { name: 'Back to Toolbox' }).click();
        await expect(page).toHaveURL(/#tools$/);
        await expect(board).toContainText('Intermission');
        await page.goBack();
        await expect(left).toHaveValue('600001');
      }
      await context.setOffline(false);
      await page.reload();
      await expect(left).toHaveValue('600001');
      await expect(page.getByLabel('Layout', { exact: true })).toHaveValue('Score strip');
      await click('Resume');
      await record.click();
      await expect(board).toContainText('Northwind wins');
      await expect(record).toHaveCount(0);
      await click('Undo last');
      await expect(board).not.toContainText('Northwind wins');
      await right.fill('800000');
      await record.click();
      await click('Correct result 1, map 1');
      const dialog = page.getByRole('dialog');
      await dialog.getByLabel('Orbit total').fill('999999');
      await click('Save correction');
      await expect(board).toContainText('Orbit wins');
      await click('New match');
      await page.keyboard.press('Escape');
      await expect(board).toContainText('Orbit wins');
      await click('New match');
      await click('Clear match');
      await expect(output.getByText('Waiting for a match')).toBeVisible();
      await expect(input(page, 'Left team')).toHaveValue('');
      await expect(input(page, 'Left team')).toBeFocused();
    },
  );
  test(host + ' recovers unreadable storage and fits a narrow window', async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 780 });
    await page.goto(url);
    await page.evaluate(() => localStorage.setItem('osu-toolbox.tournament-client.v1', '{'));
    await page.reload();
    await button(page, 'Start fresh').click();
    await button(page, 'Discard and continue').click();
    await input(page, 'Left team').fill('N'.repeat(40));
    await input(page, 'Right team').fill('O'.repeat(40));
    await button(page, 'Start match').click();
    await expect(button(page, 'Open scoreboard')).toBeVisible();
    await input(page, 'N'.repeat(40) + ' total').fill('1234');
    await input(page, 'O'.repeat(40) + ' total').fill('999');
    await button(page, 'Record result').click();
    await expect(page.getByRole('table')).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
      390,
    );
  });
}

test('Home cards open the desk and a stale window cannot silently overwrite it', async ({
  page,
  context,
}) => {
  await page.addInitScript(() =>
    localStorage.setItem('osu-toolbox.home.v1', '{"layout":"groups"}'),
  );
  await page.goto('http://127.0.0.1:' + toolbox + '/#tools');
  await page.getByRole('link', { name: 'Open Tournament Client' }).click();
  const field = input(page, 'Left team');
  await field.fill('Old name');
  await field.clear();
  await page.reload();
  await expect(field).toHaveValue('');
  const second = await context.newPage();
  await second.goto(page.url());
  await expect(input(second, 'Left team')).toBeVisible();
  await field.fill('Northwind');
  await input(second, 'Left team').fill('Orbit');
  await button(second, 'Load saved match').click();
  await button(second, 'Load match').click();
  await expect(input(second, 'Left team')).toHaveValue('Northwind');
});
