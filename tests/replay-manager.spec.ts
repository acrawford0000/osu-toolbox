import { readFileSync } from 'node:fs';
import { test, expect, type Page } from '@playwright/test';
import { copies, key } from './copy-fixture';
import { recording } from './replay-recording';
import type { Recording } from '../modules/replay-manager/src/desktop';

test('both Manager hosts register the playback and collection picker commands', () => {
  function commands(host: string) {
    const entry = readFileSync('apps/desktop/' + host + '/src-tauri/src/main.rs', 'utf8');
    return new Set(entry.match(/score_bridge::managed::[a-z_:0-9]+(?=,)/g));
  }
  const required = [
    ...commands('replay-viewer'),
    ...['inventory', 'open', 'cancel', 'favorite'].map(
      (op) => 'score_bridge::managed::recordings::replay_manager_' + op,
    ),
  ];
  for (const host of ['toolbox', 'replay-manager']) {
    const registered = commands(host);
    expect(required.filter((command) => !registered.has(command))).toEqual([]);
  }
});

const hosts = {
  toolbox:
    'http://127.0.0.1:' + (process.env.REPLAY_MANAGER_TOOLBOX_PORT || 4420) + '/#replay-manager',
  standalone: 'http://127.0.0.1:' + (process.env.REPLAY_MANAGER_APP_PORT || 4430) + '/',
};
const capture = process.env.REPLAY_MANAGER_CAPTURE;
const button = (page: Page, name: string | RegExp) =>
  page.getByRole('button', { name, exact: typeof name === 'string' });
