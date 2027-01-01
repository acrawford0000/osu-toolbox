import { expect, test, type Page } from '@playwright/test';
import { themeNames } from '../packages/ui/src/theme';
import { launcherApps } from '../tooling/catalog.mjs';

const appIds = launcherApps()
  .map((app) => app.id)
  .sort();

async function expectCatalog(page: Page) {
  const links = page.locator('[data-home-app]');
  await expect(links).toHaveCount(appIds.length);
  expect(
    await links.evaluateAll((nodes) =>
      nodes.map((node) => node.getAttribute('data-home-app')).sort(),
    ),
  ).toEqual(appIds);
}

const url = 'http://127.0.0.1:4420/';
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const link = (page: Page, name: string) => page.getByRole('link', { name, exact: true });

async function layout(page: Page, value: string) {
  await link(page, 'Global Settings').click();
  await page.getByLabel('Home layout').selectOption(value);
  await link(page, 'Back to Toolbox').click();
}

test('Home · every app returns to its launcher selection in both directions', async ({ page }) => {
  await page.goto(url);
  const back = link(page, 'Back to Toolbox');
  for (const id of appIds) {
    await test.step(id, async () => {
      await page.locator('[data-home-app="' + id + '"]').click();
      await expect(back).toBeVisible();
      await back.click();
      await expect(page.locator('[data-app-preview]')).toHaveAttribute('data-app-preview', id);
      await page.goBack();
      await expect(page).toHaveURL(url + '#' + id);
      await expect(back).toBeVisible();
      await page.goForward();
      await expect(page.locator('[data-app-preview]')).toHaveAttribute('data-app-preview', id);
    });
  }
});

test('Home · the first visit is populated offline and follows the current theme', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.goto(url);
  const preview = page.locator('[data-app-preview]');
  await expect(preview).toHaveAttribute('src', '/previews/replay-viewer-dark.webp');
  await page.emulateMedia({ colorScheme: 'light' });
  await expect(preview).toHaveAttribute('src', '/previews/replay-viewer-light.webp');
  await button(page, 'Change theme, System').click();
  await button(page, 'Nord').click();
  await expect(preview).toHaveAttribute('src', '/previews/replay-viewer-nord.webp');
  await button(page, 'Preview Score Explorer').click();
  await button(page, 'Enlarge Score Explorer preview').click();
  await expect(page.getByRole('dialog').getByRole('img')).toHaveAttribute(
    'src',
    '/previews/score-explorer-nord.webp',
  );
  await page.keyboard.press('Escape');
  await expectCatalog(page);
  const palettes = Object.keys(themeNames).filter((name) => name !== 'system');
  for (const app of appIds) {
    await page.evaluate(
      async ({ app, palettes }) =>
        Promise.all(
          palettes.map(async (palette) => {
            const img = new Image();
            img.src = '/previews/' + app + '-' + palette + '.webp';
            await img.decode();
            if (!img.naturalWidth) throw Error(img.src);
          }),
        ),
      { app, palettes },
    );
  }
  await page.reload();
  await expect(preview).toHaveAttribute('src', '/previews/replay-viewer-nord.webp');
});

