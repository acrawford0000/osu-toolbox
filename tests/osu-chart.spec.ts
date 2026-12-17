import { expect, test, type Page } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';
import type { Player } from '../modules/chart/src/desktop';
const hosts = { toolbox: 'http://127.0.0.1:4420', chart: 'http://127.0.0.1:4423' };
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
async function enter(page: Page, host: keyof typeof hosts) {
  await page.setViewportSize({ width: 1560, height: 970 });
  await page.goto(hosts[host]);
  if (host === 'toolbox') await page.getByRole('link', { name: 'Open osu! Chart' }).click();
  await expect(page.getByRole('heading', { name: 'Players', exact: true })).toBeVisible();
  const tabs = page.getByRole('navigation', { name: 'Sections' }).getByRole('button');
  await expect(tabs).toHaveText(['Players 0', 'Chart']);
  await expect(tabs.first()).toHaveAttribute('aria-current', 'page');
  await expect(page.getByRole('link', { name: 'Back to Toolbox' })).toHaveCount(
    host === 'chart' ? 0 : 1,
  );
}
async function mock(page: Page) {
  await page.addInitScript(() => {
    let people: Player[] = [];
    const calls: string[] = [];
    Object.assign(window, {
      chartOps: calls,
      isTauri: true,
      __TAURI_INTERNALS__: {
        invoke: async (cmd: string, args: any) => {
          if (cmd === 'update_startup')
            return Promise.resolve({
              enabled: true,
              installed: false,
              version: '0.1.0',
              mode: 'manual',
              configured: true,
            });
          if (cmd === 'update_preferences')
            return Promise.resolve({ mode: 'manual', always: false, configured: true });
          if (cmd === 'score_storage') return Promise.resolve({ ready: false, choices: [] });
          calls.push(cmd + (cmd === 'chart_add' ? ':' + args.update : ''));
          if (cmd === 'osu_api_status')
            return { connected: false, enabled: true, saved: true, message: '', clientId: '1' };
          if (cmd === 'chart_players') return structuredClone(people);
          if (cmd === 'chart_add') {
            const { name, mode } = args;
            people.push({
              name,
              profile: {
                id: people.length + 1,
                username: name,
                avatarUrl: null,
                coverUrl: null,
                country: 'Canada',
                countryCode: 'CA',
              },
              key: people.length + 1,
              mode,
              visible: true,
              status: 'ready',
              snapshots: 2,
              message: args.update ? 'Showing saved history. Update failed. Rate limited.' : null,
            });
          } else if (cmd === 'chart_mode') {
            people.find((p) => p.key === args.key)!.mode = args.mode;
          } else if (cmd === 'chart_visible') {
            people.find((p) => p.key === args.key)!.visible = args.visible;
          } else if (cmd === 'chart_comparison')
            return people
              .filter((p) => p.visible)
              .map((p) => ({
                key: p.key,
                points: [
                  { timestamp: 10000, value: 9 },
                  { timestamp: 41000, value: 12 },
                ],
              }));
          else if (cmd === 'chart_remove') people = people.filter((p) => p.key !== args.key);
          else if (cmd === 'chart_clear') people = [];
          else if (cmd !== 'chart_update') throw Error('Unexpected command ' + cmd);
        },
      },
    });
  });
}
for (const host of ['toolbox', 'chart'] as const) {
  test(
    host + ' · full chart, nearest saved values, zoom, hidden lines and navigation',
    async ({ page }) => {
      await enter(page, host);
      await button(page, 'View chart').click();
      await button(page, 'Try sample').click();
      const chart = page.getByRole('slider', { name: 'SS ranks history' });
      const plot = page.getByTestId('history-plot');
      await expect(chart).toBeVisible();
      const box = (await plot.boundingBox())!;
      await page.mouse.move(box.x + Math.floor((box.width * 85.5) / 122), box.y + box.height / 2);
      const tip = page.getByRole('tooltip');
      for (const [key, name, n, date] of [
        [1, 'Nori', '94', 'Nov 25, 2024 · 10:31'],
        [2, 'Kiri', '72', 'Nov 23, 2024 · 12:00'],
        [3, 'Sumi', '47', 'Nov 26, 2024 · 09:15'],
      ] as const) {
        const item = tip.locator('[data-series="' + key + '"]');
        for (const part of [name, n, date]) await expect(item).toContainText(part);
      }
      await chart.press('End');
      await expect(tip).toContainText('Jan 1, 2025');
      await chart.press('Escape');
      await expect(tip).toBeHidden();
      const legend = page.getByRole('group', { name: 'Chart legend' });
      const kiri = legend.getByRole('button', { name: /Kiri/ });
      await kiri.click();
      await expect(kiri).toHaveAttribute('aria-pressed', 'false');
      await chart.press('ArrowLeft');
      await expect(tip.locator('[data-series]')).toHaveCount(2);
      await chart.press('Escape');
      const metric = page.getByLabel('Metric', { exact: true });
      await expect(metric.locator('option')).toHaveCount(13);
      await metric.selectOption('pp_rank');
      await button(page, 'Zoom in').click();
      await expect(button(page, 'Reset zoom')).toBeEnabled();
      await button(page, 'Manage players').click();
      await page.getByLabel('Game mode for Sumi').selectOption('2');
      await button(page, 'View chart').click();
      await expect(legend).toContainText('osu!catch');
      if (host === 'toolbox') {
        await page.getByRole('link', { name: 'Back to Toolbox' }).click();
        await page.getByRole('link', { name: 'Open Score Explorer' }).click();
        await page.getByRole('link', { name: 'Back to Toolbox' }).click();
        await page.getByRole('link', { name: 'Open osu! Chart' }).click();
      }
      await expect(metric).toHaveValue('pp_rank');
      await expect(kiri).toHaveAttribute('aria-pressed', 'false');
      await expect(button(page, 'Reset zoom')).toBeEnabled();
      await button(page, 'Reset zoom').click();
      const check = await new AxeBuilder({ page })
        .withTags(['wcag2a', 'wcag2aa', 'wcag21aa', 'wcag22aa'])
        .analyze();
      expect(check.violations.map((v) => [v.id, v.nodes.map((n) => n.target)])).toEqual([]);
      await page.setViewportSize({ width: 480, height: 520 });
      await button(page, 'Open navigation').click();
      await button(page, 'Settings').click();
      await expect(button(page, 'Back to chart')).toBeVisible();
      await button(page, 'Back to chart').click();
      await expect(plot).toBeVisible();
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
        480,
      );
    },
  );
}

