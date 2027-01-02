import { checkSearchSession } from './search-session';
import { copies, exerciseCopy, append, capture } from './copy-fixture';
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';
import { sample } from '../modules/score-explorer/src/sample';
import {
  ScoreStore,
  defaultFilters,
  scoreMods,
  type Query,
} from '../packages/score-queries/src/index';

const toolbox = 'http://127.0.0.1:4420/';
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
async function start(page: Page) {
  await page.goto(toolbox);
  await page.getByRole('link', { name: 'Open Score Explorer' }).click();
  await expect(page.getByRole('main')).toBeFocused();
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
          if (command === 'score_progress')
            return Promise.resolve({
              scan: { phase: 'idle' },
              calculation: { running: false, updates: [] },
            });
          if (command === 'score_prioritize') return Promise.resolve();
          if (command === 'score_replays')
            return Promise.resolve({ available: [], warning: false });
          if (command !== 'score_snapshot') throw Error('Unexpected command');
          return new Promise((resolve) => {
            const scores = [
              { ...play, mapHash: 'a'.repeat(32), status: 'Ready', hasArtwork: false },
            ];
            window.addEventListener(
              'finish-read',
              () => resolve(new TextEncoder().encode(JSON.stringify({ scores })).buffer),
              { once: true },
            );
          });
        },
      },
    });
  }, sample()[4]!);
  await start(page);
  await button(page, 'Open imported scores').click();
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

test('toolbox · Progression returns to the filtered score page and selection', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 800 });
  await start(page);
  await button(page, 'Try sample').click();
  const size = page.getByLabel('Scores per page');
  await size.selectOption('12');
  const search = page.getByRole('searchbox', { name: 'Search scores' });
  await search.fill('stars>3');
  await expect(page.getByText(/1–12 of 73/)).toBeVisible();
  await button(page, 'Next page').click();
  await expect(page.getByText(/13–24 of 73/)).toBeVisible();
  const card = page.getByRole('button', { name: /^Inspect / }).nth(9);
  await card.click();
  await page.keyboard.press('Escape');
  await expect(card).toBeFocused();
  const selected = await card.getAttribute('id');
  const top = await page.evaluate(() => window.scrollY);
  expect(top).toBeGreaterThan(0);
  await button(page, 'Progression').click();
  await page.getByLabel('Mode', { exact: true }).selectOption('1');
  await button(page, 'Back to scores').click();
  await expect(page.getByText(/13–24 of 73/)).toBeVisible();
  await expect(search).toHaveValue('stars>3');
  await expect(size).toHaveValue('12');
  await expect(page.getByLabel('Mode', { exact: true })).toHaveValue('0');
  await expect(card).toHaveAttribute('id', selected!);
  await expect(card).toHaveAttribute('aria-pressed', 'true');
  await expect.poll(() => page.evaluate(() => window.scrollY)).toBe(top);

  await page.getByRole('button', { name: /^Explore scores/ }).click();
  await expect(page.getByText(/1–12 of /)).toBeVisible();
  await button(page, 'Next page').click();
  await expect(page.getByText(/13–24 of /)).toBeVisible();
  await button(page, 'Progression').click();
  await page.getByRole('button', { name: /^Explore scores/ }).click();
  await expect(page.getByText(/13–24 of /)).toBeVisible();
  await search.fill('glow pp>300');
  await expect(page.getByText(/1–1 of 1/)).toBeVisible();
});

test('toolbox · search comparisons and difficulty fields stay in sync', async ({ page }) => {
  await start(page);
  await button(page, 'Try sample').click();
  const search = page.getByRole('searchbox', { name: 'Search scores' });
  await search.fill('ar>10');
  await expect(button(page, 'Filters')).toHaveAccessibleDescription('Filters applied');
  await search.fill('glow');
  await expect(button(page, 'Filters')).toHaveAccessibleDescription('');
  await search.fill('glow stars>5 od=9 ar=10');
  await expect(page.getByRole('article')).toHaveCount(1);
  await expect(page.getByRole('article')).toContainText('Afterglow');
  await button(page, 'Filters').click();
  const filters = page.getByRole('region', { name: 'Filters' });
  await expect(
    filters.getByText(
      'Search by played difficulty, including mods. Try ar>10, stars>5 od=9 ar=10 or pp>=200 acc>=98 misses=0. Unknown values are skipped. Dates use UTC.',
      { exact: true },
    ),
  ).toBeVisible();
  const od = filters.getByLabel('Overall difficulty (OD)');
  await expect(od).toHaveValue('=9');
  await expect(filters.getByLabel('Approach rate (AR)')).toHaveValue('=10');
  await od.fill('>');
  await expect(od).toHaveAttribute('aria-invalid', 'true');
  await od.fill('>9');
  await expect(filters).toContainText('0 matching plays');
  await od.clear();
  await expect(filters).toContainText('1 matching play');
  await button(page, 'Done').click();
  await expect(search).toHaveValue('glow stars>5 ar=10');
  await expect(page.getByRole('article')).toContainText('Afterglow');
});

test('toolbox · search survives Home and resets with keyboard focus', async ({ page }) => {
  await start(page);
  await button(page, 'Try sample').click();
  await checkSearchSession(page, 'Search scores');
});