test('Home · keyboard, search, favorites and selection survive an app visit', async ({ page }) => {
  await page.goto(url);
  await page.keyboard.press('/');
  const query = page.getByRole('searchbox', { name: 'Find an app or task' });
  await query.fill('zzz no app');
  await expect(page.getByText('0 apps', { exact: true })).toBeVisible();
  await button(page, 'Show all apps').click();
  await expect(query).toBeFocused();
  await query.fill('chart');
  await expect(page.getByText('1 app', { exact: true })).toBeVisible();
  await query.press('ArrowLeft');
  expect(await query.evaluate((el: HTMLInputElement) => el.selectionStart)).toBe(4);
  await query.press('ArrowRight');
  expect(await query.evaluate((el: HTMLInputElement) => el.selectionStart)).toBe(5);
  await button(page, 'Add to favorites').click();
  await query.press('Enter');
  await link(page, 'Back to Toolbox').click();
  await expect(query).toHaveValue('chart');
  await expect(page.locator('[data-app-preview]')).toHaveAttribute('data-app-preview', 'chart');
  await page.keyboard.press('Escape');
  await expect(query).toHaveValue('');
  await page.keyboard.press('ArrowDown');
  await expect(button(page, 'Preview Beatmap Auditor')).toBeFocused();
  await expect(page.getByText(`1 of ${appIds.length} apps`, { exact: true })).toBeVisible();
  await page.keyboard.press('ArrowLeft');
  await expect(button(page, 'Preview Player Progress')).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await expect(button(page, 'Preview Beatmap Auditor')).toBeFocused();
  await page.reload();
  await button(page, 'Favorites').click();
  await expect(link(page, 'Open Player Progress')).toBeVisible();
  await expect(link(page, 'Open Replay Manager')).toHaveCount(0);
  await expect(page.locator('[data-launch-motion]')).toHaveCount(0);
});

test('Home · Tab and Shift+Tab preserve the app through preview and back', async ({ page }) => {
  await page.goto(url);
  const sort = button(page, 'Sort alphabetically');
  const row = button(page, 'Preview Replay Manager');
  const open = link(page, 'Open Replay Manager');
  const zoom = button(page, 'Enlarge Replay Manager preview');
  await sort.press('Tab');
  await page.keyboard.press('ArrowDown');
  await expect(row).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(open).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(zoom).toBeFocused();
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('button', { name: 'Close' })).toBeFocused();
  await expect(dialog).toHaveCSS('animation-name', 'none');
  await page.keyboard.press('Escape');
  await expect(zoom).toBeFocused();
  for (const control of [open, row, sort]) {
    await page.keyboard.press('Shift+Tab');
    await expect(control).toBeFocused();
  }
  await page.keyboard.press('Tab');
  await expect(row).toBeFocused();
  await expect(row).toHaveAttribute('aria-pressed', 'true');
});

test('Home · focus survives clearing a query and removing the last favorite', async ({ page }) => {
  await page.addInitScript(() =>
    localStorage.setItem(
      'osu-toolbox.home.v1',
      JSON.stringify({ favorites: ['replay-viewer', 'chart'] }),
    ),
  );
  await page.goto(url);
  const query = page.getByRole('searchbox', { name: 'Find an app or task' });
  await query.fill('chart');
  await query.press('Tab');
  await expect(button(page, 'Clear find an app or task')).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(query).toBeFocused();
  await expect(query).toHaveValue('');
  await button(page, 'Favorites').press('Enter');
  await button(page, 'Remove from favorites').press('Space');
  await expect(button(page, 'Preview Player Progress')).toBeFocused();
  await button(page, 'Remove from favorites').press('Space');
  await expect(button(page, 'Show all apps')).toBeVisible();
  await expect(query).toBeFocused();
});

