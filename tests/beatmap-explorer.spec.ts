import { checkSearchSession } from './search-session';
import { atlasMetrics } from './atlas-metrics';
import { copies, exerciseCopy, append } from './copy-fixture';
import { expect, test, type Page } from '@playwright/test';

const captures = process.env.BEATMAP_CAPTURE;
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
async function open(page: Page, count = 64000) {
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.setViewportSize({ width: 1500, height: 960 });
  await page.addInitScript(
    ({ count }) => {
      const tags = [
        ['skillset/streams', 'skillset/speed'],
        ['skillset/jumps'],
        ['skillset/alt'],
        ['skillset/precision'],
        ['skillset/tech'],
        ['skillset/reading'],
        ['skillset/flow aim'],
        ['skillset/bursts'],
        ['skillset/stamina'],
        ['skillset/rhythm'],
        ['skillset/wiggles'],
        ['skillset/handstream'],
        ['skillset/chordjack'],
        ['skillset/long notes'],
        [],
      ];
      const words = ['Beyond', 'Easy', 'Normal', 'Hard', 'Insane'];
      const id = (i: number) => i.toString(16).padStart(8, '0').repeat(4);
      const index = (key: string) => parseInt(key.slice(0, 8), 16);
      function info(i: number) {
        return {
          revision: id(i),
          title: i < 5 ? 'Afterglow' : 'Morning Light ' + i,
          artist: 'Kinu',
          difficulty: words[i % 5],
          mapper: 'Nori',
          installations: i % 5 === 4 ? ['lazer'] : ['stable', 'lazer'],
          hasAudio: true,
          hasBackground: false,
        };
      }
      let refreshed = false;
      let indexed = 0;
      let cancelIndex: (() => void) | undefined;
      function snapshot() {
        if (!count && !refreshed) return new ArrayBuffer(0);
        const n = count || 5;
        const header = new TextEncoder().encode(JSON.stringify({ token: 'fixture', tags }));
        const data = new DataView(new ArrayBuffer(4 + header.length + 20 * n));
        data.setUint32(0, header.length, true);
        new Uint8Array(data.buffer, 4, header.length).set(header);
        for (let i = 0; i < n; i++) {
          const offset = 4 + header.length + i * 20;
          for (let j = 0; j < 16; j += 4) data.setUint32(offset + j, i);
          const mode =
            i < 5
              ? 0
              : i % 43 === 1
                ? 255
                : i % 20 < 13
                  ? 0
                  : i % 20 < 15
                    ? 1
                    : i % 20 === 15
                      ? 2
                      : 3;
          const label =
            i % 9 === 8
              ? 14
              : mode === 0
                ? i % 9
                : mode === 1
                  ? 9
                  : mode === 2
                    ? 10
                    : mode === 3
                      ? 11 + (i % 3)
                      : 14;
          data.setUint8(offset + 16, mode);
          data.setUint8(offset + 17, label === 14 ? 0 : i % 2 ? 2 : 1);
          data.setUint16(offset + 18, label, true);
        }
        return data.buffer;
      }
      const calls: string[] = [];
      Object.assign(window, {
        isTauri: true,
        atlasCalls: calls,
        __TAURI_INTERNALS__: {
          transformCallback: () => 1,
          unregisterCallback() {},
          async invoke(
            command: string,
            args: {
              id: string;
              revision: string;
              ids: string[];
              installation: string;
              difficulty?: boolean;
              query: {
                search: string;
                installation: string;
                collection: string;
                comparisons?: { field: string; operator: string; value: number }[];
              };
            },
          ) {
            calls.push(command);
            switch (command) {
              case 'update_startup':
                return {
                  enabled: true,
                  installed: false,
                  version: '0.2.0',
                  mode: 'manual',
                  configured: true,
                };
              case 'update_preferences':
                return { mode: 'manual', always: false, configured: true };
              case 'score_sources':
                return count < 0 || document.body.dataset.revoked
                  ? []
                  : [
                      { id: 'stable', kind: 'stable', available: true },
                      { id: 'lazer', kind: 'lazer', available: true },
                    ];
              case 'collection_manager':
                return Reflect.get(window, 'copyFixture')?.(Reflect.get(args, 'request')) ?? [];
              case 'music_collections':
                return [
                  {
                    id: 'short',
                    name: 'Favorites',
                    client: 'stable',
                    source: 'stable',
                    count: 5,
                    revision: 'v1',
                  },
                ];
              case 'beatmap_atlas':
                return snapshot();
              case 'beatmap_refresh':
                refreshed = true;
                return { warnings: 0 };
              case 'beatmap_analyze':
                if (args.difficulty) {
                  if (!indexed) {
                    await new Promise<void>((resolve) => (cancelIndex = resolve));
                    indexed = 16;
                    return true;
                  }
                  indexed = count - 1;
                }
                return false;
              case 'beatmap_cancel':
                cancelIndex?.();
                return;
              case 'beatmap_details': {
                const i = index(args.revision);
                if (i === 1) return null;
                if (i === 3) await new Promise((resolve) => setTimeout(resolve, 300));
                return {
                  mode: 0,
                  cs: 4,
                  ar: 8,
                  hp: 0,
                  od: 7,
                  bpmMin: 120,
                  bpmMax: 180,
                  stars: 4.25,
                  ssPp: 140.54 + i,
                };
              }
              case 'beatmap_rows':
                if (document.body.dataset.revoked) throw new Error('Publication expired');
                return args.ids.map((key) => info(index(key)));
              case 'beatmap_set': {
                const i = index(args.id),
                  indices = i < 5 ? [i, ...[0, 1, 2, 3, 4].filter((k) => k !== i)] : [i];
                if (document.body.dataset.holdLookup) {
                  await new Promise<void>((resolve) =>
                    window.addEventListener('resolve-lookup', () => resolve(), { once: true }),
                  );
                }
                return {
                  installation: args.installation || 'stable',
                  total: indices.length,
                  items: indices.map(info),
                };
              }
              case 'beatmap_matches': {
                const scope = args.query;
                const terms = scope.search.toLowerCase().split(/\s+/).filter(Boolean);
                const result = new DataView(new ArrayBuffer(4 * (count || 5)));
                for (let i = 0; i < (count || 5); i++) {
                  const row = info(i);
                  if (
                    (scope.collection.startsWith('copy:') ? i > 0 : scope.collection && i >= 5) ||
                    (scope.installation && !row.installations.includes(scope.installation))
                  )
                    continue;
                  const text = [row.title, row.artist, row.mapper, row.difficulty]
                    .join(' ')
                    .toLowerCase();
                  let eligibility = 0x80000000;
                  if (scope.comparisons?.length) {
                    if (i >= indexed) eligibility = 0x40000000;
                    else if (
                      !scope.comparisons.every(({ field, operator, value }) => {
                        const actual = field === 'stars' ? 5 + (i % 3) : field === 'ar' ? 9 : 0;
                        if (operator === '>') return actual > value;
                        if (operator === '<=') return actual <= value;
                        return actual === value;
                      })
                    )
                      eligibility = 0;
                  }
                  result.setUint32(
                    i * 4,
                    terms.reduce((m, t, k) => (text.includes(t) ? m | (1 << k) : m), eligibility),
                    true,
                  );
                }
                return result.buffer;
              }
              case 'osu_api_status':
                return { saved: false, enabled: false, connected: false, message: '' };
              case 'music_track':
                return new ArrayBuffer(0);
              default:
                throw Error('Unexpected command ' + command);
            }
          },
        },
      });
    },
    { count },
  );
  await page.goto('http://127.0.0.1:4420/');
  await page.getByRole('link', { name: 'Open Beatmap Explorer' }).click();
}
test('toolbox · search survives Home and resets with keyboard focus', async ({ page }) => {
  await open(page, 120);
  await checkSearchSession(page, 'Search beatmaps');
});

