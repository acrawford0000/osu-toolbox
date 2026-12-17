import { expect, test, type Locator, type Page } from '@playwright/test';
import { sample } from '../modules/score-explorer/src/sample';

const hosts = { toolbox: 'http://127.0.0.1:4420/', standalone: 'http://127.0.0.1:4422/' };
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const size = (page: Page) => page.getByRole('combobox', { name: 'Results per page' });

async function openScores(page: Page, host: keyof typeof hosts) {
  await page.setViewportSize({ width: 1560, height: 970 });
  await page.addInitScript((base) => {
    // All paired maps have a one-miss play below the SS threshold. Only Aki
    // played the two full combos, one with a single 100 and one perfect.
    const now = Date.now();
    const scores = Array.from({ length: 57 }, (_, index) => {
      const n = index + 1;
      const fc = n > 55;
      const ss = n === 57;
      const n100 = fc ? (ss ? 0 : 1) : 9;
      const misses = fc ? 0 : 1;
      const pp = fc ? 530 : 501 - n;
      const play = {
        ...base,
        id: 'aki-' + n,
        player: 'Aki',
        title: fc ? (ss ? 'Perfect' : 'Almost perfect') : 'Orbit ' + String(n).padStart(2, '0'),
        titleRomanized: undefined,
        difficulty: 'Expert',
        mapHash: n.toString(16).padStart(32, '0'),
        date: new Date(now - n * 60_000).toISOString(),
        status: 'Ready',
        hasArtwork: false,
        fc,
        ss,
        misses,
        n100,
        n300: 500 - n100 - misses,
        combo: fc ? 500 : 470,
        accuracy: 100 - (misses + (2 * n100) / 3) / 5,
        pp,
        fcPp: fc ? null : pp + 20,
      };
      if (fc) return [play];
      const other = n === 2 ? pp : n === 3 ? null : pp - 10.5;
      // Use an offset that crosses midnight, distinct from the left play.
      return [
        play,
        { ...play, id: 'noa-' + n, player: 'Noa', pp: other, date: '2025-02-09T22:10:00-06:00' },
      ];
    }).flat();
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        async invoke(command: string, args?: { ids?: string[] }) {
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
              return { saved: false, clientId: '', enabled: false, connected: false, message: '' };
            case 'score_snapshot':
              return new TextEncoder().encode(JSON.stringify({ scores })).buffer;
            case 'score_progress':
              return { scan: { phase: 'idle' }, calculation: { running: false, updates: [] } };
            case 'score_prioritize':
              return;
            case 'score_replays':
              // Only a targeted lookup should report a local replay. This
              // catches accidental reuse of the previous Explore page's IDs.
              return { available: args?.ids?.length === 1 ? args.ids : [], warning: false };
            case 'music_collections':
              return [];
            default:
              throw Error('Unexpected command ' + command);
          }
        },
      },
    });
  }, sample()[0]!);
  await page.goto(hosts[host]);
  if (host === 'toolbox') await page.getByRole('link', { name: 'Open Score Explorer' }).click();
  await button(page, 'Open imported scores').click();
  await page.getByLabel('Player', { exact: true }).selectOption('name:aki');
  await page.getByLabel('Mode', { exact: true }).selectOption('0');
}

async function checkFooter(page: Page, first: Locator, picker = size(page)) {
  await expect(picker).toBeVisible();
  const nav = page.getByRole('navigation', { name: 'Pagination' });
  await expect(nav).toBeVisible();
  const field = (await picker.boundingBox())!;
  const buttons = (await nav.boundingBox())!;
  expect(field.y).toBeGreaterThan((await first.boundingBox())!.y);
  expect(field.x + field.width).toBeLessThanOrEqual(buttons.x);
  expect(Math.abs(field.y + field.height / 2 - buttons.y - buttons.height / 2)).toBeLessThan(2);
}

