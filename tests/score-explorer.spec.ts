import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';
import { sample } from '../modules/score-explorer/src/sample';
import {
  ScoreStore,
  defaultFilters,
  scoreMods,
  type Query,
} from '../packages/score-queries/src/index';

const hosts = { toolbox: 'http://127.0.0.1:4420/', standalone: 'http://127.0.0.1:4422/' };
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
async function start(page: Page, host: keyof typeof hosts) {
  await page.goto(hosts[host]);
  if (host === 'toolbox') {
    await page.getByRole('link', { name: 'Open Score Explorer' }).click();
    await expect(page.getByRole('main')).toBeFocused();
  }
  await expect(page.getByRole('banner')).toHaveCount(1);
  await expect(page.getByRole('heading', { level: 1 })).toHaveCount(1);
}
test('compact launcher keeps focus during a background library load', async ({ page }) => {
  await page.setViewportSize({ width: 480, height: 720 });
  await page.addInitScript((play) => {
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        invoke(command: string) {
          if (command !== 'choose_scores') throw Error('Unexpected command');
          return new Promise((resolve) => {
            window.addEventListener('finish-read', () => resolve([play]), { once: true });
          });
        },
      },
    });
  }, sample()[4]!);
  await start(page, 'toolbox');
  await button(page, 'Open library').click();
  await expect(button(page, 'Cancel')).toBeVisible();
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  const open = page.getByRole('link', { name: 'Open Score Explorer' });
  await expect(page.getByRole('main')).toBeFocused();
  await open.focus();
  await page.evaluate(() => window.dispatchEvent(new Event('finish-read')));
  await expect
    .poll(() => page.evaluate(() => Object.keys(localStorage).some((k) => k.includes('managed'))))
    .toBe(true);
  await expect(open).toBeFocused();
  await open.click();
  await expect(page.getByRole('article')).toHaveCount(1);
  await expect(page.getByRole('link', { name: 'Back to Toolbox' })).toBeVisible();
});

