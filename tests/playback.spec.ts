import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
for (const host of ['toolbox', 'score-explorer']) {
  test(
    host + ' · the sidebar player follows the listener and the in-window popout docks',
    async ({ page }) => {
      await page.setViewportSize({ width: 1280, height: 800 });
      await page.goto('http://127.0.0.1:' + (host === 'toolbox' ? 4420 : 4422));
      if (host === 'toolbox') await page.getByRole('link', { name: 'Open Score Explorer' }).click();
      const idle = page.getByText('Your soundtrack');
      await expect(idle).toBeVisible();
      await expect(button(page, 'Play audio')).toBeDisabled();
      await button(page, 'Try sample').click();
      await page.getByRole('button', { name: /^Inspect Afterglow/ }).click();
      await button(page, 'Play song').click();
      await expect(page.getByRole('dialog')).toHaveCount(0);
      await expect(button(page, 'Pause audio')).toBeVisible();
      await button(page, 'Expand music controls').click();
      const position = page.getByRole('slider', { name: 'Song position' });
      const volume = page.getByRole('slider', { name: 'Music volume' });
      await expect.poll(async () => Number(await position.inputValue())).toBeGreaterThan(0);
      await volume.press('ArrowLeft');
      await expect(volume).toHaveValue('0.49');
      await button(page, 'Pause audio').click();
      const before = Number(await position.inputValue());
      await position.press('ArrowRight');
      await expect.poll(async () => Number(await position.inputValue())).toBeGreaterThan(before);
      await button(page, 'Play audio').click();
      await button(page, 'Float music player').click();
      const handle = button(page, 'Move music player');
      const origin = (await handle.boundingBox())!;
      await handle.press('ArrowRight');
      await expect.poll(async () => (await handle.boundingBox())!.x).toBeGreaterThan(origin.x);
      if (host === 'toolbox') {
        const current = Number(await position.inputValue());
        await page.getByRole('link', { name: 'Back to Toolbox' }).click();
        await expect(button(page, 'Pause audio')).toBeVisible();
        await expect(handle).toBeVisible();
        await page.getByRole('link', { name: 'Open osu! Chart' }).click();
        await expect(page.getByRole('heading', { name: 'Compare players' })).toBeVisible();
        await expect.poll(async () => Number(await position.inputValue())).toBeGreaterThan(current);
        await expect(volume).toHaveValue('0.49');
      }
      await page.setViewportSize({ width: 480, height: 420 });
      await expect(handle).toBeInViewport();
      await button(page, 'Dock music player').click();
      await expect(page.getByRole('dialog', { name: 'Navigation' })).toBeVisible();
      await button(page, 'Stop audio').click();
      await expect(idle).toBeVisible();
      await expect(button(page, 'Browse music')).toBeVisible();
      expect(await page.evaluate(() => localStorage.getItem('osu-toolbox.volume.v1'))).toBe('0.49');
    },
  );
}

const toolbox = 'http://127.0.0.1:4420/';
const player = (page: Page) => page.getByRole('region', { name: 'Music player' });
const browser = (page: Page) => page.getByRole('dialog', { name: 'Music library' });