test('Home · wheel and keys scroll the carousel through intermediate positions and settle on the selected row', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.goto(url);
  const selected = page.locator('[data-carousel-row] button[aria-pressed="true"]');
  await expect(selected).toBeVisible();
  const initial = await selected.getAttribute('aria-label');
  const centered = () =>
    selected.evaluate((button) => {
      const row = button.closest('[data-carousel-row]')!;
      const reel = row.closest('[data-carousel-viewport]')!.getBoundingClientRect();
      const bounds = row.getBoundingClientRect();
      return Math.abs(bounds.top + bounds.height / 2 - reel.top - reel.height / 2) < 2;
    });
  await expect.poll(centered).toBe(true);

  // Measure vertical movement of the next row, independently of the
  // horizontal emphasis and the preview's launch/return animation.
  const positions = await selected.evaluate(async (button) => {
    const row = button.closest('[data-carousel-row]')!;
    const next = row.nextElementSibling!;
    const before = next.getBoundingClientRect().top;
    const target = row.getBoundingClientRect().top;
    button.dispatchEvent(new WheelEvent('wheel', { bubbles: true, cancelable: true, deltaY: 100 }));
    const viewport = row.closest('[data-carousel-viewport]')!;
    const samples = [];
    const offsets = new Set<number>();
    for (let i = 0; i < 60; i++) {
      await new Promise(requestAnimationFrame);
      offsets.add(viewport.scrollTop);
      const y = next.getBoundingClientRect().top;
      if (Math.abs(y - target) < 2) break;
      if (y < before - 1 && y > target + 1) samples.push(y);
    }
    return { samples, scrollPositions: offsets.size };
  });
  // The strip moves visually while the viewport stays parked at its destination.
  expect(positions.scrollPositions).toBe(1);
  expect(positions.samples.length).toBeGreaterThan(0);
  await expect(selected).not.toHaveAttribute('aria-label', initial!);
  await expect.poll(centered).toBe(true);
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowLeft');
  await expect(selected).toHaveAttribute('aria-label', initial!);
  await expect(selected).toBeFocused();
  await expect.poll(centered).toBe(true);

  const rows = page.locator('[data-carousel-row]');
  const first = rows.first().getByRole('button').first();
  const last = rows.last().getByRole('button').first();
  await first.click();
  await expect(first).toHaveAttribute('aria-pressed', 'true');
  await expect.poll(centered).toBe(true);
  await page.keyboard.press('ArrowUp');
  await expect(last).toBeFocused();
  await expect.poll(centered).toBe(true);
  await page.keyboard.press('ArrowRight');
  await expect(first).toBeFocused();
  await expect.poll(centered).toBe(true);

  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.keyboard.press('ArrowDown');
  await expect(first).toHaveAttribute('aria-pressed', 'false');
  expect(await centered()).toBe(true);
});

test('Home · Enter immediately launches the current choice after wheel, click and keyboard navigation', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.goto(url);
  const back = link(page, 'Back to Toolbox');
  const open = async (id: string) => {
    await page.keyboard.press('Enter');
    await expect(page).toHaveURL(url + '#' + id);
    await back.click();
    await expect(page.locator('[data-app-preview]')).toHaveAttribute('data-app-preview', id);
    await expect(page.getByRole('main')).toBeFocused();
  };
  await button(page, 'All apps').click();
  await button(page, 'Preview Replay Viewer').dispatchEvent('wheel', { deltaY: 100 });
  await expect(button(page, 'Preview Replay Manager')).toBeFocused();
  await open('replay-manager');
  await button(page, 'Preview Replay Viewer').click();
  await open('replay-viewer');
  await page.keyboard.press('ArrowLeft');
  await open('score-explorer');
  await page.keyboard.press('/');
  const search = page.getByRole('searchbox', { name: 'Find an app or task' });
  await expect(search).toBeFocused();
  await button(page, 'Preview Score Explorer').dispatchEvent('wheel', { deltaY: 100 });
  await expect(search).toBeFocused();
  await open('replay-viewer');
});

test('Home · double-click launches the original app even as its row moves away', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.goto(url);
  const selected = button(page, 'Preview Replay Viewer');
  await selected.dblclick();
  await expect(page).toHaveURL(url + '#replay-viewer');
  await link(page, 'Back to Toolbox').click();
  await expect(page.getByRole('main')).toBeFocused();

  const row = button(page, 'Preview Skin Studio');
  await expect(row).toBeVisible();
  // A physical double-click stays at the original pointer coordinates.
  const rect = (await row.boundingBox())!;
  const x = rect.x + rect.width / 2;
  const y = rect.y + rect.height / 2;
  // Keep the interval independent of locator and assertion round trips.
  await page.mouse.click(x, y);
  await page.waitForTimeout(110);
  await page.mouse.click(x, y);
  await expect(page).toHaveURL(url + '#skin-studio');
  await link(page, 'Back to Toolbox').click();
  await expect(row).toHaveAttribute('aria-pressed', 'true');
});