async function checkCompareToolbar(page: Page) {
  const header = [button(page, 'Cards'), button(page, 'List'), button(page, 'Back to scores')];
  const filters = [
    page.getByRole('searchbox', { name: 'Search comparisons' }),
    page.getByLabel('First player'),
    page.getByLabel('Second player'),
    page.getByLabel('Mode', { exact: true }),
  ];
  for (const group of [header, filters]) {
    await group[0]!.focus();
    let prior = (await group[0]!.boundingBox())!;
    for (const next of group.slice(1)) {
      await page.keyboard.press('Tab');
      await expect(next).toBeFocused();
      const box = (await next.boundingBox())!;
      expect(box.x).toBeGreaterThanOrEqual(prior.x + prior.width);
      expect(Math.abs(box.y - prior.y)).toBeLessThan(6);
      prior = box;
    }
  }
  const search = (await filters[0]!.boundingBox())!;
  expect(search.width).toBeGreaterThan((await filters[1]!.boundingBox())!.width);
  const back = (await header[2]!.boundingBox())!;
  const mode = (await filters[3]!.boundingBox())!;
  expect(Math.abs(back.x + back.width - mode.x - mode.width)).toBeLessThan(2);
}

async function checkPageSizes(page: Page, results: Locator) {
  await expect(size(page)).toHaveValue('20');
  await expect(results).toHaveCount(20);
  await checkFooter(page, results.first());
  await expect(page.getByText(/1–20 of 55\b/)).toBeVisible();
  await expect(size(page).getByRole('option')).toHaveText(
    [10, 20, 30, 40, 50].map((count) => count + ' per page'),
  );
  for (const count of [10, 30, 40, 50]) {
    await size(page).selectOption(String(count));
    await expect(results).toHaveCount(count);
  }
  await button(page, 'Next page').click();
  await expect(page.getByText(/51–55 of 55\b/)).toBeVisible();
  await expect(results).toHaveCount(5);
  await expect(button(page, 'Next page')).toBeDisabled();
}

async function checkNarrow(page: Page) {
  await page.setViewportSize({ width: 375, height: 720 });
  await expect
    .poll(() => page.evaluate(() => document.documentElement.scrollWidth))
    .toBeLessThanOrEqual(375);
  await size(page).scrollIntoViewIfNeeded();
  await expect(size(page)).toBeInViewport({ ratio: 1 });
}

