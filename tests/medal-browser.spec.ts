import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import { awardHistory } from '../modules/medal-browser/src/comparison';

const port = process.env.MEDAL_TOOLBOX_PORT ?? '4420';
const toolbox = 'http://127.0.0.1:' + port + '/';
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
async function fixture(page: Page, empty = false) {
  const state = {
    user: empty ? '' : progress.username,
    offline: false,
    next: progress,
    saved: new Map([[progress.username, progress]]),
    hasCatalog: !empty,
    solutions: false,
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
      if (args.refresh) state.hasCatalog = state.solutions = true;
      const rows = state.solutions
        ? medals.map((medal) =>
            medal.id === 2
              ? {
                  ...medal,
                  solution:
                    'Pass a 5★ map.\nosu!stable: Use HD.\n<img src="https://invalid.example/">',
                }
              : medal,
          )
        : medals;
      return state.hasCatalog ? { medals: rows, updated: 1798200000 } : null;
    }
    if (cmd === 'medal_progress') {
      if (args.refresh && state.offline) throw Error('offline');
      if (args.refresh && state.delay)
        await new Promise<void>((resolve) => {
          finish = resolve;
        });
      if (args.refresh) state.saved.set(String(args.username), state.next);
      return state.saved.get(String(args.username)) ?? null;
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
  await page.goto(toolbox);
  await page.getByRole('link', { name: 'Open Medal Browser' }).click();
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

test('upgrades a saved catalog and reveals solutions offline in both views', async ({ page }) => {
  const { state } = await fixture(page);
  await expect(page.getByText(/Refresh the catalog to save available/)).toBeVisible();
  await button(page, 'Refresh catalog').click();
  await expect(page.getByText(/Refresh the catalog to save available/)).toHaveCount(0);
  state.offline = true;
  await page.reload();
  await button(page, 'Inspect Star Circuit').click();
  for (const mode of ['List', 'Gallery']) {
    if (mode === 'Gallery') await button(page, mode).click();
    await expect(page.getByText('Pass a 5★ map.')).toHaveCount(0);
    await button(page, 'Show solution').press('Enter');
    await expect(button(page, 'Hide solution')).toHaveAttribute('aria-expanded', 'true');
    await expect(page.getByText('Pass a 5★ map.')).toBeVisible();
    await expect(page.getByText('osu!stable: Use HD.')).toBeVisible();
    await expect(page.locator('img[src*="invalid.example"]')).toHaveCount(0);
    await capture(page, 'toolbox-solution-' + mode);
    await button(page, 'Hide solution').click();
    await expect(page.getByText('Pass a 5★ map.')).toHaveCount(0);
  }
  await button(page, 'Show solution').click();
  await button(page, 'Inspect Star Trail').click();
  await expect(page.getByText('No solution in this catalog.')).toBeVisible();
  await button(page, 'Inspect Star Circuit').click();
  await expect(button(page, 'Show solution')).toBeVisible();
  expect(state.calls.filter((cmd) => cmd === 'medal_catalog:refresh')).toHaveLength(1);
});
test('keeps the selected medal through views and remembers the view on restart', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1520, height: 960 });
  const { state } = await fixture(page);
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
  await capture(page, 'toolbox-list');
  await button(page, 'Open Osekai Inex').click();
  await expect.poll(() => state.calls.includes('open_medal_reference')).toBeTruthy();
  await button(page, 'Gallery').click();
  await expect(button(page, 'Inspect Star Circuit')).toHaveAttribute('aria-pressed', 'true');
  await capture(page, 'toolbox-gallery');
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
  await page.goBack();
  await expect(button(page, 'Inspect Starry Night')).toBeFocused();
  await expect(page.getByLabel('Status', { exact: true })).toHaveValue('remaining');
  await page.goForward();
  await button(page, 'Back to medals').click();
  await expect(button(page, 'Inspect Starry Night')).toBeFocused();
  await expect(page.getByLabel('Status', { exact: true })).toHaveValue('remaining');
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Open Medal Browser' }).click();
  await expect(search).toHaveValue('');
  await expect(button(page, 'Inspect Starry Night')).toBeFocused();
  await expect(button(page, 'Inspect Starry Night')).toBeVisible();
  const reopened = await page.context().newPage();
  await fixture(reopened, true);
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
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(490);
  await capture(page, 'toolbox-compact');
  await button(page, 'Gallery').click();
  await expect(button(page, 'Close medal details')).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(490);
  await capture(page, 'toolbox-compact-gallery');
  await button(page, 'List').click();
  await button(page, 'Next page').click();
  await expect(button(page, 'Next page')).toBeFocused();
  await button(page, 'Next page').press('Enter');
  await expect(button(page, 'Inspect Challenge 12')).toBeVisible();
  await search.fill('nonexistent');
  await button(page, 'Clear filters').click();
  await expect(search).toHaveValue('');
  await expect(search).toBeFocused();
});

