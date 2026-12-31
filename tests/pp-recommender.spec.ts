import { expect, test, type Page } from '@playwright/test';
import { combine, readPool, poolVersion, rank } from '../modules/pp-recommender/src/model';

const url = (process.env.PP_PREVIEW_URL ?? 'http://127.0.0.1:4420/') + '#pp-recommender';
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const scenario = (page: Page) => page.getByLabel('Scenario for all maps', { exact: true });
const installation = (page: Page) => page.getByLabel('Installation', { exact: true });
const cards = (page: Page) => page.locator('main article:has(> div > button[id^="pick-"])');
const details = (page: Page) => page.locator('#pp-details');

test('PP Recommender · compare tags and retain the difficulty and assumptions across views and Home', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1304, height: 950 });
  await page.goto(url);
  await expect(button(page, 'Ranked list')).toHaveAttribute('aria-pressed', 'true');
  const articles = cards(page);
  await expect(articles).toHaveCount(6);
  await expect(articles.first()).toContainText('Jumps (est.)');
  await expect(articles.filter({ hasText: 'Midnight Circuit' })).toContainText('Tech · Reading');
  await expect(articles.filter({ hasText: 'In the Canopy' })).toContainText('Untagged');
  await expect(page.getByRole('button', { name: /Inspect/ })).toHaveCount(0);
  const pick = button(page, 'Select Midnight Circuit · Overdrive');
  await pick.click({ position: { x: 20, y: 20 } });
  await expect(details(page)).toContainText('Midnight Circuit');
  const first = button(page, 'Select Sea of Glass · Tidal Shift');
  await first.click({ position: { x: (await first.boundingBox())!.width - 12, y: 20 } });
  await expect(details(page)).toContainText('Sea of Glass');
  await pick.press('Enter');
  await expect(details(page)).toHaveText(/Midnight Circuit/);
  await page.keyboard.press('Escape');
  await expect(pick).toBeFocused();
  await button(page, 'Open in osu!').press('Escape');
  await expect(pick).toBeFocused();
  await scenario(page).selectOption('3');
  await expect(details(page)).toContainText('321 pp');
  await button(page, 'Table').press('Enter');
  await expect(button(page, 'Table')).toBeFocused();
  await expect(
    page.getByRole('table').getByRole('row', { name: /Midnight Circuit/ }),
  ).toContainText('Tech · Reading');
  await expect(details(page)).toContainText('321 pp');
  await expect(details(page)).toContainText('Overdrive');
  await expect(scenario(page)).toHaveValue('3');
  await page.getByRole('cell', { name: '334 pp' }).click();
  await expect(details(page)).toContainText('Sea of Glass');
  await pick.press('Space');
  await expect(details(page)).toContainText('Midnight Circuit');
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await expect(page.locator('[data-home-app="pp-recommender"]')).toBeVisible();
  await page.goBack();
  await expect(button(page, 'Table')).toHaveAttribute('aria-pressed', 'true');
  await button(page, 'Ranked list').click();
  await expect(pick).toHaveAttribute('aria-pressed', 'true');
  await expect(details(page)).toContainText('321 pp');
  await installation(page).selectOption('missing');
  await expect(articles).toHaveCount(2);
  await expect(articles.first()).toContainText('Not indexed');
  await button(page, 'Table').click();
  await expect(page.getByRole('table').getByRole('row')).toHaveCount(3);
  await button(page, 'Ranked list').click();
  await installation(page).selectOption('stable');
  await expect(pick).toHaveCount(0);
  await expect(details(page)).not.toContainText('Overdrive');
  await button(page, 'Reset filters').click();
  await expect(scenario(page)).toHaveValue('3');
  await expect(page.getByRole('heading', { name: '8 recommendations' })).toBeVisible();
  await button(page, 'Next page').click();
  await expect(articles).toHaveCount(2);
  await button(page, 'Open in osu!').click();
  await expect(page.locator('#pp-actions')).toContainText('No game was opened');
});
test('PP Recommender · profile lookup, recovery, estimated miss combo and narrow keyboard navigation', async ({
  page,
}) => {
  await page.setViewportSize({ width: 480, height: 820 });
  await page.goto(url);
  const field = page.getByRole('searchbox', { name: 'Player' });
  await field.fill('Missing');
  await field.press('Enter');
  await expect(page.getByText(/Sample players are/)).toBeVisible();
  await expect(details(page)).toContainText('Sea of Glass');
  await field.fill('Rei');
  await field.press('Enter');
  await expect(details(page)).toContainText('In the Canopy');
  await scenario(page).selectOption('4');
  await expect(details(page)).toContainText('673 / 842×');
  await button(page, 'Reset scenario').click();
  await expect(scenario(page)).toHaveValue('0');
  for (const label of ['Ranked list', 'Table']) {
    await button(page, label).click();
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
      480,
    );
  }
});
const sample = {
  id: 100,
  set: 1,
  mode: 0,
  revision: 'a'.repeat(32),
  title: 'Synthetic',
  difficulty: 'Low tide',
  artist: 'Wave',
  stars: 4.1,
  maxCombo: 500,
  origin: 'community',
  tags: ['jumps/small'],
  support: 7,
  clients: ['stable'],
  estimates: [{ pp: 150, accuracy: 98 }, null, null, null, null],
};
const pool = { mode: 0, version: poolVersion, date: '2025-02-01', players: 10, maps: [sample] };
test('PP Recommender · import is atomic and untrusted client labels never count as installed', async ({
  page,
}) => {
  await page.goto(url);
  await button(page, 'Map pool').click();
  const file = page.locator('input[type=file]').first();
  const upload = async (value: unknown) =>
    file.setInputFiles({
      name: 'pool.json',
      mimeType: 'application/json',
      buffer: Buffer.from(JSON.stringify(value)),
    });
  await upload(pool);
  await expect(page.getByText(/Imported 1 difficulty/)).toBeVisible();
  await upload({ ...pool, maps: [sample, sample] });
  await expect(page.getByText(/Previous pool kept/)).toBeVisible();
  await button(page, 'View recommendations').click();
  await expect(details(page)).toContainText('Synthetic');
  await expect(details(page)).toContainText('7 of 10');
  await scenario(page).selectOption('1');
  await expect(details(page)).toContainText('PP unavailable');
  await installation(page).selectOption('missing');
  await expect(page.getByText('Library not checked', { exact: true })).toBeVisible();
  await installation(page).selectOption('both');
  await expect(details(page)).toHaveCount(0);
  await button(page, 'Show all maps').click();
  await expect(details(page)).toContainText('Low tide');
});
test('PP Recommender · validation, exact joins and differing public bests', async () => {
  const parse = (v: unknown) => readPool(new File([JSON.stringify(v)], 'pool.json'));
  for (const change of [
    { support: 11 },
    { id: 0 },
    { revision: 'a' },
    { mode: 2 },
    { estimates: [] },
  ]) {
    await expect(parse({ ...pool, maps: [{ ...sample, ...change }] })).rejects.toThrow();
  }
  const parsed = await parse(pool),
    first = parsed.maps[0]!;
  const sibling = {
    ...first,
    revision: 'b'.repeat(32),
    id: 101,
    estimates: [{ pp: 90, accuracy: 98 }],
    clients: ['lazer' as const],
  };
  expect(combine([sibling], parsed).find((m) => m.id === first.id)?.clients).toEqual([]);
  const local = { ...first, support: undefined, clients: ['stable' as const] };
  for (const change of [{ id: 101 }, { set: 2 }]) {
    expect(combine([local], { ...parsed, maps: [{ ...first, ...change }] })).toEqual([local]);
  }
  expect(combine([{ ...first, clients: ['stable'] }], parsed)).toHaveLength(1);
  const profile = (pp: number) => ({ name: 'Sky', plays: [{ id: 9, pp, stars: 4, mods: [] }] });
  expect(rank([first, sibling], profile(150), 10)[0]?.map.id).toBe(100);
  expect(rank([first, sibling], profile(90), 10)[0]?.map.id).toBe(101);
});