for (const host of ['toolbox', 'chart'] as const) {
  test(host + ' · adding a player updates only after an explicit opt-in', async ({ page }) => {
    await mock(page);
    await enter(page, host);
    const update = page.getByRole('checkbox', { name: 'Update osu!track when adding a player' });
    const field = page.getByRole('textbox', { name: 'Username' });
    await expect(update).not.toBeChecked();
    await field.fill('Nori');
    await field.press('Enter');
    await expect(page.getByLabel('Game mode for Nori')).toHaveValue('0');
    await update.click();
    await expect(update).toBeChecked();
    await page.getByLabel('New player mode').selectOption('1');
    await field.fill('Kiri');
    await button(page, 'Add player').click();
    await expect(page.getByLabel('Game mode for Kiri')).toHaveValue('1');
    await expect(page.getByText(/Update failed/)).toBeVisible();
    await page.getByLabel('Game mode for Nori').selectOption('2');
    await button(page, 'View chart').click();
    await expect(page.getByRole('group', { name: 'Chart legend' })).toContainText('osu!catch');
    const calls = () =>
      page.evaluate(() => (window as Window & typeof globalThis & { chartOps: string[] }).chartOps);
    const before = await calls();
    expect(before.filter((c) => c.startsWith('chart_add'))).toEqual([
      'chart_add:false',
      'chart_add:true',
    ]);
    expect(before).not.toContain('chart_update');
    const plot = page.getByTestId('history-plot');
    await plot.hover();
    await button(page, 'Zoom in').click();
    expect((await calls()).filter((c) => c.startsWith('chart_'))).toEqual(
      before.filter((c) => c.startsWith('chart_')),
    );
    await button(page, 'Manage players').click();
    await button(page, 'Remove Nori').click();
    await expect(page.getByLabel('Game mode for Nori')).toHaveCount(0);
    await button(page, 'Clear all').click();
    await page.getByRole('dialog').getByRole('button', { name: 'Clear all' }).click();
    await expect(page.getByLabel('Game mode for Kiri')).toHaveCount(0);
  });
}