for (const host of ['toolbox', 'standalone'] as const) {
  test(
    host + ' · Retry pages suggestions, separates SS from PP and keeps pins in place',
    async ({ page }) => {
      await openScores(page, host);
      await checkFooter(
        page,
        page.getByRole('article').first(),
        page.getByLabel('Scores per page'),
      );
      await button(page, 'Retry list').click();
      const help = button(page, 'How retry recommendations work');
      await help.press('Enter');
      const guide = page.getByRole('dialog', { name: 'How retry recommendations work' });
      await expect(guide).toContainText('estimated PP gain');
      await expect(guide).toContainText('99% accuracy');
      await expect(guide).toContainText('70th percentile');
      await page.keyboard.press('Escape');
      await expect(help).toBeFocused();
      const suggestions = page.getByRole('button', { name: /^Pin .* · Expert$/ });
      await checkPageSizes(page, suggestions);
      const inspect = button(page, 'Inspect Orbit 55 · Expert');
      const details = page.getByRole('dialog', { name: 'Play details' });
      await inspect.press('Enter');
      await expect(details).toContainText('Orbit 55');
      await expect(details.getByRole('button', { name: 'Export replay' })).toBeVisible();
      await page.keyboard.press('Escape');
      await expect(inspect).toBeFocused();
      await expect(page.getByText(/51–55 of 55\b/)).toBeVisible();

      await button(page, 'SS').click();
      await expect(suggestions).toHaveCount(1);
      await expect(size(page)).toHaveValue('50');
      await expect(button(page, 'Pin Almost perfect · Expert')).toBeVisible();
      await button(page, 'PP').click();
      await expect(suggestions).toHaveCount(50);
      await button(page, 'Pin Orbit 01 · Expert').click();
      const open = button(page, 'Open play');
      await expect(open).toBeVisible();
      await expect(button(page, 'Pin Orbit 01 · Expert')).toHaveCount(0);
      await expect(page.getByText(/1–50 of 54\b/)).toBeVisible();
      expect((await open.boundingBox())!.x).toBeGreaterThan(
        (await suggestions.first().boundingBox())!.x,
      );
      await open.click();
      await expect(details).toContainText('Orbit 01');
      await expect(button(page, 'Pinned')).toBeVisible();
      await page.keyboard.press('Escape');
      await expect(open).toBeFocused();
      await button(page, 'Mark complete').click();
      await button(page, 'Undo').click();
      await expect(button(page, 'Mark complete')).toBeVisible();
      await button(page, 'Next page').click();
      await expect(page.getByText(/51–54 of 54\b/)).toBeVisible();
      await button(page, 'Back to scores').click();
      await expect(page.getByLabel('Scores per page')).toHaveValue('36');
      await page.goBack();
      await expect(page.getByText(/51–54 of 54\b/)).toBeVisible();
      await expect(open).toBeVisible();
      await checkNarrow(page);
    },
  );

  test(
    host + ' · Compare keeps the PP lead on the winner across swaps, list and page changes',
    async ({ page }) => {
      await openScores(page, host);
      await button(page, 'Compare players').click();
      const cards = page.getByRole('article');
      const aki = page.getByRole('button', { name: /^Inspect Orbit 01 · Expert for Aki\b/ });
      const noa = page.getByRole('button', { name: /^Inspect Orbit 01 · Expert for Noa\b/ });
      const lead = /\+10\.5\s*pp/i;
      const anyLead = /[+−-]\d+(?:\.\d+)?\s*pp/i;
      await expect(button(page, 'Cards')).toHaveAttribute('aria-pressed', 'true');
      await expect(aki).toContainText(lead);
      await expect(noa).not.toContainText(anyLead);
      await checkCompareToolbar(page);
      await expect(noa.getByText('10 Feb 2025')).toBeVisible();
      await expect(aki).not.toContainText('10 Feb 2025');
      await expect(aki).toContainText(/\d\d [A-Za-z]+ \d{4}/);
      await expect(cards.first()).not.toContainText(/Player [12]/);
      const search = page.getByRole('searchbox', { name: 'Search comparisons' });
      await search.fill('no matches here');
      await expect(page.getByText('No comparisons', { exact: true })).toBeVisible();
      await expect(size(page)).toHaveValue('20');
      await search.fill('');
      await expect(cards).toHaveCount(20);
      for (const title of ['Orbit 02', 'Orbit 03']) {
        const neutral = page.getByRole('article', { name: title + ' · Expert' });
        await expect(neutral.getByRole('button')).toHaveCount(2);
        await expect(neutral).not.toContainText(anyLead);
      }
      await page.getByLabel('First player').selectOption('name:noa');
      await expect(page.getByLabel('Second player')).toHaveValue('name:aki');
      await expect(noa.getByText('10 Feb 2025')).toBeVisible();
      await expect(aki).not.toContainText('10 Feb 2025');
      expect((await noa.boundingBox())!.x).toBeLessThan((await aki.boundingBox())!.x);
      await expect(aki).toContainText(lead);
      await expect(noa).not.toContainText(anyLead);
      await button(page, 'Include unmatched').click();
      const solo = page.getByRole('article', { name: 'Almost perfect · Expert' });
      await expect(solo.getByRole('button')).toHaveCount(1);
      await expect(solo).not.toContainText(anyLead);
      await expect(solo.getByText(/^\d\d [A-Za-z]+ \d{4}$/)).toHaveCount(1);
      await button(page, 'Show shared only').click();
      await checkPageSizes(page, cards);

      const last = page.getByRole('button', { name: /^Inspect Orbit 55 · Expert for Noa\b/ });
      await last.click();
      const details = page.getByRole('dialog', { name: 'Play details' });
      await expect(details).toContainText('Orbit 55');
      await expect(details.getByRole('button', { name: 'Export replay' })).toBeVisible();
      await expect(details).toContainText('Noa');
      await page.goBack();
      await expect(last).toBeFocused();
      await button(page, 'List').click();
      const table = page.getByRole('table', { name: 'Player comparisons' });
      await expect(table.getByRole('row')).toHaveCount(6);
      await expect(table).toContainText('Orbit 55');
      await checkFooter(page, table);
      await expect(page.getByText(/51–55 of 55\b/)).toBeVisible();
      await button(page, 'Previous page').click();
      await expect(table.getByRole('row')).toHaveCount(51);
      await expect(aki).toContainText(lead);
      await size(page).selectOption('10');
      await expect(table.getByRole('row')).toHaveCount(11);
      await button(page, 'Next page').click();
      await expect(table).toContainText('Orbit 11');
      await button(page, 'Cards').click();
      await expect(cards).toHaveCount(10);
      await expect(page.getByText(/11–20 of 55\b/)).toBeVisible();
      await button(page, 'Back to scores').click();
      await expect(page.getByLabel('Scores per page')).toHaveValue('36');
      await page.goBack();
      await expect(page.getByText(/11–20 of 55\b/)).toBeVisible();
      await expect(cards.first()).toContainText('Orbit 11');
      await checkNarrow(page);
    },
  );
}