test('Home · expand the preview to launch and shrink back, with immediate reversal and reduced motion', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.goto(url);
  await button(page, 'Preview Skin Studio').click();
  const launch = link(page, 'Launch Skin Studio');
  const layer = page.locator('[data-launch-motion]');
  await launch.click();
  await expect(layer).toHaveAttribute('data-launch-motion', 'open');
  await page.goBack();
  await expect(layer).toHaveCount(0);
  await expect(launch).toBeVisible();
  // The return animation can finish before Playwright resumes after the click.
  await page.evaluate(() => {
    new MutationObserver((entries) => {
      for (const entry of entries) {
        for (const node of entry.addedNodes) {
          if (node instanceof HTMLElement && node.dataset.launchMotion)
            document.body.dataset.animated = node.dataset.launchMotion;
        }
      }
    }).observe(document.body, { childList: true });
  });
  await launch.click();
  await link(page, 'Back to Toolbox').click();
  const body = page.locator('body');
  await expect(body).toHaveAttribute('data-animated', 'return');
  await expect(layer).toHaveCount(0);
  await expect(launch).toBeVisible();
  await expect(page.getByRole('main')).toBeFocused();
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await body.evaluate((element) => element.removeAttribute('data-animated'));
  await launch.click();
  await link(page, 'Back to Toolbox').click();
  await expect(launch).toBeVisible();
  await expect(body).not.toHaveAttribute('data-animated');
});