test('toolbox · filters span the toolbar and search the played AR without covering results', async ({
  page,
}) => {
  await start(page);
  await button(page, 'Try sample').click();
  const search = page.getByRole('searchbox', { name: 'Search scores' });
  const toggle = button(page, 'Filters');
  const panel = page.getByRole('region', { name: 'Filters' });
  await toggle.press('Enter');
  await expect(toggle).toHaveAttribute('aria-expanded', 'true');
  await expect(panel).toBeVisible();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  const ar = panel.getByLabel('Approach rate (AR)');
  await expect(panel.getByLabel('Result', { exact: true })).toHaveCount(0);
  await expect(panel.getByLabel('Results per beatmap')).toHaveCount(0);
  const dt = panel.getByRole('button', { name: 'DT / NC', exact: true });
  await dt.press('Space');
  await expect(dt).toHaveAttribute('aria-pressed', 'true');
  await button(page, 'Strict match').click();
  await expect(dt).toHaveAttribute('aria-pressed', 'true');
  await button(page, 'No Mod').click();
  await expect(dt).toHaveAttribute('aria-pressed', 'false');
  await button(page, 'More mods').click();
  await button(page, 'DA').click();
  await expect(button(page, 'No Mod')).toHaveAttribute('aria-pressed', 'false');
  await button(page, 'More mods').click();
  await expect(button(page, 'DA')).toHaveAttribute('aria-pressed', 'true');
  await button(page, 'DA').press('Space');
  await expect(button(page, 'More mods')).toBeFocused();
  await button(page, 'Includes mod').press('Space');
  await button(page, 'More mods').press('Space');
  await button(page, 'BR').press('Space');
  await button(page, 'AD').press('Space');
  await button(page, 'More mods').press('Space');
  await button(page, 'Strict match').press('Space');
  await expect(button(page, 'BR')).toHaveAttribute('aria-pressed', 'true');
  await expect(button(page, 'AD')).toHaveAttribute('aria-pressed', 'true');
  await button(page, 'BR').press('Space');
  await expect(button(page, 'More mods')).toBeFocused();
  await expect(button(page, 'AD')).toHaveAttribute('aria-pressed', 'true');
  await button(page, 'AD').press('Space');
  await dt.press('Space');
  await button(page, 'Clear mods').press('Enter');
  await expect(button(page, 'More mods')).toBeFocused();
  await ar.fill('>10');
  await expect(search).toHaveValue('ar>10');
  await search.fill('Sea ar>10.3 stars>6');
  await expect(ar).toHaveValue('>10.3');
  await expect(page.getByRole('article')).toHaveCount(1);
  await expect(page.getByRole('article')).toContainText('Sea of Glass');
  for (const width of [1580, 1200, 1024, 480]) {
    await page.setViewportSize({ width, height: 820 });
    // The app shell can finish switching between sidebar and compact after resize.
    await expect(async () => {
      const box = (await panel.boundingBox())!;
      const input = (await search.boundingBox())!;
      const sort = (await button(page, 'Sort ascending').boundingBox())!;
      expect(Math.abs(box.x - input.x)).toBeLessThan(2);
      expect(Math.abs(box.x + box.width - sort.x - sort.width)).toBeLessThan(2);
      expect(box.y).toBeGreaterThanOrEqual(sort.y + sort.height);
      expect(await panel.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
      expect((await page.getByRole('article').boundingBox())!.y).toBeGreaterThan(
        box.y + box.height,
      );
    }).toPass({ timeout: 3000 });
  }
  await ar.press('Escape');
  await expect(panel).toHaveCount(0);
  await expect(toggle).toBeFocused();
  await expect(search).toHaveValue('Sea ar>10.3 stars>6');
  await toggle.click();
  await expect(ar).toHaveValue('>10.3');
  await search.fill('ar>12');
  await expect(page.getByText('No matching plays')).toBeVisible();
  await button(page, 'Reset filters').click();
  await expect(search).toBeFocused();
  await expect(ar).toHaveValue('');
});

test('toolbox · modal details preserve grid, paging, focus and attempt history', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1560, height: 970 });
  await start(page);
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
  await expect(dialog.getByRole('table', { name: 'Attempt history' }).getByRole('row')).toHaveCount(
    4,
  );
  await dialog.getByLabel('Compare against').selectOption('bestAccuracy');
  await expect(dialog.getByRole('table', { name: 'Attempt comparison' })).toContainText('281.5');
  await page.keyboard.press('Escape');
  await expect(afterglow).toBeFocused();
  expect(await first.boundingBox()).toEqual(before);
  await button(page, 'Next page').click();
  await expect(page.getByText(/37–72 of 73/)).toBeVisible();
  await button(page, 'Next page').click();
  await expect(cards).toHaveCount(1);
  await button(page, 'Table').click();
  await expect(page.getByRole('table', { name: 'Matching scores' }).getByRole('row')).toHaveCount(
    2,
  );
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

  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await expect(page.getByRole('heading', { name: 'Tools' })).toBeVisible();
  await page.goBack();
  await expect(search).toHaveValue('glow');
  await expect(afterglow).toBeVisible();

  await afterglow.click();
  await button(page, 'Pin for retry').click();
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: /Retry list/ }).click();
  await expect(page.getByRole('button', { name: /^Pin .* · / }).first()).toBeVisible();
  const pinned = page.getByRole('region', { name: 'Pinned plays' });
  await expect(pinned.getByText('Afterglow')).toBeVisible();
  await expect(pinned.getByText('Beyond · Kinu')).toBeVisible();
  await button(page, 'Open play').click();
  await expect(dialog).toContainText('Afterglow');
  await page.keyboard.press('Escape');
  await button(page, 'Progression').click();
  await expect(page.getByTestId('history-plot')).toBeVisible();
  await expect(page.getByRole('table', { name: 'Monthly progress' })).toContainText('2026-10');
  await button(page, 'Compare players').click();
  await button(page, 'Include unmatched').click();
  await expect(button(page, 'Cards')).toHaveAttribute('aria-pressed', 'true');
  await button(page, 'List').click();
  await expect(page.getByRole('table', { name: 'Player comparisons' })).toContainText('Afterglow');
  await button(page, 'Library & settings').click();
  await button(page, 'Close sample').click();
  await expect(button(page, 'Try sample')).toBeVisible();
});
test('toolbox · restored Fun condition keeps individual mods and blocks Strict until cleared', async ({
  page,
}) => {
  await page.addInitScript(() =>
    localStorage.setItem(
      'osu-toolbox.explorer.v1.searches',
      JSON.stringify([
        {
          name: 'Group with HD',
          filters: { search: '', mod: 'HD', modMatch: 'contains', anyFun: true, excludedMods: [] },
        },
        {
          name: 'Legacy subset',
          filters: { search: '', mod: 'ADBR', modMatch: 'exact', excludedMods: [] },
        },
        {
          name: 'Conflict',
          filters: { search: '', mod: 'BR', modMatch: 'exact', anyFun: true, excludedMods: [] },
        },
        {
          name: 'Exclude HD',
          filters: { search: '', mod: 'HD', modMatch: 'exclude', anyFun: true, excludedMods: [] },
        },
      ]),
    ),
  );
  await start(page);
  await button(page, 'Try sample').click();
  await button(page, 'Saved searches').click();
  await button(page, 'Group with HD').click();
  await button(page, 'Filters').click();
  const strict = button(page, 'Strict match');
  const hd = button(page, 'HD');
  await expect(strict).toBeDisabled();
  await expect(button(page, 'No Mod')).toBeDisabled();
  await expect(hd).toHaveAttribute('aria-pressed', 'true');
  await button(page, 'HR').press('Space');
  await expect(strict).toBeDisabled();
  await button(page, 'Clear Fun mods').press('Enter');
  await expect(button(page, 'Includes mod')).toBeFocused();
  await strict.press('Space');
  await expect(hd).toHaveAttribute('aria-pressed', 'true');
  await expect(button(page, 'HR')).toHaveAttribute('aria-pressed', 'true');
  await button(page, 'Done').click();
  await button(page, 'Saved searches').click();
  await button(page, 'Group with HD').click();
  await button(page, 'Saved searches').click();
  await button(page, 'Legacy subset').click();
  await button(page, 'Filters').click();
  await expect(strict).toBeEnabled();
  await expect(strict).toHaveAttribute('aria-pressed', 'true');
  await expect(button(page, 'AD')).toHaveAttribute('aria-pressed', 'true');
  await expect(button(page, 'BR')).toHaveAttribute('aria-pressed', 'true');
  for (const name of ['Conflict', 'Exclude HD']) {
    await button(page, 'Done').click();
    await button(page, 'Saved searches').click();
    await button(page, name).click();
    await button(page, 'Filters').click();
    await expect(strict).toHaveCount(0);
    await button(page, 'Clear Fun mods').press('Space');
    await expect(page.getByRole('searchbox', { name: 'Search scores' })).toBeFocused();
    if (name === 'Conflict') {
      await expect(strict).toHaveAttribute('aria-pressed', 'true');
      await expect(button(page, 'BR')).toHaveAttribute('aria-pressed', 'true');
    } else {
      await expect(button(page, 'Clear excluded mods')).toBeVisible();
    }
  }
});

