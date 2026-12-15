import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';
import { sample } from '../modules/score-explorer/src/sample';
import {
  matching,
  defaults,
  indexScores,
  mods,
  months,
  ordered,
  summary,
} from '../modules/score-explorer/src/model';

const hosts = { toolbox: 'http://127.0.0.1:4420/', standalone: 'http://127.0.0.1:4422/' };

async function start(page: Page, host: keyof typeof hosts) {
  await page.goto(hosts[host]);
  if (host === 'toolbox') {
    await page.getByRole('link', { name: 'Open Score Explorer' }).click();
    await expect(page.getByRole('main')).toBeFocused();
  }
  await expect(page.getByRole('banner')).toHaveCount(1);
  await expect(page.getByRole('heading', { level: 1 })).toHaveCount(1);
}
async function accessible(page: Page) {
  const check = await new AxeBuilder({ page })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21aa', 'wcag22aa'])
    .analyze();
  expect(
    check.violations.map((v) => [v.id, v.nodes.map((n) => [n.target, n.failureSummary])]),
  ).toEqual([]);
}

for (const host of ['toolbox', 'standalone'] as const) {
  test(host + ' · filters, identity, linked plays and keyboard details', async ({ page }) => {
    await start(page, host);
    await page.getByRole('button', { name: 'Try sample' }).click();
    const table = page.getByRole('table', { name: 'Matching scores' });
    await expect(table.getByRole('row')).toHaveCount(11);
    const next = page.getByRole('button', { name: 'Next' });
    const previous = page.getByRole('button', { name: 'Previous' });
    await next.press('Enter');
    await expect(table.getByRole('row')).toHaveCount(7);
    await expect(previous).toBeFocused();
    await previous.press('Enter');
    await expect(next).toBeFocused();
    await next.click();
    await page.getByLabel('Sort by').selectOption('accuracy');
    await expect(table.getByRole('row').nth(1)).toContainText('100.00%');
    const search = page.getByRole('searchbox');
    await search.fill('hoshi NAMI');
    await expect(table.getByRole('row')).toHaveCount(3);
    await page.getByLabel('Source', { exact: true }).selectOption('lazer');
    await expect(table.getByRole('row')).toHaveCount(2);
    await expect(table).toContainText('stable + lazer');
    await page.getByLabel('Source', { exact: true }).selectOption('stable');
    await page.getByLabel('Player', { exact: true }).selectOption('Rin');
    await page.getByLabel('Mode', { exact: true }).selectOption('0');
    await page.getByLabel('Result', { exact: true }).selectOption('miss');
    await expect(table.getByRole('row')).toHaveCount(2);
    const details = page.getByRole('button', { name: /Details for 星の波/ });
    await details.press('Enter');
    await expect(page.getByRole('dialog')).toHaveAccessibleName('星の波');
    await expect(page.getByRole('table', { name: 'Hit judgments' })).toContainText('Misses');
    await page.keyboard.press('Escape');
    await expect(details).toBeFocused();
    if (host === 'toolbox') {
      await details.press('Enter');
      await expect(page.getByRole('dialog')).toBeVisible();
      await page.goBack();
      await expect(page.getByRole('dialog')).toHaveCount(0);
      await expect(page.getByRole('main')).toBeFocused();
      await page.goForward();
      await expect(search).toHaveValue('hoshi NAMI');
      await page.getByRole('link', { name: 'Tools', exact: true }).click();
      await page.goBack();
      await expect(search).toHaveValue('hoshi NAMI');
    }
    await page.getByRole('button', { name: 'Monthly' }).click();
    await expect(
      page.getByRole('table', { name: 'Monthly progress' }).getByRole('row'),
    ).toHaveCount(2);
    await search.fill('no results');
    await expect(page.getByText('No matching plays')).toBeVisible();
    await page.getByRole('button', { name: 'Reset filters' }).click();
    await expect(search).toBeFocused();
    await expect(page.getByRole('table', { name: 'Monthly progress' })).toContainText('2026-06');
    await page.getByRole('button', { name: 'Close library' }).click();
    await expect(page.getByRole('button', { name: 'Try sample' })).toBeVisible();
  });

  test(
    host + ' · picker cancellation, replacement error, retry and an empty library',
    async ({ page }) => {
      const score = {
        ...sample()[4]!,
        player: 'P'.repeat(130),
        title: 'T'.repeat(240),
        modsDisplay: 'M'.repeat(64),
        accuracy: null,
        pp: null,
      };
      await page.addInitScript((play) => {
        let n = 0;
        let complete: (value: unknown) => void;
        Object.assign(window, {
          isTauri: true,
          __TAURI_INTERNALS__: {
            invoke: async (command: string) => {
              if (command === 'cancel_scores') {
                complete([play]);
                return;
              }
              if (command !== 'choose_scores') throw Error('Unexpected command');
              switch (n++) {
                case 0:
                  return [play];
                case 1:
                  return null;
                case 2:
                  throw 'The library may be in use.';
                case 3:
                  return new Promise((resolve) => {
                    complete = resolve;
                  });
                default:
                  return [];
              }
            },
          },
        });
      }, score);
      await page.setViewportSize({ width: 480, height: 720 });
      await start(page, host);
      await page.getByRole('button', { name: 'Open library' }).click();
      const table = page.getByRole('table', { name: 'Matching scores' });
      await expect(table).toContainText('osu!mania');
      await expect(table).toContainText('—');
      await page.getByRole('searchbox').fill('TTT');
      const change = page.getByRole('button', { name: 'Change library' });
      await change.click();
      await expect(table).toBeVisible();
      await change.click();
      await expect(page.getByRole('alert')).toContainText('may be in use');
      await expect(page.getByRole('searchbox')).toHaveValue('TTT');
      await page.getByRole('button', { name: 'Try again' }).click();
      await page.getByRole('button', { name: 'Cancel' }).click();
      await expect(page.getByRole('searchbox')).toHaveValue('TTT');
      await expect(page.getByRole('alert')).toHaveCount(0);
      await page.getByRole('button', { name: /Details for/ }).click();
      const dialog = page.getByRole('dialog');
      await expect(dialog).toContainText('MAX');
      expect(await dialog.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
      await page.keyboard.press('Escape');
      await change.click();
      await expect(page.getByText('No saved scores')).toBeVisible();
    },
  );
}

for (const colorScheme of ['dark', 'light'] as const) {
  test(
    'Score Explorer · ' + colorScheme + ' · responsive table and accessible dialogs',
    async ({ page }) => {
      await page.emulateMedia({ colorScheme });
      await start(page, 'standalone');
      await page.getByRole('button', { name: 'Try sample' }).click();
      await expect(page.getByRole('table')).toBeVisible();
      await page.evaluate(() => document.fonts.ready);
      await page.mouse.move(0, 0);
      const filterTop = await page
        .getByRole('searchbox')
        .evaluate((el) => el.getBoundingClientRect().top);
      expect(
        await page.getByLabel('Sort by').evaluate((el) => el.getBoundingClientRect().top),
      ).toBe(filterTop);
      if (process.platform === 'win32')
        await expect(page).toHaveScreenshot('explorer-' + colorScheme + '.png', { fullPage: true });
      await accessible(page);
      await page.setViewportSize({ width: 375, height: 725 });
      await expect(page.getByRole('region', { name: 'Matching scores' })).toHaveAttribute(
        'tabindex',
        '0',
      );
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
        375,
      );
      await accessible(page);
      await page
        .getByRole('button', { name: /Details for/ })
        .first()
        .click();
      await expect(page.getByRole('dialog')).toBeVisible();
      await accessible(page);
    },
  );
}

test('projection · near misses, null ordering and UTC coverage match the source rules', () => {
  const plays = sample();
  const rows = indexScores(plays);
  expect(mods(plays[2]!)).toBe('NC');
  expect(matching(rows, { ...defaults, result: 'combo' }).map((r) => r.score.id)).toEqual([
    'sample-2',
  ]);
  expect(matching(rows, { ...defaults, result: 'near' }).map((r) => r.score.id)).toContain(
    'sample-0',
  );
  expect(matching(rows, { ...defaults, result: 'fc' }).every((row) => row.score.fc)).toBe(true);
  const sorted = ordered(rows, 'pp');
  expect(sorted.at(-1)?.score.pp).toBeNull();
  expect(summary(rows).known).toBe(15);
  const edge = indexScores([
    { ...plays[0]!, date: '2026-03-01T00:10:00+01:00', accuracy: null, pp: null },
  ]);
  expect(months(edge)).toMatchObject([
    { month: '2026-02', count: 1, known: 0, ppKnown: 0, best: null, average: null },
  ]);
});