test('no catalog, offline retry, shared setting, late player response and unknown status', async ({
  page,
}) => {
  const { state, release } = await fixture(page, true);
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
});

// Optional external evidence comes from the native ignored round-trip test.
// Normal CI uses only locally generated test pixels. Nothing is bundled with the app.
type ArtFixture = {
  catalog: {
    updated: number;
    medals: {
      id: number;
      name: string;
      description: string;
      category: string;
      mode: string;
      picture: string;
    }[];
  };
  pictures: Record<number, string>;
};
test('automatically fills missing pictures and reopens offline without player requests', async ({
  page,
  context,
}) => {
  await page.setViewportSize({ width: 1520, height: 960 });
  const sample = process.env.MEDAL_ART_PREVIEW;
  const pixel = await page.evaluate(() => {
    const canvas = document.createElement('canvas');
    canvas.width = 32;
    canvas.height = 34;
    return canvas.toDataURL();
  });
  const art: ArtFixture = sample
    ? JSON.parse(readFileSync(sample, 'utf8'))
    : {
        catalog: {
          updated: 1798200000,
          medals: medals.slice(0, 12).map((m) => ({ ...m, picture: 'fixture-' + m.id + '.png' })),
        },
        pictures: Object.fromEntries(medals.slice(0, 12).map((m) => [m.id, pixel])),
      };
  const list = art.catalog.medals;
  const first = list[0],
    second = list[1];
  if (!first || !second) throw Error('Need two sample medals');
  const cache = new Map<number, string>();
  const attempts: number[] = [];
  const calls: string[] = [];
  let offline = false,
    fail = true;
  const requests: string[] = [];
  const pages = new Map<string, { body: Buffer; contentType: string }>();
  await context.route('**/*', async (route) => {
    const url = route.request().url();
    if (!url.startsWith(toolbox)) {
      requests.push(url);
      return route.abort();
    }
    if (offline) {
      const file = pages.get(url);
      if (!file) return route.abort();
      return route.fulfill(file);
    }
    const res = await route.fetch();
    const body = await res.body();
    pages.set(url, {
      body,
      contentType: res.headers()['content-type'] ?? 'application/octet-stream',
    });
    return route.fulfill({ response: res, body });
  });
  await page.exposeFunction(
    'pictureFixture',
    async (cmd: string, args: Record<string, unknown>) => {
      calls.push(cmd);
      if (cmd === 'default_username') return '';
      if (cmd === 'medal_catalog') return art.catalog;
      if (cmd === 'medal_picture') {
        expect(Object.keys(args).sort()).toEqual(['download', 'id']);
        const id = Number(args.id);
        const name = list.find((m) => m.id === id)?.picture;
        if (args.download) {
          attempts.push(id);
          const src = art.pictures[id];
          if (offline || !src) throw Error('unavailable');
          if (fail && list.slice(0, 4).some((m) => m.id === id)) return null;
          cache.set(id, src);
        }
        return cache.has(id) ? { name, src: cache.get(id), saved: true } : null;
      }
      if (cmd === 'update_startup')
        return { enabled: false, mode: 'manual', always: false, version: '0.1.0' };
      return null;
    },
  );
  await page.addInitScript(() => {
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: (cmd: string, args: unknown) =>
          (
            window as unknown as { pictureFixture: (c: string, a: unknown) => Promise<unknown> }
          ).pictureFixture(cmd, args ?? {}),
      },
    });
  });
  await page.goto(toolbox);
  expect(calls).not.toContain('medal_picture');
  await page.getByRole('link', { name: 'Open Medal Browser' }).click();
  const images = page.locator('[data-medal-results] img');
  await expect(button(page, 'Retry pictures')).toBeVisible();
  await expect(images).toHaveCount(8);
  await button(page, 'Inspect ' + first.name).click();
  await expect(page.getByText(first.description, { exact: true })).toBeVisible();
  fail = false;
  await button(page, 'Retry pictures').click();
  await expect(images).toHaveCount(13);
  expect(attempts.filter((id) => id === first.id)).toHaveLength(2);
  expect(attempts).toHaveLength(16);
  async function verify(view: string, count: number) {
    await expect(images).toHaveCount(count);
    await expect
      .poll(() =>
        images.evaluateAll((nodes) =>
          nodes.every(
            (node) =>
              node instanceof HTMLImageElement && node.naturalWidth > 0 && node.clientWidth > 0,
          ),
        ),
      )
      .toBe(true);
    expect(await images.first().getAttribute('src')).toBe(art.pictures[first!.id]);
    await expect(page.locator('[data-medal-results] img').filter({ visible: true })).toHaveCount(
      count,
    );
    if (sample) await capture(page, 'toolbox-official-' + view + (offline ? '-offline' : ''));
  }
  await verify('list', 13);
  await button(page, 'Gallery').click();
  await verify('gallery', 10);
  offline = true;
  await context.setOffline(true);
  await page.reload();
  await expect(button(page, 'Gallery')).toHaveAttribute('aria-pressed', 'true');
  await button(page, 'Inspect ' + first.name).click();
  await verify('gallery', 10);
  await button(page, 'List').click();
  await verify('list', 13);
  expect(attempts).toHaveLength(16);
  expect(calls).not.toContain('medal_progress');
  expect(requests).toEqual([]);
});