test('base difficulty uses the same indexed revisions on the map and every list page', async ({
  page,
}) => {
  await open(page, 75);
  const search = page.getByRole('searchbox', { name: 'Search beatmaps' });
  const filters = button(page, 'Filters');
  const index = button(page, 'Index base difficulty');
  const count = (n: number) =>
    page.getByText(n + ' of 75 installed difficulty revisions', { exact: true });
  await filters.click();
  const ar = page.getByLabel('Approach rate (AR)', { exact: true });
  await ar.fill('9');
  await expect(search).toHaveValue('ar=9');
  await ar.press('Escape');
  await expect(filters).toBeFocused();
  await search.fill('sr>5 stars<=6 ar=9');
  await expect(page.getByText('No matches among indexed maps')).toBeVisible();
  const coverage = page.getByRole('status').filter({ hasText: 'Index all installed maps' });
  await expect(coverage).toContainText('75 revisions skipped');
  expect(await page.evaluate(() => Reflect.get(window, 'atlasCalls'))).not.toContain(
    'beatmap_analyze',
  );
  await index.press('Enter');
  const cancel = button(page, 'Cancel indexing');
  await expect(cancel).toBeFocused();
  await cancel.press('Enter');
  await expect(page.getByText(/Indexing stopped/)).toBeVisible();
  await expect(index).toBeFocused();
  await expect(count(5)).toBeVisible();
  await expect(coverage).toContainText('59 revisions skipped');
  await index.click();
  await expect(count(25)).toBeVisible();
  await expect(index).toBeFocused();
  await expect(page.locator('canvas[aria-label="Beatmap atlas"]')).toBeVisible();
  await button(page, 'List').click();
  const rows = page.getByRole('table', { name: 'Installed difficulties' }).getByRole('row');
  await expect(rows).toHaveCount(21);
  await button(page, 'Next page').click();
  await expect(rows).toHaveCount(6);
  await expect(rows.last()).toContainText('Morning Light 73');
  const last = rows.last().getByRole('button');
  await last.focus();
  const lookupCount = () =>
    page.evaluate(
      () => Reflect.get(window, 'atlasCalls').filter((c: string) => c === 'beatmap_matches').length,
    );
  const previous = await lookupCount();
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await expect.poll(lookupCount).toBeGreaterThan(previous);
  await expect(last).toBeFocused();
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Open Beatmap Explorer' }).click();
  await expect(rows.last()).toContainText('Morning Light 73');
  await expect(search).toHaveValue('sr>5 stars<=6 ar=9');
  await search.fill('afterglow jumps sr>5');
  await expect(count(1)).toBeVisible();
  await expect(rows.last()).toContainText('Easy');
  await filters.click();
  await button(page, 'Reset filters').click();
  await expect(search).toBeFocused();
  await expect(search).toHaveValue('');
  await expect(rows).toHaveCount(21);
});