test('an unplayed song and a collection work without importing any scores', async ({ page }) => {
  await page.goto(toolbox);
  const browse = button(page, 'Browse music');
  await browse.press('Enter');
  const search = page.getByRole('searchbox', { name: 'Search songs' });
  const collection = page.getByLabel('Collection', { exact: true });
  await search.fill('No such song');
  await button(page, 'Clear filters').click();
  await expect(search).toBeFocused();
  await collection.selectOption('sample-night');
  await search.fill('Kinu');
  await expect(browser(page).getByRole('listitem')).toHaveCount(1);
  await button(page, 'Play Nightfall by Kinu').press('Enter');
  await expect(browse).toBeFocused();
  await expect(player(page)).toContainText('Nightfall');
  await page.getByRole('link', { name: 'Open osu! Chart' }).click();
  await expect(player(page)).toContainText('Nightfall');
  await browse.click();
  await expect(search).toHaveValue('Kinu');
  await search.clear();
  await collection.selectOption('sample-practice');
  await button(page, 'Play all').click();
  await expect(player(page)).toContainText('Afterglow');
  await expect(button(page, 'Previous song')).toBeDisabled();
  await browse.click();
  await collection.selectOption('sample-night');
  await expect(button(page, 'Play Nightfall by Kinu')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(browse).toBeFocused();
  await button(page, 'Next song').press('Enter');
  await expect(player(page)).toContainText('Sea of Glass');
  await expect(button(page, 'Previous song')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(player(page)).toContainText('Afterglow');
  await expect(button(page, 'Next song')).toBeFocused();
  await button(page, 'Expand music controls').click();
  await page.getByRole('slider', { name: 'Song position' }).press('End');
  await expect(player(page)).toContainText('Sea of Glass');
  await expect(button(page, 'Next song')).toBeDisabled();
});

test('shuffle visits every song once and Previous retraces the queue', async ({ page }) => {
  await page.goto('http://127.0.0.1:4422/');
  await button(page, 'Browse music').click();
  await button(page, 'Play all').click();
  const count = 9;
  const title = player(page).getByRole('strong');
  await expect(button(page, 'Pause audio')).toBeVisible();
  const first = await title.innerText();
  await button(page, 'Shuffle').click();
  await expect(button(page, 'Shuffle')).toHaveAttribute('aria-pressed', 'true');
  await expect(title).toHaveText(first);
  const order = [first];
  for (let i = 2; i <= count; i++) {
    await button(page, 'Next song').click();
    await expect(player(page)).toContainText(i + ' of ' + count);
    order.push(await title.innerText());
  }
  expect(new Set(order).size).toBe(count);
  await expect(button(page, 'Next song')).toBeDisabled();
  await button(page, 'Previous song').click();
  await expect(title).toHaveText(order[count - 2]!);
  await button(page, 'Next song').click();
  await expect(title).toHaveText(order[count - 1]!);
});

test('music browser remains keyboard accessible in the drawer and floating player', async ({
  page,
}) => {
  await page.setViewportSize({ width: 375, height: 420 });
  await page.goto(toolbox);
  await button(page, 'Open navigation').click();
  await button(page, 'Browse music').click();
  await expect(browser(page).getByRole('listitem')).toHaveCount(9);
  const results = await new AxeBuilder({ page })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21aa', 'wcag22aa'])
    .analyze();
  expect(results.violations.map((v) => v.id)).toEqual([]);
  await page.keyboard.press('Escape');
  await expect(button(page, 'Browse music')).toBeFocused();
  await button(page, 'Float music player').press('Enter');
  await button(page, 'Browse music').click();
  await page.setViewportSize({ width: 240, height: 420 });
  expect(await browser(page).evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  await browser(page).getByRole('button', { name: 'Shuffle', exact: true }).press('Enter');
  await expect(button(page, 'Move music player')).toBeInViewport();
  await expect(player(page).getByRole('button', { name: 'Shuffle' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await button(page, 'Dock music player').click();
  await expect(page.getByRole('dialog', { name: 'Navigation' })).toBeVisible();
});

test('a bounded library survives stale pages, failed replacements and a stopped load', async ({
  page,
}) => {
  await page.addInitScript(() => {
    let added = false;
    let refreshes = 0;
    let scanned = false;
    // Ten seconds of silent 8 kHz PCM for the local webview fixture.
    const wave = new ArrayBuffer(160044);
    const out = new DataView(wave);
    const tag = (offset: number, name: string) =>
      new Uint8Array(wave, offset, name.length).set(new TextEncoder().encode(name));
    tag(0, 'RIFF');
    out.setUint32(4, wave.byteLength - 8, true);
    tag(8, 'WAVEfmt ');
    out.setUint32(16, 16, true);
    out.setUint16(20, 1, true);
    out.setUint16(22, 1, true);
    out.setUint32(24, 8000, true);
    out.setUint32(28, 16000, true);
    out.setUint16(32, 2, true);
    out.setUint16(34, 16, true);
    tag(36, 'data');
    out.setUint32(40, wave.byteLength - 44, true);
    const wait = (name: string) =>
      new Promise<void>((resolve) => {
        document.documentElement.setAttribute('data-wait', name);
        window.addEventListener(name, () => resolve(), { once: true });
      });
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        async invoke(
          command: string,
          args: {
            id: string;
            kind: string;
            customSongs: boolean;
            query: { offset: number; limit: number; search: string };
          },
        ) {
          switch (command) {
            case 'music_collections':
              return [];
            case 'score_add_source':
              added = args.kind === 'stable' && args.customSongs;
              return added;
            case 'music_refresh':
              scanned = added;
              refreshes++;
              return { warnings: 0 };
            case 'music_songs': {
              const { offset, limit, search } = args.query;
              if (!scanned) return { total: 0, tracks: [] };
              if (limit > 100) throw Error('Oversized page');
              if (search === 'slow') await wait('finish-query');
              const total = 1000000;
              return {
                total,
                revision: refreshes < 3 ? 'catalog-one' : 'catalog-two',
                tracks: Array.from({ length: Math.min(limit, total - offset) }, (_, i) => ({
                  id: String(offset + i),
                  title: (search || 'Track') + ' ' + (offset + i),
                  artist: 'Mori',
                })),
              };
            }
            case 'music_track':
              if (args.id === '1') throw Error('A private path should never reach this screen.');
              if (args.id === '3') await wait('finish-track');
              if (['5', '6', '7'].includes(args.id)) throw Error('Unavailable');
              return wave;
            default:
              throw Error('Unexpected request ' + command);
          }
        },
      },
    });
  });
  await page.goto(toolbox);
  const browse = button(page, 'Browse music');
  await browse.click();
  await expect(browser(page)).toContainText('No songs yet');
  await button(page, 'Add installation').click();
  await page.getByRole('checkbox', { name: 'Use a separate Songs folder' }).check();
  await button(page, 'Choose folder').click();
  const rows = browser(page).getByRole('listitem');
  await expect(rows).toHaveCount(12);
  await button(page, 'Next page').click();
  await expect(rows.first()).toContainText('Track 12');
  const search = page.getByRole('searchbox', { name: 'Search songs' });
  await search.fill('slow');
  await expect(page.locator('html')).toHaveAttribute('data-wait', 'finish-query');
  await search.clear();
  await expect(rows.first()).toContainText('Track 0');
  await page.evaluate(() => window.dispatchEvent(new Event('finish-query')));
  await button(page, 'Play Track 0 by Mori').click();
  await expect(button(page, 'Pause audio')).toBeVisible();
  await button(page, 'Next song').click();
  await expect(player(page)).toContainText('unavailable');
  await expect(player(page)).not.toContainText('private path');
  await expect(player(page)).toContainText('Track 0');
  await expect(button(page, 'Pause audio')).toBeVisible();
  await button(page, 'Expand music controls').click();
  const position = page.getByRole('slider', { name: 'Song position' });
  await position.press('End');
  await expect(player(page)).toContainText('Track 2');
  await expect(player(page)).toContainText('Skipped one unavailable song.');
  await browse.click();
  await button(page, 'Refresh library').click();
  await expect(browser(page)).toContainText('Music library refreshed.');
  await page.keyboard.press('Escape');
  await expect(button(page, 'Next song')).toBeEnabled();
  await browse.click();
  await button(page, 'Refresh library').click();
  await expect(browser(page)).toContainText('Music library refreshed.');
  await page.keyboard.press('Escape');
  await expect(player(page)).toContainText('The library changed.');
  await expect(button(page, 'Next song')).toHaveCount(0);
  await expect(button(page, 'Pause audio')).toBeVisible();
  await browse.click();
  await button(page, 'Play Track 4 by Mori').click();
  await expect(player(page)).toContainText('Track 4');
  await position.press('End');
  await expect(player(page)).toContainText('Playback stopped.');
  await expect(player(page)).toContainText('Track 4');
  await browse.click();
  await button(page, 'Play Track 3 by Mori').click();
  await expect(page.locator('html')).toHaveAttribute('data-wait', 'finish-track');
  await page.keyboard.press('Escape');
  await button(page, 'Stop audio').click();
  await page.evaluate(() => window.dispatchEvent(new Event('finish-track')));
  await expect(player(page)).toContainText('Your soundtrack');
  await expect(button(page, 'Play audio')).toBeDisabled();
  await expect(button(page, 'Next song')).toHaveCount(0);
});