async function accessible(page: Page) {
  const check = await new AxeBuilder({ page })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21aa', 'wcag22aa'])
    .analyze();
  expect(
    check.violations.map((v) => [v.id, v.nodes.map((n) => [n.target, n.failureSummary])]),
  ).toEqual([]);
}
async function narrow(page: Page, width: number) {
  await page.setViewportSize({ width, height: 420 });
  await expect
    .poll(() => page.evaluate(() => document.documentElement.scrollWidth))
    .toBeLessThanOrEqual(width);
}
for (const host of ['toolbox', 'standalone'] as const) {
  test(
    host + ' · modal details preserve grid, paging, focus and attempt history',
    async ({ page }) => {
      await page.setViewportSize({ width: 1560, height: 970 });
      await start(page, host);
      await expect(button(page, 'Play audio')).toBeDisabled();
      await button(page, 'Try sample').click();
      const cards = page.getByRole('article');
      const dialog = page.getByRole('dialog', { name: 'Play details' });
      const afterglow = page.getByRole('button', { name: /Inspect Afterglow/ });
      const size = page.getByRole('combobox', { name: 'Scores per page' });
      await expect(size).toHaveValue('36');
      await expect(cards).toHaveCount(36);
      await expect(dialog).toHaveCount(0);
      const first = page.locator('article').first();
      const before = await first.boundingBox();
      await afterglow.click();
      await expect(dialog).toBeVisible();
      expect(await first.boundingBox()).toEqual(before);
      await expect(dialog).toContainText('Afterglow');
      await expect(dialog).toContainText('+41.6');
      await expect(dialog).toContainText('+21.2');
      await expect(dialog).toContainText('287.2');
      await expect(dialog).toContainText('Hit judgments');
      await expect(
        dialog.getByRole('table', { name: 'Attempt history' }).getByRole('row'),
      ).toHaveCount(4);
      await dialog.getByLabel('Compare against').selectOption('bestAccuracy');
      await expect(dialog.getByRole('table', { name: 'Attempt comparison' })).toContainText(
        '281.5',
      );
      await page.keyboard.press('Escape');
      await expect(afterglow).toBeFocused();
      expect(await first.boundingBox()).toEqual(before);
      await button(page, 'Next page').click();
      await expect(page.getByText(/37–72 of 73/)).toBeVisible();
      await button(page, 'Next page').click();
      await expect(cards).toHaveCount(1);
      await button(page, 'Table').click();
      await expect(
        page.getByRole('table', { name: 'Matching scores' }).getByRole('row'),
      ).toHaveCount(2);
      await page
        .getByRole('button', { name: /^Inspect / })
        .first()
        .click();
      await expect(dialog).toBeVisible();
      await page.keyboard.press('Escape');
      await size.selectOption('24');
      await expect(size).toHaveValue('24');
      await button(page, 'Cards').click();
      await expect(size).toHaveValue('24');
      const search = page.getByRole('searchbox');
      await search.fill('glow');
      await expect(page.getByRole('article')).toHaveCount(1);
      if (host === 'toolbox') {
        await page.getByRole('link', { name: 'Back to Toolbox' }).click();
        await expect(page.getByRole('heading', { name: 'Tools' })).toBeVisible();
        await page.goBack();
        await expect(search).toHaveValue('glow');
        await expect(afterglow).toBeVisible();
      } else await expect(page.getByText('Back to Toolbox')).toHaveCount(0);
      await afterglow.click();
      await button(page, 'Pin for retry').click();
      await page.keyboard.press('Escape');
      await page.getByRole('button', { name: /Retry list/ }).click();
      await expect(page.getByText('Afterglow · Beyond')).toBeVisible();
      await button(page, 'Open play').click();
      await expect(dialog).toContainText('Afterglow');
      await page.keyboard.press('Escape');
      await button(page, 'Progression').click();
      await expect(page.getByTestId('history-plot')).toBeVisible();
      await expect(page.getByRole('table', { name: 'Monthly progress' })).toContainText('2026-10');
      await button(page, 'Compare players').click();
      await button(page, 'Include unmatched').click();
      await expect(page.getByRole('table', { name: 'Player comparisons' })).toContainText(
        'Afterglow',
      );
      await button(page, 'Close library').click();
      await expect(button(page, 'Try sample')).toBeVisible();
    },
  );
  test(host + ' · source aliases, filters, saved search and CSV', async ({ page }) => {
    await start(page, host);
    await button(page, 'Try sample').click();
    await page.getByRole('searchbox').fill('no results');
    await button(page, 'Reset filters').click();
    await expect(page.getByRole('searchbox')).toBeFocused();
    await page.getByRole('searchbox').fill('hoshi NAMI');
    await expect(page.getByRole('article')).toHaveCount(2);
    await page.getByLabel('Source', { exact: true }).selectOption('lazer');
    await expect(page.getByRole('article')).toHaveCount(1);
    await expect(page.getByRole('article')).toContainText('stable + lazer');
    await page.getByLabel('Player', { exact: true }).selectOption('name:rin');
    await page.getByLabel('Mode', { exact: true }).selectOption('0');
    await button(page, 'Filters').click();
    await page.getByLabel('Result', { exact: true }).selectOption('oneMiss');
    await button(page, 'Done').click();
    await button(page, 'Saved searches').click();
    await page.getByLabel('Search name').fill('My picks');
    await button(page, 'Save current search').click();
    await button(page, 'Done').click();
    await page.getByRole('searchbox').fill('zzz');
    await expect(page.getByText('No matching plays')).toBeVisible();
    await button(page, 'Saved searches').click();
    await button(page, 'My picks').click();
    await expect(page.getByRole('article')).toContainText('星の波');
    await button(page, 'Export').click();
    const file = page.waitForEvent('download');
    await button(page, 'Export CSV').click();
    expect((await file).suggestedFilename()).toBe('scores.csv');
    await button(page, 'Done').click();
    await button(page, 'Table').click();
    await page.getByLabel('Sort by').selectOption('accuracy');
    await button(page, 'Sort ascending').click();
    await expect(
      page
        .getByRole('columnheader', { name: 'Accuracy' })
        .filter({ has: page.getByRole('button', { name: 'Accuracy' }) }),
    ).toHaveAttribute('aria-sort', 'ascending');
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
      await page.getByRole('button', { name: 'Table', exact: true }).click();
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
      await page.getByRole('button', { name: /^Inspect / }).click();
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
    'Score Explorer · ' +
      colorScheme +
      ' · responsive layouts, keyboard details and accessible dialogs',
    async ({ page }) => {
      await page.emulateMedia({ colorScheme });
      await page.setViewportSize({ width: 1560, height: 970 });
      await start(page, 'standalone');
      await button(page, 'Try sample').click();
      await expect(page.getByRole('article')).toHaveCount(36);
      await page.evaluate(() => document.fonts.ready);
      await page.mouse.move(0, 0);
      if (process.platform === 'win32')
        await expect(page).toHaveScreenshot('explorer-' + colorScheme + '.png');
      await accessible(page);
      await narrow(page, 480);
      const fifth = page.getByRole('button', { name: /Inspect In the Canopy/ });
      await fifth.click();
      await expect(page.getByRole('dialog', { name: 'Play details' })).toBeVisible();
      await button(page, 'Close').click();
      await expect(fifth).toBeFocused();
      await expect(fifth).toBeInViewport();
      await button(page, 'Table').click();
      await narrow(page, 375);
      const region = page.getByRole('region', { name: 'Matching scores' });
      await expect(region).toHaveAttribute('tabindex', '0');
      await region.focus();
      await page.keyboard.press('ArrowRight');
      await expect.poll(() => region.evaluate((el) => el.scrollLeft)).toBeGreaterThan(0);
      await accessible(page);
      await page
        .getByRole('button', { name: /^Inspect / })
        .first()
        .click();
      await expect(page.getByRole('dialog')).toBeVisible();
      await accessible(page);
      await page.keyboard.press('Escape');
      await narrow(page, 240);
    },
  );
}

test('projection · near misses, null ordering and UTC coverage match the source rules', () => {
  const worker = new ScoreStore();
  const plays = sample();
  worker.closed(plays);
  const q: Query = {
    requestId: 1,
    filters: { ...defaultFilters, mode: '' },
    page: 0,
    size: 30,
    metric: 'pp',
    bucket: 'month',
    unique: false,
    progression: true,
  };
  const result = (preset = 'all') => worker.query({ ...q, filters: { ...q.filters, preset } });
  expect(scoreMods(worker.lookup(['sample-2'])[0]!)).toBe('NC');
  expect(result('comboChoke').ids).toEqual(['sample-2']);
  expect(result('ssChoke').ids).toContain('sample-0');
  expect(result('fc').rows.every((row) => row.fc)).toBe(true);
  expect(result().rows.at(-1)?.pp).toBeNull();
  expect(result().coverage.reduce((n, row) => n + row.known, 0)).toBe(15);
  worker.closed([{ ...plays[0]!, date: '2026-03-01T00:10:00+01:00', accuracy: null, pp: null }]);
  expect(result().coverage).toMatchObject([
    { period: '2026-02', count: 1, known: 0, ppKnown: 0, best: null, average: null },
  ]);
});