test('the beatmap canvas keeps its size throughout a delayed selection', async ({ page }) => {
  await open(page, 120);
  const atlas = page.locator('canvas[aria-label="Beatmap atlas"]');
  const audio = page.getByRole('article').getByRole('button', { name: 'Play audio' });
  await expect(audio).toBeEnabled();
  await page.evaluate(() => document.fonts.ready);
  for (const width of [1500, 1042, 540]) {
    const previous = (await atlas.boundingBox())!;
    await page.setViewportSize({ width, height: 1040 });
    await atlas.focus();
    const dimensions = () =>
      atlas.evaluate((canvas: HTMLCanvasElement) => {
        const { x, y, width, height } = canvas.getBoundingClientRect();
        return [x, y, width, height, canvas.width, canvas.height];
      });
    await expect
      .poll(async () => {
        const [, , w, h, bw, bh] = await dimensions();
        // Layout and raster can still agree on the previous viewport.
        return (
          (w !== previous.width || h !== previous.height) &&
          Math.round(w!) === bw &&
          Math.round(h!) === bh
        );
      })
      .toBe(true);
    const before = await dimensions();
    const prior = await page.getByRole('article').innerText();
    await page.evaluate(() => (document.body.dataset.holdLookup = '1'));
    await atlas.press('ArrowRight');
    await expect(audio).toBeDisabled();
    await expect(page.getByRole('article')).toHaveText(prior, { useInnerText: true });
    await expect(page.getByRole('button', { name: /^Inspect / })).toHaveCount(0);
    expect(await dimensions()).toEqual(before);
    await page.evaluate(() => {
      delete document.body.dataset.holdLookup;
      window.dispatchEvent(new Event('resolve-lookup'));
    });
    await expect(audio).toBeEnabled();
    await expect(page.getByRole('article')).not.toHaveText(prior, { useInnerText: true });
    expect(await dimensions()).toEqual(before);
  }
});
test('full installed atlas, inspector, linked list and keyboard navigation without score imports', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await open(page);
  const atlas = page.locator('canvas[aria-label="Beatmap atlas"]');
  const inspect = button(page, '5 difficulties');
  const dialog = page.getByRole('dialog', { name: 'Difficulty inspector' });
  const search = page.getByRole('searchbox', { name: 'Search beatmaps' });
  await expect(atlas).toBeVisible();
  await expect(page.getByText('64,000 installed difficulty revisions')).toBeVisible();
  await expect(inspect).toBeVisible();
  expect(await page.evaluate(() => Reflect.get(window, 'atlasCalls'))).not.toContain(
    'beatmap_details',
  );
  await expect(page.getByText('SS PP', { exact: true })).toHaveCount(0);
  await expect(page.getByRole('link', { name: 'Back to Toolbox' })).toHaveCount(1);
  if (captures) {
    await page.evaluate(() => document.fonts.ready);
    await page.screenshot({ path: captures + '/toolbox-A.png', animations: 'disabled' });
  }
  await inspect.click();
  await expect(dialog).toBeVisible();
  await expect(dialog.getByText('SS PP')).toBeVisible();
  await expect(dialog.getByText('120–180')).toBeVisible();
  await expect(dialog.getByText('No mods · lazer')).toBeVisible();
  if (captures)
    await page.screenshot({ path: captures + '/toolbox-B.png', animations: 'disabled' });
  await dialog.getByRole('button', { name: /Easy/ }).click();
  await expect(dialog.getByText(/revision is unavailable/)).toBeVisible();
  await dialog.getByRole('button', { name: /Hard/ }).click();
  await dialog.getByRole('button', { name: /Normal/ }).click();
  await expect(dialog.getByText('142.5')).toBeVisible();
  await page.waitForTimeout(350);
  await expect(dialog.getByText('142.5')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  await expect(page.getByText('SS PP', { exact: true })).toHaveCount(0);
  await expect(inspect).toBeFocused();
  await expect(page.getByRole('article').getByText('Normal')).toBeVisible();
  await button(page, 'Zoom in').click();
  await expect(page.getByText('150%', { exact: true })).toBeVisible();
  await button(page, 'List').click();
  await expect(page.getByRole('table').getByRole('row')).toHaveCount(21);
  await search.fill('Afterglow');
  await expect(page.getByRole('table').getByRole('row')).toHaveCount(6);
  await page.goBack();
  await expect(atlas).toBeVisible();
  await expect(search).toHaveValue('Afterglow');
  await expect(page.getByText('150%', { exact: true })).toBeVisible();
  await search.fill('afterglow streams');
  await expect(page.getByText('1 of 64,000 installed difficulty revisions')).toBeVisible();
  await inspect.click();
  await dialog.getByRole('button', { name: /Normal/ }).click();
  await expect(search).toHaveValue('');
  await expect(dialog).toHaveCount(0);
  await button(page, 'Collections').click();
  const panel = page.getByRole('region', { name: 'Filters', exact: true });
  const collection = panel.getByLabel('Collection', { exact: true });
  await expect(collection).toBeFocused();
  await expect(dialog).toHaveCount(0);
  await collection.selectOption('short');
  await page.keyboard.press('Escape');
  await expect(button(page, 'Filters')).toBeFocused();
  await expect(panel).toHaveCount(0);
  await expect(page.getByText('5 of 64,000 installed difficulty revisions')).toBeVisible();
  await button(page, 'Filters').click();
  await expect(collection).toHaveValue('short');
  await panel.getByRole('button', { name: 'Done' }).click();
  await expect(button(page, 'Filters')).toBeFocused();
  await page.keyboard.press('/');
  await expect(search).toBeFocused();
  await search.fill('nothing-here');
  await button(page, 'Reset filters').click();
  await expect(page.getByText('64,000 installed difficulty revisions')).toBeVisible();
  await page.setViewportSize({ width: 540, height: 800 });
  await inspect.click();
  await expect(dialog).toBeVisible();
  await expect
    .poll(() => page.evaluate(() => document.documentElement.scrollWidth))
    .toBeLessThanOrEqual(540);
  await page.goBack();
  await expect(dialog).toHaveCount(0);
  const calls = await page.evaluate(
    () => (window as Window & { atlasCalls?: string[] }).atlasCalls,
  );
  expect(calls).not.toContain('score_snapshot');
  expect(calls).not.toContain('score_scan');
  expect(calls).not.toContain('beatmap_refresh');
  expect(errors).toEqual([]);
});
test('All modes and provenance stay searchable, with recovery from an oversized search', async ({
  page,
}) => {
  await open(page, 120);
  const search = page.getByRole('searchbox', { name: 'Search beatmaps' });
  const modes = page.getByLabel('Mode', { exact: true });
  await search.fill('afterglow jumps');
  await expect(page.getByText('1 of 120 installed difficulty revisions')).toBeVisible();
  await page.getByRole('checkbox', { name: 'Include estimates' }).click();
  await expect(page.getByText('No matching beatmaps')).toBeVisible();
  await button(page, 'Filters').click();
  await expect(button(page, 'Reset filters')).toHaveCount(1);
  await button(page, 'Done').click();
  await search.fill('afterglow untagged');
  await expect(page.getByText('2 of 120 installed difficulty revisions')).toBeVisible();
  await search.fill('map '.repeat(35));
  await expect(page.getByText(/Shorten the search/)).toBeVisible();
  await button(page, 'Reset filters').click();
  for (const mode of ['0', '1', '2', '3', '255']) {
    await modes.selectOption(mode);
    await expect(page.locator('article')).toBeVisible();
    await expect(page.getByText(/of 120 installed difficulty revisions/)).toBeVisible();
  }
  await button(page, 'List').click();
  await expect(page.getByRole('table').getByText('Unknown').first()).toBeVisible();
});
test('Filtering keeps coordinates while changing the tag layout recenters the selected map', async ({
  page,
}) => {
  await open(page);
  const marker = page.locator('[data-atlas-selection]');
  const search = page.getByRole('searchbox', { name: 'Search beatmaps' });
  await expect(marker).toBeVisible();
  const start = await marker.boundingBox();
  await search.fill('afterglow');
  await expect(page.getByText('5 of 64,000 installed difficulty revisions')).toBeVisible();
  await expect.poll(() => marker.boundingBox()).toEqual(start);
  await button(page, 'Zoom in').click();
  await expect(page.getByText('150%', { exact: true })).toBeVisible();
  await page.getByRole('checkbox', { name: 'Include estimates' }).click();
  await expect(page.getByRole('article').getByText('Beyond')).toBeVisible();
  await expect(page.getByText('150%', { exact: true })).toBeVisible();
  await expect
    .poll(() =>
      marker.evaluate((el) => {
        const m = el.getBoundingClientRect(),
          c = el.parentElement!.querySelector('canvas')!.getBoundingClientRect();
        return Math.hypot(
          m.x + m.width / 2 - c.x - c.width / 2,
          m.y + m.height / 2 - c.y - c.height / 2,
        );
      }),
    )
    .toBeLessThan(2);
});