test('Home · all four layouts persist, shortcut edits swap cleanly and launch by number', async ({
  page,
}) => {
  await page.goto(url);
  for (const value of ['groups', 'cards', 'shortcuts', 'carousel']) {
    await layout(page, value);
    await page.reload();
    await expectCatalog(page);
    if (value === 'shortcuts') {
      await button(page, 'Edit shortcuts').click();
      await page.getByLabel('Shortcut 1', { exact: true }).selectOption('replay-viewer');
      await button(page, 'Save shortcuts').click();
      await page.reload();
      await expect(link(page, 'Open Replay Viewer')).toBeVisible();

      await page.keyboard.press('1');
      await expect(page).toHaveURL(/#replay-viewer$/);
      await link(page, 'Back to Toolbox').click();
    }
    await link(page, 'Global Settings').click();
    await expect(page.getByLabel('Home layout')).toHaveValue(value);
    await link(page, 'Back to Toolbox').click();
  }
  await expect(page.locator('[data-app-preview]')).toBeVisible();
});

test('Home · broken preferences recover and the picker still works with blocked storage', async ({
  page,
}) => {
  await page.addInitScript(() =>
    localStorage.setItem('osu-toolbox.home.v1', '{"layout":"gone","shortcuts":[null]}'),
  );
  await page.goto(url);
  await expect(page.locator('[data-app-preview]')).toBeVisible();
  await page.evaluate(() =>
    Object.defineProperty(window, 'localStorage', {
      get() {
        throw Error('blocked');
      },
    }),
  );
  await button(page, 'Change theme, System').click();
  await button(page, 'Nord').click();
  await link(page, 'Open Replay Viewer').click();
  await link(page, 'Back to Toolbox').click();
  await expect(page.locator('[data-app-preview]')).toHaveAttribute(
    'src',
    '/previews/replay-viewer-nord.webp',
  );
  await layout(page, 'cards');
  await expect(page.getByText(/Changes to Home apply only/)).toBeVisible();
  await expectCatalog(page);
});

test('Home · card layouts recover keyboard focus without clearing other choices', async ({
  page,
}) => {
  await page.goto(url);
  const search = page.getByRole('searchbox', { name: 'Find an app or task' });
  for (const mode of ['groups', 'cards', 'shortcuts']) {
    await layout(page, mode);
    if (mode === 'groups') await button(page, 'Collapse all').click();
    await search.fill('no-matching-app');
    await button(page, 'Clear search').press('Enter');
    await expect(search).toBeFocused();
    await expect(search).toHaveValue('');
    await search.fill('replay viewer');
    if (mode === 'shortcuts') {
      await button(page, 'Edit shortcuts').click();
      await page.keyboard.press('Escape');
      await expect(search).toHaveValue('replay viewer');
      await expect(button(page, 'Edit shortcuts')).toBeFocused();
    }
    await button(page, 'Clear find an app or task').press('Escape');
    await expect(search).toHaveValue('');
    await expect(search).toBeFocused();
    if (mode === 'groups') {
      await expect(button(page, 'Expand all')).toBeVisible();
      await page.getByRole('button', { name: /^All apps/ }).click();
    }
    await expectCatalog(page);
  }
});

test('Home · card search opens the first result and restores keyboard navigation on return', async ({
  page,
}) => {
  await page.goto(url);
  const search = page.getByRole('searchbox', { name: 'Find an app or task' });
  const results = page.locator('a[data-home-app]');
  for (const mode of ['cards', 'groups', 'shortcuts']) {
    await layout(page, mode);
    await search.fill('osu!track');
    await search.press('ArrowDown');
    await expect(results.first()).toBeFocused();
    await page.keyboard.press('ArrowUp');
    await expect(search).toBeFocused();
    await search.press('Enter');
    await expect(page).toHaveURL(/#chart$/);
    await expect(link(page, 'Back to Toolbox')).toBeVisible();
    await page.goBack();
    await expect(link(page, 'Open Player Progress')).toBeFocused();
    await page.keyboard.press('Enter');
    await link(page, 'Back to Toolbox').click();
    await expect(link(page, 'Open Player Progress')).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(search).toBeFocused();
    await expectCatalog(page);
  }
});

test('Home · a number shortcut returns to a visible link after scrolling', async ({ page }) => {
  await page.goto(url);
  await layout(page, 'shortcuts');
  await page.setViewportSize({ width: 800, height: 500 });
  const shortcut = link(page, 'Open Replay Viewer');
  await page.locator('a[data-home-app]').last().focus();
  await expect(shortcut).not.toBeInViewport();
  await page.keyboard.press('2');
  const back = link(page, 'Back to Toolbox');
  await expect(back).toBeVisible();
  await page.goBack();
  await expect(shortcut).toBeFocused();
  await expect(shortcut).toBeInViewport({ ratio: 1 });
  await page.goForward();
  await back.press('Enter');
  await expect(shortcut).toBeFocused();
  await expect(shortcut).toBeInViewport({ ratio: 1 });
});

test('Home · tasks match across layouts and survive a trip through an app', async ({ page }) => {
  await page.goto(url);
  const search = page.getByRole('searchbox', { name: 'Find an app or task' });
  const signature = link(page, 'Open Stats Signature');
  for (const mode of ['carousel', 'groups', 'cards', 'shortcuts']) {
    await layout(page, mode);
    // One word from the short card and one from the carousel description.
    await search.fill('EMBED markdown');
    await expect(page.locator('[data-home-app]')).toHaveCount(1);
    await signature.click();
    await link(page, 'Back to Toolbox').click();
    await expect(search).toHaveValue('EMBED markdown');
    await expect(signature).toBeVisible();
    await page.keyboard.press('/');
    await expect(search).toBeFocused();
    await page.keyboard.press('Escape');
    await expectCatalog(page);
  }
});

test('Home · Back and Forward restore each launcher search and selection', async ({ page }) => {
  await page.goto(url);
  const query = page.getByRole('searchbox', { name: 'Find an app or task' });
  await query.fill('chart');
  await link(page, 'Open Player Progress').click();
  await link(page, 'Back to Toolbox').click();
  await query.fill('medal');
  await page.goBack();
  await expect(page).toHaveURL(/#chart$/);
  await page.goBack();
  await expect(query).toHaveValue('chart');
  await expect(page.locator('[data-app-preview]')).toHaveAttribute('data-app-preview', 'chart');
  await page.goForward();
  await expect(page).toHaveURL(/#chart$/);
  await page.goForward();
  await expect(query).toHaveValue('medal');
});