test('toolbox · source aliases, filters, saved search and CSV', async ({ page }) => {
  await start(page);
  await button(page, 'Try sample').click();
  await page.getByRole('searchbox').fill('no results');
  await button(page, 'Reset filters').click();
  await expect(page.getByRole('searchbox')).toBeFocused();
  await page.getByRole('searchbox').fill('hoshi NAMI');
  await expect(page.getByRole('article')).toHaveCount(2);
  await page.getByLabel('Game client', { exact: true }).selectOption('lazer');
  await expect(page.getByRole('article')).toHaveCount(1);
  await expect(page.getByRole('article')).toContainText('stable + lazer');
  await page.getByLabel('Player', { exact: true }).selectOption('name:rin');
  await page.getByLabel('Mode', { exact: true }).selectOption('0');
  await button(page, '1× miss chokes').click();
  await button(page, 'Filters').click();
  await button(page, 'HD').click();
  await button(page, 'Done').click();
  await button(page, 'Saved searches').click();
  await page.getByLabel('Search name').fill('My picks');
  await button(page, 'Save current search').click();
  await button(page, 'Done').click();
  await button(page, 'Remove 1× miss chokes').click();
  await button(page, 'Remove Includes HD').click();
  await page.getByRole('searchbox').fill('zzz');
  await expect(page.getByText('No matching plays')).toBeVisible();
  await button(page, 'Saved searches').click();
  await button(page, 'My picks').click();
  await expect(button(page, 'Remove Includes HD')).toBeVisible();
  await expect(button(page, 'Remove 1× miss chokes')).toBeVisible();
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
test('toolbox · managed scores reopen without picking files, support retry and ignore cancelled reads', async ({
  page,
}) => {
  const score = {
    ...sample()[4]!,
    player: 'P'.repeat(130),
    title: 'T'.repeat(240),
    modsDisplay: 'M'.repeat(64),
    accuracy: null,
    pp: null,
    mapHash: 'b'.repeat(32),
    status: 'Ready',
    hasArtwork: false,
  };
  await page.addInitScript((play) => {
    let n = 0;
    const snapshot = (scores: unknown[]) =>
      new TextEncoder().encode(JSON.stringify({ scores })).buffer;
    const commands: string[] = [];
    Object.assign(window, {
      isTauri: true,
      scoreCommands: commands,
      __TAURI_INTERNALS__: {
        invoke: async (command: string) => {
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
          commands.push(command);
          switch (command) {
            case 'score_progress':
              return { scan: { phase: 'idle' }, calculation: { running: false, updates: [] } };
            case 'score_prioritize':
              return;
            case 'score_replays':
              return { available: [], warning: false };
            case 'score_sources':
              return [];
            case 'osu_api_status':
              return {
                saved: false,
                clientId: '',
                enabled: false,
                connected: false,
                message: '',
              };
            case 'score_snapshot':
              switch (n++) {
                case 0:
                  throw 'The library may be in use.';
                case 1:
                  return new Promise((resolve) =>
                    window.addEventListener('finish-read', () => resolve(snapshot([play])), {
                      once: true,
                    }),
                  );
                case 2:
                case 3:
                  return snapshot([play]);
                default:
                  return snapshot([]);
              }
            default:
              throw Error('Unexpected command ' + command);
          }
        },
      },
    });
  }, score);
  await page.setViewportSize({ width: 480, height: 720 });
  await start(page);
  await expect(button(page, 'Open library')).toHaveCount(0);
  await button(page, 'Try sample').click();
  await page.getByRole('searchbox').fill('glow');
  const open = button(page, 'Open imported scores');
  await open.click();
  await expect(page.getByRole('alert')).toContainText('may be in use');
  await expect(page.getByRole('searchbox')).toHaveValue('glow');
  await button(page, 'Try again').click();
  await button(page, 'Cancel').click();
  await page.evaluate(() => window.dispatchEvent(new Event('finish-read')));
  await expect(open).toBeEnabled();
  await expect(page.getByRole('searchbox')).toHaveValue('glow');
  await expect(page.getByRole('alert')).toHaveCount(0);
  await open.click();
  // Wait for the imported workspace before changing its layout.
  await expect(page.getByRole('button', { name: /^Inspect TTT/ })).toBeVisible();
  await button(page, 'Table').click();
  const table = page.getByRole('table', { name: 'Matching scores' });
  await expect(table).toContainText('osu!mania');
  await expect(table).toContainText('—');
  await page.getByRole('searchbox').fill('TTT');
  await page.getByRole('button', { name: /^Inspect / }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('MAX');
  expect(await dialog.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  await page.keyboard.press('Escape');
  await expect(button(page, 'Close library')).toHaveCount(0);
  const settings = button(page, 'Library & settings');
  await button(page, 'Open navigation').click();
  await settings.click();
  await button(page, 'Close library').click();
  await open.click();
  await expect(table).toContainText('osu!mania');
  await button(page, 'Open navigation').click();
  await settings.click();
  await button(page, 'Close library').click();
  await open.click();
  await expect(page.getByText('No saved scores')).toBeVisible();
  const commands = await page.evaluate(() => Reflect.get(window, 'scoreCommands') as string[]);
  expect(commands.filter((c) => c === 'score_snapshot')).toHaveLength(5);
  expect(commands).not.toContain('choose_scores');
  expect(commands).not.toContain('score_scan');
});

for (const colorScheme of ['dark', 'light'] as const) {
  test(
    'Score Explorer · ' +
      colorScheme +
      ' · responsive layouts, keyboard details and accessible dialogs',
    async ({ page }) => {
      await page.emulateMedia({ colorScheme });
      await page.setViewportSize({ width: 1560, height: 970 });
      await start(page);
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

async function importedNames(page: Page, empty = false, legacyCalculator = false) {
  await page.addInitScript(
    ({ base, empty, legacyCalculator }) => {
      let calculator = legacyCalculator ? 'rosu' : 'lazer';
      const scores = empty
        ? []
        : ['Rin', 'Noa', 'NOA', 'Aki', 'Mika'].map((player, i) => ({
            ...base,
            id: 'play-' + i,
            player,
            playerId: i < 3 ? null : i === 3 ? 42 : 99,
            title: 'Song ' + i,
            mapHash: 'a'.repeat(32),
            hasArtwork: false,
            status: 'Ready',
            pp: 100 + i,
          }));
      let scans = 0;
      Object.assign(window, {
        isTauri: true,
        __TAURI_INTERNALS__: {
          async invoke(command: string, args?: { calculator?: string }) {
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
            switch (command) {
              case 'osu_api_status':
                return {
                  saved: false,
                  clientId: '',
                  enabled: false,
                  connected: false,
                  message: '',
                };
              case 'score_sources':
                return [{ id: 'fixture', kind: 'stable', path: 'D:/fixture', available: true }];
              case 'score_progress':
                return { scan: { phase: 'idle' }, calculation: { running: false, updates: [] } };
              case 'score_snapshot':
                return new TextEncoder().encode(JSON.stringify({ scores, calculator })).buffer;
              case 'score_calculator':
                if (args?.calculator !== 'lazer') throw Error('Unexpected calculator');
                calculator = args.calculator;
                return;
              case 'score_prioritize':
                return;
              case 'score_replays':
                return { available: [], warning: false };
              case 'score_scan':
                if (++scans === 1) scores.push({ ...scores[1]!, id: 'another' });
                else
                  for (const score of scores)
                    if (score.player.toLowerCase() === 'noa') score.playerId = 99;
                return { completed: 1, errors: [], cancelled: false, newScores: 1 };
              default:
                throw Error('Unexpected command ' + command);
            }
          },
        },
      });
    },
    { base: sample()[0]!, empty, legacyCalculator },
  );
}

test('legacy calculator switch preserves the player and leaves only Lazer in settings', async ({
  page,
}) => {
  await importedNames(page, false, true);
  await start(page);
  await button(page, 'Open imported scores').click();
  const player = page.getByLabel('Player', { exact: true });
  await player.selectOption('id:42');
  const settings = button(page, 'Library & settings');
  await settings.click();
  await expect(page.getByText(/still uses rosu-pp/)).toBeVisible();
  await expect(button(page, 'rosu-pp')).toHaveCount(0);
  await button(page, 'Use Lazer 2026').press('Enter');
  await expect(player).toHaveValue('id:42');
  await expect(page.getByRole('article')).toHaveCount(1);
  await settings.click();
  await expect(page.getByText('Performance calculator')).toBeVisible();
  await expect(page.getByText(/Lazer 2026 calculates/)).toBeVisible();
  await expect(button(page, 'Use Lazer 2026')).toHaveCount(0);
  await expect(button(page, 'rosu-pp')).toHaveCount(0);
});

test('toolbox · player names link offline, survive reload and rescan, and split without losing pins or searches', async ({
  page,
}) => {
  await importedNames(page);
  await start(page);
  await button(page, 'Open imported scores').click();
  const player = page.getByLabel('Player', { exact: true });
  const cards = page.getByRole('article');
  const settings = button(page, 'Library & settings');
  const display = page.getByLabel('Display name', { exact: true });
  const previous = page.getByLabel('Previous username');
  const link = button(page, 'Link names');
  const unlink = button(page, 'Unlink Noa from Rin');
  await player.selectOption('name:noa');
  await expect(cards).toHaveCount(2);
  await page.getByRole('button', { name: /^Inspect Song 1/ }).click();
  await button(page, 'Pin for retry').click();
  await page.keyboard.press('Escape');
  await button(page, 'Saved searches').click();
  await page.getByLabel('Search name').fill('Before rename');
  await button(page, 'Save current search').click();
  await button(page, 'Done').click();
  await button(page, 'Compare players').click();
  await page.getByLabel('Second player').selectOption('name:rin');
  await settings.click();
  await expect(link).toBeDisabled();
  await display.selectOption('id:42');
  await previous.selectOption('id:99');
  await expect(page.getByText(/2 plays will appear under Aki/)).toBeVisible();
  await expect(link).toBeEnabled();
  await display.selectOption('name:rin');
  await previous.selectOption('name:rin');
  await expect(link).toBeDisabled();
  await previous.focus();
  await previous.press('n');
  await expect(previous).toHaveValue('name:noa');
  await expect(page.getByText(/3 plays will appear under Rin/)).toBeVisible();
  await page.keyboard.press('Tab');
  await expect(link).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(unlink).toBeEnabled();
  await expect(display).toBeFocused();
  await narrow(page, 320);
  await page.setViewportSize({ width: 1200, height: 860 });
  await button(page, 'Back to scores').click();
  await expect(page.getByLabel('First player')).toHaveValue('name:rin');
  await expect(page.getByLabel('Second player')).toHaveValue('id:42');
  await button(page, 'Back to scores').click();
  await expect(cards).toHaveCount(3);
  await page.getByRole('button', { name: /^Inspect Song 1 .*Rin/ }).click();
  await expect(page.getByRole('dialog')).toContainText('Played as Noa');
  await expect(page.getByRole('dialog')).toContainText('3 attempts');
  await expect(button(page, 'Pinned')).toBeVisible();
  await page.keyboard.press('Escape');
  await page.reload();
  await expect(cards).toHaveCount(5);
  await expect(player.getByRole('option', { name: 'Noa' })).toHaveCount(0);
  await button(page, 'Saved searches').click();
  await button(page, 'Before rename').click();
  await expect(player).toHaveValue('name:rin');
  await expect(cards).toHaveCount(3);
  await button(page, 'Rescan').click();
  await button(page, 'Rescan now').click();
  await expect(cards).toHaveCount(4);
  await expect(button(page, 'Close library')).toHaveCount(0);
  await settings.click();
  await button(page, 'Close library').click();
  await expect(button(page, 'Open library')).toHaveCount(0);
  await button(page, 'Open imported scores').click();
  await expect(cards).toHaveCount(6);
  await expect(player.getByRole('option', { name: 'Noa' })).toHaveCount(0);
  await settings.click();
  await button(page, 'Close library').click();
  await button(page, 'Try sample').click();
  await expect(player.getByRole('option', { name: 'Noa' })).toHaveCount(1);
  await button(page, 'Open imported scores').click();
  await expect(cards).toHaveCount(6);
  await settings.click();
  await unlink.press('Enter');
  await expect(display).toBeFocused();
  await button(page, 'Back to scores').click();
  await button(page, 'Saved searches').click();
  await button(page, 'Before rename').click();
  await expect(player).toHaveValue('name:noa');
  await expect(cards).toHaveCount(3);
  await page.getByRole('button', { name: /Retry list/ }).click();
  await button(page, 'Open play').click();
  await expect(button(page, 'Pinned')).toBeVisible();
  await expect(page.getByRole('dialog')).toContainText('3 attempts');
});

test('toolbox · player names group different account IDs and unlink after a rescan', async ({
  page,
}) => {
  await importedNames(page);
  await start(page);
  await button(page, 'Open imported scores').click();
  const settings = button(page, 'Library & settings');
  const player = page.getByLabel('Player', { exact: true });
  const cards = page.getByRole('article');
  await player.selectOption('id:99');
  await settings.click();
  await page.getByLabel('Display name', { exact: true }).selectOption('id:42');
  await page.getByLabel('Previous username').selectOption('id:99');
  await button(page, 'Link names').click();
  const unlink = button(page, 'Unlink Mika from Aki');
  await expect(unlink).toBeEnabled();
  await button(page, 'Back to scores').click();
  await expect(player).toHaveValue('id:42');
  await expect(cards).toHaveCount(2);
  await page.getByRole('button', { name: /^Inspect Song 4 .*Aki/ }).click();
  await expect(page.getByRole('dialog')).toContainText('Played as Mika');
  await page.keyboard.press('Escape');
  await page.reload();
  await expect(cards).toHaveCount(5);
  await expect(player.getByRole('option', { name: 'Mika' })).toHaveCount(0);
  await player.selectOption('id:42');
  await button(page, 'Rescan').click();
  await button(page, 'Rescan now').click();
  // This player's two cards are present before and after the async rescan.
  await expect(page.getByText('1 new scores · 1 folders scanned')).toBeVisible();
  await expect(cards).toHaveCount(2);
  await settings.click();
  await unlink.click();
  await button(page, 'Back to scores').click();
  await expect(cards).toHaveCount(1);
  await player.selectOption('id:99');
  await expect(cards).toHaveCount(1);
  await expect(cards.first()).toContainText('Song 4');
});

test('player names explain empty imports', async ({ page }) => {
  await importedNames(page, true);
  await start(page);
  await button(page, 'Open imported scores').click();
  await expect(page.getByText('No saved scores')).toBeVisible();
  await button(page, 'Library & settings').click();
  await expect(page.getByText(/at least two different names/)).toBeVisible();
  await expect(button(page, 'Link names')).toHaveCount(0);
});

test('player names deactivate a link when a rescan identifies a different account', async ({
  page,
}) => {
  await importedNames(page);
  await start(page);
  await button(page, 'Open imported scores').click();
  const player = page.getByLabel('Player', { exact: true });
  await player.selectOption('id:42');
  await button(page, 'Library & settings').click();
  await page.getByLabel('Display name', { exact: true }).selectOption('id:42');
  await page.getByLabel('Previous username').selectOption('name:noa');
  await button(page, 'Link names').click();
  await expect(button(page, 'Unlink Noa from Aki')).toBeEnabled();
  await button(page, 'Back to scores').click();
  await expect(page.getByRole('article')).toHaveCount(3);
  for (const count of [4, 1]) {
    await button(page, 'Rescan').click();
    await button(page, 'Rescan now').click();
    await expect(page.getByRole('article')).toHaveCount(count);
    await expect(player).toHaveValue('id:42');
  }
  await player.selectOption('id:99');
  await expect(page.getByRole('article')).toHaveCount(4);
  await button(page, 'Library & settings').click();
  await expect(page.getByText(/Link inactive/)).toBeVisible();
  await button(page, 'Unlink noa from Aki').click();
  await expect(page.getByText(/Link inactive/)).toHaveCount(0);
});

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

test('toolbox · score collections combine with source, paging, exclusions and saved filters', async ({
  page,
}) => {
  await start(page);
  await button(page, 'Try sample').click();
  await button(page, 'Next page').click();
  await expect(page.getByText(/37–72 of 73/)).toBeVisible();
  await button(page, 'Filters').click();
  const dialog = page.getByRole('region', { name: 'Filters' });
  const collection = dialog.getByLabel('Collection', { exact: true });
  const mode = dialog.getByLabel('Collection filter', { exact: true });
  await collection.selectOption('sample-practice');
  await expect(dialog).toContainText('2 matching plays');
  await mode.selectOption('exclude');
  await expect(dialog).toContainText('71 matching plays');
  await mode.selectOption('include');
  await button(page, 'Done').click();
  const cards = page.getByRole('article');
  await expect(cards).toHaveCount(2);
  await expect(cards.nth(0)).toContainText('Afterglow');
  await expect(cards.nth(1)).toContainText('Sea of Glass');
  await expect(page.getByText(/1–2 of 2/)).toBeVisible();
  await page.getByLabel('Game client', { exact: true }).selectOption('stable');
  await expect(cards).toHaveCount(1);
  await expect(cards.first()).toContainText('Afterglow');
  await button(page, 'Saved searches').click();
  await page.getByLabel('Search name').fill('Collection scores');
  await button(page, 'Save current search').click();
  await button(page, 'Done').click();
  const remove = page.getByRole('button', { name: /Remove In Practice/ });
  await remove.click();
  await expect(remove).toHaveCount(0);
  await button(page, 'Saved searches').click();
  await button(page, 'Collection scores').click();
  await expect(remove).toBeVisible();
  await expect(cards).toHaveCount(1);
  await button(page, 'Filters').click();
  await button(page, 'Reset filters').click();
  await expect(collection).toHaveValue('');
  await expect(mode).toBeDisabled();
  await collection.selectOption('sample-night');
  await expect(dialog).toContainText('2 matching plays');
  await button(page, 'Done').click();
  await expect(cards).toHaveCount(2);
  await expect(cards).toContainText(['Scarlet Vow', 'Scarlet Vow']);
});

async function importedScores(page: Page) {
  await page.addInitScript((base) => {
    const scores = [1, 2, 3].map((hash, i) => ({
      ...base,
      id: 'score-' + hash,
      title: 'Song ' + hash,
      source: i === 0 ? 'lazer' : 'stable',
      sources: undefined,
      mapHash: hash.toString(16).padStart(32, '0'),
      status: 'calculated',
      hasArtwork: false,
    }));
    let revision = 'v1';
    let refreshes = 0;
    let opened = 0;
    let indexed = false;
    window.addEventListener('toolbox-scores-updated', () => {
      indexed = true;
    });
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        async invoke(
          command: string,
          args?: { id: string; revision: string; open?: boolean; scoreId?: string },
        ) {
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
          switch (command) {
            case 'score_sources':
              return [
                {
                  id: 'stable1',
                  path: 'D:/osu!',
                  kind: 'stable',
                  customSongs: false,
                  songsPath: null,
                  available: true,
                },
              ];
            case 'score_progress':
              return { scan: { phase: 'idle' }, calculation: { running: false, updates: [] } };
            case 'score_snapshot':
              return new TextEncoder().encode(JSON.stringify({ scores })).buffer;
            case 'score_prioritize':
              return;
            case 'score_replays':
              return {
                available: sessionStorage.localReplay ? [sessionStorage.localReplay] : [],
                warning: false,
              };
            case 'viewer_open':
              sessionStorage.viewerId = args?.scoreId;
              throw Error('Stop at the local viewer boundary');
            case 'score_online_replay':
            case 'viewer_online':
              sessionStorage.replayOnline = command;
              throw Error('Unexpected online request');
            case 'score_export_replay':
              sessionStorage.replayExport = JSON.stringify(args);
              return true;
            case 'score_link':
              if (args?.open === true) {
                document.documentElement.dataset.scoreRequest = JSON.stringify(args);
                if (args.id !== 'score-1') throw 'No score link available.';
                document.documentElement.dataset.scoreOpens = String(++opened);
                if (opened === 1) {
                  await new Promise<void>((done) =>
                    window.addEventListener('finish-score-open', () => done(), { once: true }),
                  );
                  throw 'Could not open your browser. Try again or use Copy score link.';
                }
              }
              if (args?.id !== 'score-1') throw 'No score link available.';
              return 'https://osu.ppy.sh/scores/900';
            case 'score_scan':
              revision = 'v2';
              return { completed: 1, errors: [], cancelled: false, newScores: 0 };
            case 'music_songs':
              return { total: 0, tracks: [] };
            case 'music_refresh_collections':
              if (++refreshes === 1) throw Error('Fixture refresh failed');
              revision = 'v3';
              return { warnings: 1 };
            case 'score_save_csv':
              sessionStorage.setItem('copyCsv', Reflect.get(args!, 'csv'));
              return true;
            case 'collection_manager':
              return Reflect.get(window, 'copyFixture')?.(Reflect.get(args!, 'request')) ?? [];
            case 'music_collections':
              return [
                {
                  id: 'a',
                  name: 'Practice',
                  client: 'stable',
                  source: 'osu!stable',
                  revision,
                  count: 1,
                },
                {
                  id: 'b',
                  name: 'Practice',
                  client: 'lazer',
                  source: 'osu!lazer',
                  revision,
                  count: 1,
                },
                ...(indexed
                  ? [
                      {
                        id: 'c',
                        name: 'New maps',
                        client: 'stable',
                        source: 'osu!stable',
                        revision,
                        count: 1,
                      },
                    ]
                  : []),
              ];
            case 'music_members': {
              if (args?.id.startsWith('copy:')) {
                const bytes = new Uint8Array(32);
                bytes[15] = 1;
                bytes.fill(255, 16);
                return bytes.buffer;
              }
              if (args?.revision !== revision) throw Error('Old revision');
              const members = new Uint8Array(16);
              members[15] = args.id === 'b' ? 2 : args.id === 'c' || revision === 'v2' ? 3 : 1;
              window.sessionStorage.setItem(
                'memberReads',
                String(1 + Number(sessionStorage.getItem('memberReads'))),
              );
              return members.buffer;
            }
            default:
              throw Error('Unexpected command ' + command);
          }
        },
      },
    });
  }, sample()[0]!);
}

test('direct local replay actions preserve the score result and separate export', async ({
  page,
}) => {
  await importedScores(page);
  await page.addInitScript(() => {
    sessionStorage.localReplay = 'score-2';
  });
  await page.setViewportSize({ width: 420, height: 790 });
  await start(page);
  await button(page, 'Open imported scores').click();
  const view = button(page, 'View replay for Song 2');
  const save = button(page, 'Export replay for Song 2');
  const inspect = page.getByRole('button', { name: /^Inspect Song 2/ });
  await expect(view).toBeVisible();
  await expect(button(page, 'View replay for Song 1')).toHaveCount(0);
  const search = page.getByRole('searchbox');
  await search.fill('Song');
  for (const table of [false, true]) {
    if (table) await button(page, 'Table').click();
    else {
      for (const control of [view, save]) {
        expect(
          await control.evaluate((element) => {
            const card = element.closest('article')!.getBoundingClientRect();
            const box = element.getBoundingClientRect();
            return box.left >= card.left && box.right <= card.right;
          }),
        ).toBe(true);
      }
    }
    await view.focus();
    await view.press('Enter');
    await expect(page).toHaveURL(/#replay-viewer$/);
    await expect.poll(() => page.evaluate(() => sessionStorage.viewerId)).toBe('score-2');
    expect(await page.evaluate(() => sessionStorage.replayExport)).toBeUndefined();
    await page.evaluate(() => sessionStorage.removeItem('viewerId'));
    await page.goBack();
    await expect(inspect).toBeFocused();
    await expect(search).toHaveValue('Song');
    await expect(page.getByRole('dialog', { name: 'Play details' })).toHaveCount(0);
  }
  await save.press('Enter');
  await expect(page.getByText('Replay exported.', { exact: true })).toBeVisible();
  expect(await page.evaluate(() => JSON.parse(sessionStorage.replayExport))).toEqual({
    id: 'score-2',
    online: false,
  });
  expect(await page.evaluate(() => sessionStorage.replayOnline)).toBeUndefined();
  await expect(page).toHaveURL(/#score-explorer$/);
  await expect(page.getByRole('dialog', { name: 'Play details' })).toHaveCount(0);
});

test('score collections use packed revisions once, reject stale saved filters and recover after a scan', async ({
  page,
}) => {
  await importedScores(page);
  await start(page);
  await button(page, 'Open imported scores').click();
  const cards = page.getByRole('article');
  await expect(cards).toHaveCount(3);
  await button(page, 'Filters').click();
  const collection = page.getByLabel('Collection', { exact: true });
  await expect(collection.getByRole('option', { name: /Practice · osu!stable/ })).toHaveCount(1);
  await expect(collection.getByRole('option', { name: /Practice · osu!lazer/ })).toHaveCount(1);
  await collection.selectOption('a');
  await button(page, 'Done').click();
  await expect(cards).toHaveCount(1);
  await expect(cards.first()).toContainText('Song 1');
  await button(page, 'Sort ascending').click();
  await page.getByLabel('Scores per page').selectOption('12');
  await button(page, 'Saved searches').click();
  await page.getByLabel('Search name').fill('Original revision');
  await button(page, 'Save current search').click();
  await button(page, 'Done').click();
  expect(await page.evaluate(() => sessionStorage.getItem('memberReads'))).toBe('1');
  await button(page, 'Rescan').click();
  await button(page, 'Rescan now').click();
  await expect(page.getByText('Collection unavailable', { exact: true })).toBeVisible();
  await expect(cards).toHaveCount(0);
  await expect(button(page, 'Export')).toBeDisabled();
  await button(page, 'Filters').click();
  await collection.selectOption('b');
  await button(page, 'Done').click();
  await expect(cards).toHaveCount(1);
  await expect(cards.first()).toContainText('Song 2');
  await button(page, 'Saved searches').click();
  await button(page, 'Original revision').click();
  await expect(page.getByText('Collection unavailable', { exact: true })).toBeVisible();
  await expect(cards).toHaveCount(0);
  await button(page, 'Filters').click();
  await collection.selectOption('a');
  await button(page, 'Done').click();
  await expect(cards).toHaveCount(1);
  await expect(cards.first()).toContainText('Song 3');
  expect(await page.evaluate(() => sessionStorage.getItem('memberReads'))).toBe('3');
  await button(page, 'Filters').click();
  const dialog = page.getByRole('region', { name: 'Filters' });
  const refresh = button(page, 'Refresh collections');
  await refresh.click();
  await expect(dialog.getByRole('alert')).toContainText('Could not refresh collections');
  await expect(collection).toHaveValue('a');
  await refresh.click();
  await expect(dialog).toContainText('1 warning');
  await expect(dialog).toContainText('This collection changed');
  await collection.selectOption('a');
  await button(page, 'Done').click();
  await expect(cards).toHaveCount(1);
  await expect(cards.first()).toContainText('Song 1');
  expect(await page.evaluate(() => sessionStorage.getItem('memberReads'))).toBe('4');

  await button(page, 'Browse music').click();
  const browser = page.getByRole('dialog', { name: 'Music library' });
  await page.evaluate(() => window.dispatchEvent(new Event('toolbox-scores-updated')));
  await expect(browser.getByRole('option', { name: /New maps/ })).toHaveCount(1);
  await page.keyboard.press('Escape');
  await button(page, 'Filters').click();
  await expect(collection).toHaveValue('a');
  await expect(collection.getByRole('option', { name: /New maps/ })).toHaveCount(1);
  // A published score snapshot reloads the active membership once. Opening Filters reuses it.
  await expect(cards.first()).toContainText('Song 1');
  expect(await page.evaluate(() => sessionStorage.getItem('memberReads'))).toBe('5');
  await collection.selectOption('c');
  await button(page, 'Done').click();
  await expect(cards).toHaveCount(1);
  await expect(cards.first()).toContainText('Song 3');
  expect(await page.evaluate(() => sessionStorage.getItem('memberReads'))).toBe('6');
});

test('score collections leave the music queue intact and Play details pauses the current song', async ({
  page,
}) => {
  await start(page);
  await button(page, 'Try sample').click();
  await button(page, 'Browse music').click();
  await page.getByLabel('Collection', { exact: true }).selectOption('sample-practice');
  await button(page, 'Play all').click();
  const player = page.getByRole('region', { name: 'Music player' });
  await expect(player).toContainText('Afterglow');
  await expect(button(page, 'Pause audio')).toBeVisible();
  await button(page, 'Filters').click();
  await page.getByLabel('Collection', { exact: true }).selectOption('sample-night');
  await page.getByLabel('Collection filter', { exact: true }).selectOption('exclude');
  await button(page, 'Done').click();
  await page.getByRole('button', { name: /^Inspect Afterglow/ }).click();
  await button(page, 'Pause song').click();
  await expect(button(page, 'Play song')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(button(page, 'Play audio')).toBeEnabled();
  await button(page, 'Next song').click();
  await expect(player).toContainText('Sea of Glass');
  await expect(button(page, 'Next song')).toBeDisabled();
});

test('toolbox · installation detection is opt-in, displays native paths and only sends IDs', async ({
  page,
}) => {
  const stable = { id: 's1', kind: 'stable', path: 'D:\\Games\\音楽\\osu! のコピー' };
  const lazer = {
    id: 'l1',
    kind: 'lazer',
    path: '/Users/fixture/Library/Application Support/osu',
  };
  const music = {
    id: 's2',
    kind: 'stable',
    path: '/home/fixture/.wine/drive_c/' + 'VeryLong'.repeat(16) + '/osu!',
  };
  const songsPath = '\\\\fixture\\music\\Songs';
  let saved = [stable];
  const calls: Array<[string, unknown]> = [];
  let detection: 'ready' | 'empty' | 'failed' = 'ready';
  let selecting = false;
  await page.exposeFunction('folderFixture', (command: string, args?: unknown) => {
    calls.push([command, args]);
    switch (command) {
      case 'osu_api_status':
        return { saved: false, clientId: '', enabled: false, connected: false, message: '' };
      case 'score_progress':
        return { scan: { phase: 'idle' }, calculation: { running: false, updates: [] } };
      case 'score_sources':
        return saved.map((row) => ({
          ...row,
          customSongs: row.id === stable.id,
          songsPath: row.id === stable.id ? songsPath : null,
          available: row.id !== stable.id,
        }));
      case 'score_detect_sources':
        if (detection === 'failed') throw Error('Do not expose a native error');
        if (detection === 'empty') return [];
        return [stable, lazer, music].map((row) => ({ ...row, added: saved.includes(row) }));
      case 'score_add_detected':
        saved.push(lazer);
        return true;
      case 'score_remove_source':
        saved = saved.filter((item) => item.id !== lazer.id);
        return;
      case 'score_add_source':
        if (!selecting) return false;
        saved.push(music);
        return true;
      case 'music_collections':
        return [];
      case 'music_songs':
        return { tracks: [], total: 0 };
      case 'music_refresh':
        throw Error('Music indexing failed after saving the source');
      default:
        throw Error('Unexpected command ' + command);
    }
  });
  await page.addInitScript(() => {
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        invoke(command: string, args: unknown) {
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
              folderFixture(command: string, args: unknown): Promise<unknown>;
            }
          ).folderFixture(command, args);
        },
      },
    });
  });
  await start(page);
  await button(page, 'Import scores').click();
  const detect = button(page, 'Detect installations');
  await expect(page.getByText(stable.path, { exact: true })).toBeVisible();
  await expect(page.getByText(songsPath, { exact: true })).toBeVisible();
  await expect(page.getByText(/osu!stable · Unavailable/)).toBeVisible();
  await expect(page.getByText(/local index of scores/)).toBeVisible();
  expect(calls.some(([name]) => name === 'score_detect_sources')).toBe(false);
  await page.getByLabel('Beatmap folder').selectOption('custom');
  await button(page, 'Add installation').click();
  await expect(detect).toBeEnabled();
  expect(calls).toContainEqual(['score_add_source', { kind: 'stable', customSongs: true }]);
  await expect(page.getByRole('button', { name: /^Remove installation/ })).toHaveCount(1);

  await detect.press('Enter');
  await expect(page.getByText('Already added')).toHaveCount(1);
  await expect(page.getByText(lazer.path, { exact: true })).toBeVisible();
  await expect(page.getByText(music.path, { exact: true })).toBeVisible();
  expect(calls.some(([name]) => name === 'score_add_detected')).toBe(false);
  const addLazer = button(page, 'Add osu!lazer installation 2');
  await addLazer.click();
  await expect(page.getByText('Already added')).toHaveCount(2);
  await expect(detect).toBeFocused();
  expect(calls).toContainEqual(['score_add_detected', { id: lazer.id }]);
  await button(page, 'Remove installation 2').click();
  const dialog = page.getByRole('dialog', { name: 'Remove this installation?' });
  await expect(dialog).toContainText(lazer.path);
  await dialog.getByRole('button', { name: 'Remove', exact: true }).click();
  await expect(addLazer).toBeVisible();
  expect(calls).toContainEqual(['score_remove_source', { id: lazer.id }]);

  selecting = true;
  await button(page, 'Browse music').click();
  const browser = page.getByRole('dialog', { name: 'Music library' });
  await expect(browser.getByRole('button', { name: 'Add installation' })).toHaveCount(0);
  await expect(
    browser.getByRole('link', { name: 'Game installations in Global Settings' }),
  ).toBeVisible();
  await page.keyboard.press('Escape');
  await button(page, 'Add installation').click();
  await expect(page.getByText(music.path, { exact: true })).toHaveCount(2);
  await expect(page.getByText('Already added')).toHaveCount(2);
  await narrow(page, 320);
  await expect(detect).toBeEnabled();

  detection = 'empty';
  await detect.click();
  await expect(page.getByText(/No installations found in common locations/)).toBeVisible();
  detection = 'failed';
  await detect.click();
  await expect(page.getByText(/Could not detect installations/)).toBeVisible();
  await expect(page.getByText(/Do not expose/)).toHaveCount(0);
  await expect(button(page, 'Add installation')).toBeEnabled();
  expect(calls.some(([name]) => name === 'score_scan' || name === 'score_snapshot')).toBe(false);
  const browserState = await page.evaluate(() =>
    [...Object.values(localStorage), ...Object.values(sessionStorage)].join(''),
  );
  for (const path of [stable.path, lazer.path, music.path, songsPath]) {
    expect(browserState).not.toContain(path);
    expect(JSON.stringify(calls)).not.toContain(JSON.stringify(path));
  }
});

test('copying a score link works offline and reports clipboard or ID problems', async ({
  page,
}) => {
  await importedScores(page);
  await page.addInitScript(() => {
    const copied: string[] = [];
    Object.defineProperty(navigator, 'clipboard', {
      value: {
        async writeText(text: string) {
          if (copied.length) throw new Error('clipboard denied');
          copied.push(text);
        },
      },
    });
    Object.assign(window, { copied });
  });
  await start(page);
  await button(page, 'Open imported scores').click();
  await page.getByRole('button', { name: /Inspect Song 1/ }).click();
  const copy = button(page, 'Copy score link');
  const open = button(page, 'Open score page');
  const root = page.locator('html');
  await expect(root).not.toHaveAttribute('data-score-opens');
  await copy.focus();
  await page.keyboard.press('Tab');
  await expect(open).toBeFocused();
  await open.press('Enter');
  await expect(root).toHaveAttribute('data-score-opens', '1');
  expect(JSON.parse((await root.getAttribute('data-score-request'))!)).toEqual({
    id: 'score-1',
    open: true,
  });
  await expect(open).toHaveAttribute('aria-disabled', 'true');
  await page.keyboard.press('Enter');
  await expect(root).toHaveAttribute('data-score-opens', '1');
  await page.evaluate(() => window.dispatchEvent(new Event('finish-score-open')));
  await expect(page.getByText(/Could not open your browser/)).toBeVisible();
  await expect(open).toBeFocused();
  expect(await page.evaluate(() => Reflect.get(window, 'copied'))).toEqual([]);
  await copy.press('Enter');
  await expect(page.getByText('Score link copied.')).toBeVisible();
  await expect(copy).toBeFocused();
  await copy.click();
  await expect(page.getByText(/Copy this link manually.*scores\/900/)).toBeVisible();
  await expect(root).toHaveAttribute('data-score-opens', '1');
  await open.press('Space');
  await expect(page.getByText('Score link sent to your browser.')).toBeVisible();
  await expect(open).toBeFocused();
  await expect(root).toHaveAttribute('data-score-opens', '2');
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: /Inspect Song 2/ }).click();
  await open.click();
  await expect(page.getByText('No score link available.')).toBeVisible();
  await expect(root).toHaveAttribute('data-score-opens', '2');
  expect(JSON.parse((await root.getAttribute('data-score-request'))!)).toEqual({
    id: 'score-2',
    open: true,
  });
  await copy.click();
  await expect(page.getByText('No score link available.')).toBeVisible();
  await expect(page.getByRole('dialog')).not.toContainText('scores/900');
  expect(await page.evaluate(() => Reflect.get(window, 'copied'))).toEqual([
    'https://osu.ppy.sh/scores/900',
  ]);
});