test('Returning focus checks for a peer removing the game folders', async ({ page }) => {
  await open(page, 120);
  await expect(button(page, '5 difficulties')).toBeVisible();
  await page.evaluate(() => {
    document.body.dataset.revoked = 'true';
    window.dispatchEvent(new Event('focus'));
  });
  await expect(page.getByText('Choose your game folders')).toBeVisible();
  await expect(page.locator('article')).toHaveCount(0);
  await expect(page.locator('canvas')).toHaveCount(0);
});
test('Explicit first refresh and empty installation recovery', async ({ page }) => {
  await open(page, 0);
  await expect(page.getByText('Index your beatmaps')).toBeVisible();
  await button(page, 'Refresh library').click();
  await expect(button(page, '5 difficulties')).toBeVisible();
});
test('Missing folders open Global Settings, with Back to the empty explorer', async ({ page }) => {
  await open(page, -1);
  await expect(page.getByText('Choose your game folders')).toBeVisible();
  await page.getByRole('main').getByRole('button', { name: 'Global Settings' }).click();
  await button(page, 'Back to beatmaps').click();
  await expect(page.getByText('Choose your game folders')).toBeVisible();
});

test('shared Toolbox copies', async ({ page }) => {
  const file = 'toolbox-beatmap-explorer';
  await copies(page);
  await open(page, 120);
  await button(page, 'Collections').click();
  await exerciseCopy(page, file);
  await page.keyboard.press('Escape');
  await expect(page.getByText('1 of 120 installed difficulty revisions')).toBeVisible();
  await button(page, '5 difficulties').click();
  await append(page, file);
});

atlasMetrics('Beatmap', async (page) => {
  await open(page);
  return page.locator('canvas[aria-label="Beatmap atlas"]');
});