const inspect = (page: Page) => button(page, /^Inspect Sea of Glass by Mica .*19:42/);
async function start(page: Page, url: string) {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.addInitScript(({ beatmap, replay }) => {
    const tracks = [
      ['Midnight Relay', 'Overdrive', 'Sora', '20:08', 'DT', 96.75, 592],
      ['Sea of Glass', 'Tidal Shift', 'Mica', '19:42', 'HD', 98.42, 814],
      ['Sea of Glass', 'Tidal Shift', 'Mica', '19:39', 'HD', 97.81, 763],
      ['Paper Skies', 'Expert', 'Ren', '18:53', 'HR', 94.3, 410],
      ['Amber Station', 'Sunset', 'Mica', '17:10', 'NM', 99.04, 925],
      ['Blue Hour', 'Insane', 'Kiri', '16:51', 'HD', 97.62, 618],
      ['Neon Parade', 'Extra', 'Ren', '16:20', 'DT', 95.84, 551],
      ['Midnight Relay', 'Hard', 'Ren', '15:42', 'NM', 99.31, 713],
    ] as const;
    const rows: Recording[] = Array.from({ length: 24 }, (_, index) => {
      const [title, difficulty, player, time, modsDisplay, accuracy, combo] = tracks[index % 8]!;
      const key = index.toString(16).padStart(64, '0');
      const history = {
        id: key,
        installation: 'Desktop',
        source: 'stable',
        origin: 'history' as const,
        filename: null,
      };
      const exported = {
        id: 'f' + key.slice(1),
        installation: 'Laptop',
        source: 'lazer',
        origin: 'exports' as const,
        filename: title + '.osr',
      };
      return {
        key,
        attempt: {
          title,
          difficulty,
          player,
          mode: 0,
          artist: ['Kite', 'Luma', 'Luma', 'Sora', 'Ren', 'Skylight', 'Lyn', 'Kite'][index % 8]!,
          date: '2026-12-' + (24 - Math.floor(index / 8)) + 'T' + time + ':00Z',
          modsDisplay,
          accuracy,
          combo,
          hash: (index % 8 === 2 ? '1' : (index % 8).toString()).repeat(32),
          filename: null,
        },
        copies: index === 1 ? [history, exported] : [index % 2 ? exported : history],
        mapAvailable: index % 8 !== 3,
        mapInstallation: index % 8 === 3 ? null : 'Desktop',
        favorite: false,
      };
    });
    async function cover(hash: string) {
      const canvas = document.createElement('canvas');
      canvas.width = 480;
      canvas.height = 240;
      const ctx = canvas.getContext('2d')!;
      const hue = [185, 316, 316, 256, 28, 202, 344, 185][Number(hash[0])] ?? 245;
      const gradient = ctx.createLinearGradient(0, 0, 0, 240);
      gradient.addColorStop(0, 'hsl(' + hue + ' 48% 20%)');
      gradient.addColorStop(0.65, 'hsl(' + (hue + 37) + ' 82% 73%)');
      gradient.addColorStop(1, 'hsl(' + hue + ' 55% 25%)');
      ctx.fillStyle = gradient;
      ctx.fillRect(0, 0, 480, 240);
      ctx.fillStyle = '#ffe6be';
      for (let j = 0; j < 60; j++) ctx.fillRect((j * 41) % 480, (j * 109) % 117, 1.5, 1.5);
      ctx.beginPath();
      ctx.arc(315, 115, 52, 0, Math.PI * 2);
      ctx.fill();
      for (let j = 0; j < 15; j++) ctx.fillRect(247 + j * 4, 162 + j * 5, 120 - j * 6, 1.5);
      ctx.fillStyle = 'hsl(' + hue + ' 43% 17%)';
      ctx.fill(
        new Path2D(
          'M0 52L83 120 142 96 179 140 260 173 155 180 302 240H0ZM480 95L370 169 444 185 367 206 480 240Z',
        ),
      );
      return (
        await new Promise<Blob>((resolve) => canvas.toBlob((b) => resolve(b!)))
      ).arrayBuffer();
    }
    let located = 0;
    Object.assign(window, {
      isTauri: true,
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        unregisterCallback() {},
        async invoke(
          command: string,
          args: {
            cursor?: string;
            key: string;
            copy: string;
            value: boolean;
            revision: string;
            hash: string;
            kind: string;
          },
        ) {
          switch (command) {
            case 'collection_manager':
              return Reflect.get(window, 'copyFixture')?.(Reflect.get(args, 'request')) ?? [];
            case 'replay_manager_inventory':
              if (sessionStorage.opened) await new Promise((resolve) => setTimeout(resolve, 300));
              if (sessionStorage.indexing) {
                await new Promise((resolve) => setTimeout(resolve, 100));
                return { rows: [], indexing: true, next: 'pending' };
              }
              if (sessionStorage.hold) {
                if (!args.cursor) return { rows: [rows[0]], indexing: true, next: 'held' };
                await new Promise<void>((resolve) =>
                  window.addEventListener('release-scan', () => resolve(), { once: true }),
                );
                sessionStorage.delivered = 'yes';
                return { rows: [], indexing: false };
              }
              if (sessionStorage.large) {
                const offset = Number(args.cursor ?? 0);
                const base = {
                  partial: false,
                  unavailable: false,
                  unavailableInstallations: [],
                  revision: '0',
                  favoriteCount: 0,
                };
                const target = rows[1]!;
                if (offset === 4096) return { ...base, rows: [], indexing: true, next: '4097' };
                if (offset === 4097)
                  return {
                    ...base,
                    indexing: false,
                    next: null,
                    rows: [
                      {
                        ...rows[4]!,
                        attempt: {
                          ...rows[4]!.attempt,
                          title: 'fallback-only.osr',
                          filename: 'fallback-only.osr',
                        },
                        copies: [
                          { ...target.copies[1]!, filename: 'fallback-only.osr' },
                          { ...target.copies[0]!, filename: 'other.osr' },
                        ],
                      },
                      {
                        ...target,
                        attempt: { ...target.attempt, title: 'Second attempt' },
                        copies: [{ ...target.copies[0]!, filename: 'late-archive.osr' }],
                      },
                      {
                        ...rows[0]!,
                        attempt: {
                          ...rows[0]!.attempt,
                          title: 'Last Arrival',
                          date: '2026-12-31T00:00:00Z',
                          combo: 9000,
                        },
                      },
                    ],
                  };
                const chunk = Array.from({ length: 256 }, (_, i) => {
                  const key = (offset + i + 100).toString(16).padStart(64, '0');
                  return { ...rows[2]!, key, copies: [{ ...rows[2]!.copies[0]!, id: key }] };
                });
                if (!offset) chunk[0] = { ...target, copies: [target.copies[1]!] };
                return { ...base, indexing: true, next: String(offset + 256), rows: chunk };
              }
              if (sessionStorage.failScan) throw Error('Reconnect the archive.');
              return {
                rows: sessionStorage.revoked
                  ? rows
                      .map((r) => ({ ...r, copies: r.copies.filter((c) => c.source !== 'stable') }))
                      .filter((r) => r.copies.length)
                  : rows,
                partial: true,
                indexing: false,
                unavailable: true,
                unavailableInstallations: ['Archive'],
                revision: sessionStorage.revision || '0',
                favoriteCount: rows.filter((r) => r.favorite).length,
              };
            case 'replay_manager_favorite': {
              if (args.revision !== (sessionStorage.revision || '0'))
                throw Error('Favorites changed. Refresh recordings.');
              rows.find((r) => r.key === args.key)!.favorite = args.value;
              return (sessionStorage.revision = String(Number(args.revision) + 1));
            }
            case 'replay_manager_open': {
              const row = rows.find((r) => r.key === args.key)!;
              if (!row.copies.some((c) => c.id === args.copy)) throw Error('Invalid copy.');
              sessionStorage.opened = args.copy;
              const a = row.attempt;
              return {
                replay: { ...replay, player: a.player, hash: a.hash },
                beatmap: row.mapAvailable
                  ? { ...beatmap, title: a.title, version: a.difficulty }
                  : null,
              };
            }
            case 'viewer_locate':
              if (!located++) throw Error('That file has a different map revision.');
              return beatmap;
            case 'viewer_installed_skins':
              return { skins: [], unavailable: 0 };
            case 'viewer_search':
              return { rows: [], next: null, unavailable: false };
            case 'viewer_health_curve':
              return { initial: 1, points: [] };
            case 'viewer_waveform':
            case 'viewer_attempts':
            case 'music_collections':
            case 'score_sources':
              return [];
            case 'viewer_media':
              return args.kind === 'background' ? cover(args.hash) : new ArrayBuffer(0);
            case 'viewer_player_flag':
              return { cached: null, manual: null, linked: null };
            default:
              if (command.startsWith('score_') || command.startsWith('collection_'))
                throw Error('Unexpected write or score import');
              return null;
          }
        },
      },
    });
  }, recording());
  await page.goto(url);
  await expect(inspect(page).first()).toBeVisible();
}
async function snap(page: Page, name: string) {
  if (capture) {
    await page.evaluate(() => document.fonts.ready);
    const cover = page.locator('#replay-details img').first();
    await cover.waitFor({ state: 'attached' });
    await cover.evaluate((el) => (el as HTMLImageElement).decode());
    await page.mouse.move(0, 0);
    await page.screenshot({ path: capture + '/' + name + '.png', animations: 'disabled' });
  }
}
for (const [host, url] of Object.entries(hosts)) {
  test(host + ' ignores a late continuation after cancellation and retry', async ({ page }) => {
    await start(page, url);
    await page.evaluate(() => (sessionStorage.hold = 'yes'));
    await button(page, 'Refresh exports').click();
    await expect(page.getByText('1 found', { exact: true })).toBeVisible();
    await button(page, 'Cancel').click();
    await page.evaluate(() => sessionStorage.removeItem('hold'));
    await button(page, 'Retry').click();
    await expect(button(page, 'Refresh exports')).toBeEnabled();
    await page.evaluate(() => window.dispatchEvent(new Event('release-scan')));
    await expect.poll(() => page.evaluate(() => sessionStorage.delivered)).toBe('yes');
    await inspect(page).first().click();
    await expect(page.getByText('2 identical copies')).toBeVisible();
  });
  test(host + ' searches the whole scan and selects a matching late copy', async ({ page }) => {
    await start(page, url);
    await page.evaluate(() => (sessionStorage.large = '1'));
    await button(page, 'Refresh exports').click();
    await expect(page.locator('#replay-row-0')).toHaveAccessibleName(/Last Arrival/);
    await page.getByLabel('Order', { exact: true }).selectOption('combo');
    await expect(page.locator('#replay-row-0')).toHaveAccessibleName(/Last Arrival/);
    await button(page, 'Next page').click();
    await expect(page.locator('#replay-row-0')).not.toHaveAccessibleName(/Last Arrival/);
    const search = page.getByRole('searchbox', { name: 'Search beatmap or player' });
    await search.fill('fallback-only');
    await expect(button(page, /Inspect fallback-only/)).toHaveCount(1);
    await page.getByLabel('Installation', { exact: true }).selectOption('Desktop');
    await expect(button(page, /Inspect fallback-only/)).toHaveCount(0);
    await page.getByLabel('Installation', { exact: true }).selectOption('');
    await search.fill('late-archive');
    await expect(inspect(page)).toHaveCount(1);
    await inspect(page).click();
    await expect(button(page, /stable.*Desktop.*History/)).toHaveAttribute('aria-pressed', 'true');
    await page.getByLabel('Installation', { exact: true }).selectOption('Laptop');
    await expect(inspect(page)).toHaveCount(0);
    await page.getByLabel('Installation', { exact: true }).selectOption('Desktop');
    await page.getByLabel('Source', { exact: true }).selectOption('exports');
    await expect(inspect(page)).toHaveCount(0);
    await page.getByLabel('Source', { exact: true }).selectOption('history');
    await button(page, 'Cards').click();
    await inspect(page).click();
    await expect(page.getByRole('dialog')).toContainText('2 identical copies');
    await expect(page.getByRole('dialog')).toContainText('late-archive.osr');
  });
  test(host + ' selects an exact copy and returns from Viewer', async ({ page }) => {
    await start(page, url);
    await expect(page.getByRole('link', { name: 'Back to Toolbox' })).toHaveCount(
      host === 'toolbox' ? 1 : 0,
    );
    await inspect(page).first().click();
    await expect(page.getByText('2 identical copies')).toBeVisible();
    await expect(button(page, 'Table')).toHaveAttribute('aria-pressed', 'true');
    await snap(page, host + '-B');
    await button(page, 'Cards').click();
    await expect(inspect(page).first()).toHaveAttribute('aria-pressed', 'true');
    await inspect(page).first().press('Enter');
    await expect(page.getByRole('dialog')).toContainText('2 identical copies');
    await page.keyboard.press('Escape');
    await expect(inspect(page).first()).toBeFocused();
    await page.setViewportSize({ width: 640, height: 800 });
    await inspect(page).first().click();
    await expect(button(page, 'Open in Replay Viewer')).toBeVisible();
    await button(page, 'Close').click();
    await page.setViewportSize({ width: 1440, height: 900 });
    await button(page, 'Table').click();
    await button(page, /lazer.*Laptop.*Export/).click();
    await button(page, 'Favorite').click();
    await button(page, 'Undo').click();
    await expect(button(page, 'Favorite')).toBeVisible();
    await button(page, 'Open in Replay Viewer').click();
    await expect(page.getByRole('slider', { name: 'Replay position' })).toBeVisible();
    expect(await page.evaluate(() => sessionStorage.opened)).toBe('f' + '1'.padStart(63, '0'));
    await button(page, 'Back to Replay Manager').click();
    await expect(button(page, 'Open in Replay Viewer')).toBeFocused();
    await expect(button(page, /lazer.*Laptop.*Export/)).toHaveAttribute('aria-pressed', 'true');
    await page.setViewportSize({ width: 640, height: 800 });
    await button(page, /^Hide Sea of Glass/)
      .first()
      .click();
    await inspect(page).first().click();
    await expect(button(page, 'Open in Replay Viewer')).toBeInViewport();
    await snap(page, host + '-B-compact');
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
      640,
    );
  });
  test(
    host + ' opens the cover grid, saves changes and returns to the selected copy',
    async ({ page }) => {
      await start(page, url);
      await button(page, 'Cards').click();
      const cards = page.getByRole('article');
      await expect(cards).toHaveCount(12);
      await expect(page.getByRole('dialog')).toHaveCount(0);
      for (const [width, height, columns, label] of [
        [1440, 900, 4, 'wide'],
        [1280, 900, 3, 'desktop'],
        [480, 800, 1, 'narrow'],
      ] as const) {
        await page.setViewportSize({ width, height });
        await expect(cards.locator('img')).toHaveCount(12);
        await cards
          .locator('img')
          .evaluateAll((images) =>
            Promise.all(images.map((img) => (img as HTMLImageElement).decode())),
          );
        await page.evaluate(() => document.fonts.ready);
        await page.mouse.move(0, 0);
        const across = await cards.evaluateAll(
          (nodes) =>
            nodes.filter(
              (n) => n.getBoundingClientRect().top === nodes[0]!.getBoundingClientRect().top,
            ).length,
        );
        expect(across).toBe(columns);
        expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
          width,
        );
        if (capture)
          await page.screenshot({
            path: capture + '/' + host + '-C-' + label + '.png',
            animations: 'disabled',
          });
      }
      await inspect(page).first().press('Enter');
      await button(page, /lazer.*Laptop.*Export/).click();
      await button(page, 'Favorite').click();
      await button(page, 'Undo').click();
      await expect(button(page, 'Favorite')).toBeVisible();
      await snap(page, host + '-C-dialog');
      await button(page, 'Open in Replay Viewer').click();
      await expect(page.getByRole('slider', { name: 'Replay position' })).toBeVisible();
      await button(page, 'Open navigation').click();
      await button(page, 'Back to Replay Manager').click();
      await expect(button(page, 'Open in Replay Viewer')).toBeFocused();
      await expect(button(page, /lazer.*Laptop.*Export/)).toHaveAttribute('aria-pressed', 'true');
      await page.keyboard.press('Escape');
      await expect(inspect(page).first()).toBeFocused();
    },
  );
  test(
    host + ' Back returns focus to the second card after another selection',
    async ({ page }) => {
      await start(page, url);
      await button(page, 'Cards').click();
      const first = page.locator('#replay-row-0');
      const second = page.locator('#replay-row-1');
      await first.press('Enter');
      await expect(page.getByRole('dialog')).toBeVisible();
      await page.keyboard.press('Escape');
      await expect(first).toBeFocused();
      await second.press('Enter');
      await expect(page.getByRole('dialog')).toHaveAccessibleName('Sea of Glass');
      await page.goBack();
      await expect(page.getByRole('dialog')).toHaveCount(0);
      await expect(second).toBeFocused();
      await page.goForward();
      await expect(page.getByRole('dialog')).toHaveAccessibleName('Sea of Glass');
      await page.keyboard.press('Escape');
      await expect(second).toBeFocused();
    },
  );
  test(
    host + ' recovers a pending and failed scan inside the recording dialog',
    async ({ page }) => {
      await start(page, url);
      await button(page, 'Cards').click();
      await inspect(page).first().click();
      await button(page, /lazer.*Laptop.*Export/).click();
      await button(page, 'Open in Replay Viewer').click();
      await expect(page.getByRole('slider', { name: 'Replay position' })).toBeVisible();
      await page.evaluate(() => (sessionStorage.indexing = '1'));
      await button(page, 'Back to Replay Manager').click();
      const dialog = page.getByRole('dialog');
      const open = dialog.getByRole('button', { name: 'Open in Replay Viewer' });
      const retry = dialog.getByRole('button', { name: 'Retry' });
      await expect(dialog.getByText('Checking recordings…')).toBeVisible();
      await expect(open).toBeDisabled();
      await dialog.getByRole('button', { name: 'Cancel' }).click();
      await expect(dialog.getByText('Canceled')).toBeVisible();
      await page.evaluate(() => {
        sessionStorage.removeItem('indexing');
        sessionStorage.failScan = '1';
      });
      await retry.click();
      await expect(dialog.getByText(/Could not read recordings/)).toBeVisible();
      await expect(open).toBeDisabled();
      await page.evaluate(() => sessionStorage.removeItem('failScan'));
      await retry.click();
      await expect(open).toBeEnabled();
      await expect(dialog.getByRole('button', { name: /lazer.*Laptop.*Export/ })).toHaveAttribute(
        'aria-pressed',
        'true',
      );
    },
  );
  test(host + ' keeps the selected occurrence, query and saved layout', async ({ page }) => {
    await start(page, url);
    const search = page.getByRole('searchbox', { name: 'Search beatmap or player' });
    await search.fill('Mica');
    await inspect(page).first().click();
    await button(page, /lazer.*Laptop.*Export/).click();
    await button(page, 'Cards').click();
    await inspect(page).first().click();
    await expect(button(page, /lazer.*Laptop.*Export/)).toHaveAttribute('aria-pressed', 'true');
    await page.keyboard.press('Escape');
    await expect(search).toHaveValue('Mica');
    await button(page, 'Table').click();
    await expect(button(page, /lazer.*Laptop.*Export/)).toHaveAttribute('aria-pressed', 'true');
    await button(page, 'Cards').click();
    await page.reload();
    await expect(button(page, 'Cards')).toHaveAttribute('aria-pressed', 'true');
    await button(page, 'Table').click();
    await page.reload();
    await expect(button(page, 'Table')).toHaveAttribute('aria-pressed', 'true');
  });
  test(
    host + ' cancels refresh and retries without losing the previous inventory',
    async ({ page }) => {
      await start(page, url);
      await page.evaluate(() => (sessionStorage.indexing = '1'));
      await button(page, 'Refresh exports').click();
      await button(page, 'Cancel').click();
      await expect(page.getByText('Canceled', { exact: true })).toBeVisible();
      await expect(inspect(page).first()).toBeVisible();
      await page.evaluate(() => sessionStorage.removeItem('indexing'));
      await button(page, 'Retry').click();
      await expect(page.getByText('Canceled', { exact: true })).toHaveCount(0);
      await inspect(page).first().click();
      await button(page, 'Favorite').click();
      await button(page, 'Favorites').click();
      await expect(inspect(page)).toHaveCount(1);
    },
  );
  test(
    host + ' exposes Toolbox copies in Viewer and rechecks the source on return',
    async ({ page }) => {
      await copies(page);
      await start(page, url);
      await inspect(page).first().click();
      await button(page, 'Open in Replay Viewer').click();
      await expect(page.getByRole('slider', { name: 'Replay position' })).toBeVisible();
      await button(page, 'Search replays').click();
      await button(page, 'More filters').click();
      const collection = page.getByLabel('Collection', { exact: true });
      await expect(collection.locator('optgroup[label="Toolbox copies"]')).toHaveCount(1);
      await collection.selectOption(key);
      await expect(collection).toHaveValue(key);
      await page.evaluate(() => (sessionStorage.revoked = '1'));
      await button(page, 'Back to Replay Manager').click();
      await expect(button(page, /stable.*Desktop.*History/)).toHaveCount(0);
      await expect(button(page, 'Open in Replay Viewer')).toBeDisabled();
      await button(page, /lazer.*Laptop.*Export/).click();
      await expect(button(page, 'Open in Replay Viewer')).toBeEnabled();
    },
  );
  test(host + ' switches on page two and preserves a visible recording', async ({ page }) => {
    await start(page, url);
    await button(page, 'Next page').click();
    const target = page.locator('#replay-row-10');
    await target.evaluate((el) => el.scrollIntoView({ block: 'start' }));
    const focused = await page.locator('[id^="replay-row-"]').evaluateAll((nodes) => {
      const top = document
        .querySelector('section[aria-label="Replay results"]')!
        .getBoundingClientRect().top;
      return nodes.find((n) => n.getBoundingClientRect().bottom > top)?.id;
    });
    await button(page, 'Cards').click();
    await expect(page.locator('#' + focused)).toBeInViewport();
    await target.click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(target).toBeFocused();
    await page.goBack();
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await target.click();
    await page.keyboard.press('Escape');
    await button(page, 'Table').click();
    await expect(target).toHaveAttribute('aria-expanded', 'true');
    await expect(target).toBeInViewport();
    await page.keyboard.press('Escape');
    await expect(target).toBeFocused();
    await expect(target).toHaveAttribute('aria-expanded', 'false');
  });
  test(
    host + ' preserves active playback on cancellation and supports history Back',
    async ({ page }) => {
      await start(page, url);
      await inspect(page).first().click();
      await button(page, 'Open in Replay Viewer').click();
      await expect(page.getByRole('slider', { name: 'Replay position' })).toBeVisible();
      await page.goBack();
      await expect(button(page, 'Open in Replay Viewer')).toBeFocused();
      await button(page, /Inspect Midnight Relay/)
        .first()
        .click();
      await button(page, 'Open in Replay Viewer').click();
      await expect(button(page, 'Replace replay')).toBeVisible();
      await page.keyboard.press('Escape');
      await expect(button(page, 'Replace replay')).toHaveCount(0);
      expect(await page.evaluate(() => sessionStorage.opened)).toBe('1'.padStart(64, '0'));
    },
  );
  test(host + ' locates the missing revision without losing search', async ({ page }) => {
    await start(page, url);
    await page.keyboard.press('/');
    await page.keyboard.type('Paper Skies');
    await button(page, /^Inspect Paper Skies/)
      .first()
      .click();
    await button(page, 'Locate beatmap').click();
    await expect(page.getByText('3'.repeat(32))).toBeVisible();
    await button(page, 'Locate beatmap').click();
    await expect(page.getByText('That file has a different map revision.')).toBeVisible();
    await button(page, 'Locate beatmap').click();
    await expect(page.getByRole('slider', { name: 'Replay position' })).toBeVisible();
    await button(page, 'Back to Replay Manager').click();
    await expect(page.getByRole('searchbox', { name: 'Search beatmap or player' })).toHaveValue(
      'Paper Skies',
    );
  });
}