test('toolbox · shared Toolbox copies', async ({ page }) => {
  const file = 'toolbox-score-explorer';
  await copies(page);
  await importedScores(page);
  await start(page);
  await button(page, 'Open imported scores').click();
  await button(page, 'Filters').click();
  await exerciseCopy(page, file);
  await button(page, 'Done').click();
  await expect(page.getByRole('article')).toHaveCount(1);
  await page.getByRole('button', { name: /Inspect Song 1/ }).click();
  await append(page, file);
  await page.keyboard.press('Escape');
  await button(page, 'Export').click();
  for (const action of ['Export CSV', 'Copy page']) {
    await button(page, action).click();
    await expect(page.getByText(/Filtering v1. Version 4/)).toBeVisible();
  }
  await capture(page, file + '-export');
  expect(await page.evaluate(() => sessionStorage.getItem('copyCsv'))).toBeNull();
  await page.keyboard.press('Escape');
  await button(page, 'Filters').click();
  const picker = page.getByLabel('Collection', { exact: true });
  await picker.selectOption('copy:' + 'a'.repeat(32) + ':4');
  await button(page, 'Done').click();
  await button(page, 'Export').click();
  await button(page, 'Export CSV').click();
  await expect
    .poll(() => page.evaluate(() => sessionStorage.getItem('copyCsv')))
    .toContain('Song 1');
});