test('compares verified accounts and explores new awards offline', async ({ page }) => {
  const { state } = await fixture(page);
  const refresh = button(page, 'Refresh progress');
  const newly = button(page, '2 new in catalog');
  const mode = page.getByLabel('Ruleset', { exact: true });
  const sort = page.getByLabel('Sort medals');
  const status = page.getByLabel('Status', { exact: true });
  const rows = page.getByRole('button', { name: /^Inspect / });
  const changeName = async (name: string) => {
    state.user = name;
    await page.evaluate(() => window.dispatchEvent(new Event('focus')));
    await expect(page.getByText(name, { exact: true })).toBeVisible();
    await expect(refresh).toBeEnabled();
  };
  await expect(page.getByText('184 earned', { exact: true })).toBeVisible();
  await expect(newly).toHaveCount(0);
  await changeName('Renamed');
  await expect(sort).toBeDisabled();
  await mode.selectOption('osu!mania');
  await expect(button(page, 'Inspect Starlight')).toBeVisible();
  await expect(button(page, 'Inspect Star Trail')).toHaveCount(0);
  state.offline = true;
  await refresh.click();
  await expect(page.getByText(/Could not load player progress/)).toBeVisible();
  state.offline = false;
  state.next = {
    ...progress,
    username: state.user,
    updated: progress.updated + 1,
    awards: [
      ...progress.awards,
      { id: 2, earned: '2026-12-01T01:00:00+02:00' },
      { id: 196, earned: '2026-11-30T23:30:00Z' },
      { id: 400, earned: '2026-11-30T23:40:00Z' },
    ],
  };
  await refresh.click();
  await expect(page.getByText('1 award is outside this catalog, including 1 new')).toBeVisible();
  await newly.press('Enter');
  await expect(newly).toHaveAttribute('aria-pressed', 'true');
  await expect(mode).toHaveValue('');
  await expect(rows).toHaveCount(2);
  await sort.selectOption('newest');
  await expect(rows.first()).toHaveAttribute('id', 'medal-196');
  await page.emulateMedia({ colorScheme: 'dark' });
  await capture(page, 'toolbox-new');
  await button(page, 'Gallery').click();
  await sort.selectOption('oldest');
  await expect(rows.first()).toHaveAttribute('id', 'medal-2');
  await mode.selectOption('osu!');
  await expect(rows).toHaveCount(2);
  await mode.selectOption('osu!mania');
  await expect(rows).toHaveCount(1);
  await expect(rows.first()).toHaveAttribute('id', 'medal-196');
  await page.setViewportSize({ width: 490, height: 840 });
  await page.emulateMedia({ colorScheme: 'light' });
  await capture(page, 'toolbox-new-gallery');
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(490);
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await expect(newly).toHaveAttribute('aria-pressed', 'true');
  state.offline = true;
  await refresh.click();
  await expect(page.getByText(/Showing saved progress/)).toBeVisible();
  await expect(newly).toHaveAttribute('aria-pressed', 'true');
  state.offline = false;
  await refresh.click();
  await expect(page.getByText(/No newly earned medals/)).toBeVisible();
  await expect(status).toHaveValue('');
  await button(page, 'Reset filters').click();
  await expect(sort).toHaveValue('');
  await expect(mode).toHaveValue('');
  await changeName('Other');
  state.next = {
    ...progress,
    id: 202,
    username: 'Other',
    awards: [{ id: 6, earned: '2026-11-01T00:00:00Z' }],
  };
  await refresh.click();
  await expect(page.getByText('1 earned', { exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: /newly earned|new in catalog/i })).toHaveCount(0);
  for (const order of ['oldest', 'newest']) {
    await sort.selectOption(order);
    await expect(rows.first()).toHaveAttribute('id', 'medal-6');
    await expect(rows.nth(1)).toHaveAttribute('id', 'medal-1');
  }
});

test('a partial snapshot under a new name cannot reannounce known awards', () => {
  const compare = awardHistory();
  expect(compare(progress, false)).toBeNull();
  const renamed = { ...progress, username: 'Renamed', updated: progress.updated + 1 };
  expect(compare({ ...renamed, awards: progress.awards.slice(1) }, true)).toBeNull();
  expect(compare(renamed, true)).toEqual(new Set());
});