test('PP Recommender · desktop startup, cancellation, retry and exact handoff via a synthetic bridge', async ({
  page,
}) => {
  const requests: { command: string; args: Record<string, unknown> }[] = [];
  let failCheck = false;
  let release: (() => void) | undefined;
  await page.exposeFunction('testPP', async (command: string, args: Record<string, unknown>) => {
    requests.push({ command, args });
    if (command === 'pp_player') {
      if (args.username === 'Slow')
        await new Promise<void>((r) => {
          release = r;
        });
      return { name: args.username, plays: [{ id: 11, pp: 144, stars: 4.2, mods: [] }] };
    }
    if (command === 'pp_pool') {
      if (failCheck) return { error: 'Library unavailable.' };
      return [{ ...sample, support: undefined }];
    }
    if (command === 'pp_open_beatmap')
      return { error: 'No osu! handler responded. Copy the difficulty link instead.' };
    return null;
  });
  await page.addInitScript(() => {
    const bridge = window as unknown as {
      testPP: (command: string, args: unknown) => Promise<{ error?: string } | null>;
    };
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        async invoke(command: string, args: unknown) {
          if (command === 'score_sources') return [];
          if (command === 'score_storage') return { ready: false, choices: [] };
          if (command === 'score_progress')
            return { scan: { phase: 'idle' }, calculation: { running: false, updates: [] } };
          if (command === 'update_startup')
            return {
              enabled: false,
              installed: false,
              version: '0.1.0',
              mode: 'manual',
              configured: true,
            };
          if (command === 'default_username') return '';
          if (!command.startsWith('pp_')) return null;
          const result = await bridge.testPP(command, args);
          if (result?.error) throw result.error;
          return result;
        },
      },
    });
  });
  await page.goto(url);
  const field = page.getByRole('searchbox', { name: 'Player' });
  await expect(field).toBeFocused();
  expect(requests).toHaveLength(0);
  await field.fill('Slow');
  await field.press('Enter');
  await expect.poll(() => !!release).toBe(true);
  await button(page, 'Cancel').click();
  await expect.poll(() => requests.some((r) => r.command === 'pp_cancel')).toBe(true);
  await field.fill('Nova');
  await field.press('Enter');
  await expect(details(page)).toContainText('Synthetic');
  release?.();
  await expect(field).toHaveValue('Nova');
  await expect(cards(page)).toContainText('Jumps / small');
  await installation(page).selectOption('missing');
  await expect(page.getByText('No community pool for this mode')).toBeVisible();
  await installation(page).selectOption('stable');
  expect(requests.some((r) => r.command === 'pp_open_beatmap')).toBe(false);
  await button(page, 'Open in osu!').click();
  await expect(page.locator('#pp-actions')).toContainText('No osu! handler');
  expect(requests.filter((r) => r.command === 'pp_open_beatmap').map((r) => r.args)).toEqual([
    { id: 100, set: 1, revision: sample.revision, client: 'stable' },
  ]);
  await installation(page).selectOption('missing');
  const upload = (revision: string) =>
    page
      .locator('input[type=file]')
      .first()
      .setInputFiles({
        name: 'pool.json',
        mimeType: 'application/json',
        buffer: Buffer.from(JSON.stringify({ ...pool, maps: [{ ...sample, revision }] })),
      });
  await upload(sample.revision);
  await expect(page.getByText('No missing maps', { exact: true })).toBeVisible();
  await button(page, 'Map pool').click();
  failCheck = true;
  await upload('b'.repeat(32));
  await expect(page.getByText('Library unavailable.', { exact: true })).toBeVisible();
  await button(page, 'View recommendations').click();
  await expect(page.getByText('Library not checked', { exact: true })).toBeVisible();
  failCheck = false;
  await button(page, 'Retry library check').click();
  await expect(cards(page)).toHaveCount(1);
  await expect(details(page)).toContainText('Not indexed');
  await expect(details(page)).toContainText('7 of 10');
});
