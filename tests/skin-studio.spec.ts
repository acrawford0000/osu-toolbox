import { test, expect, type Page } from '@playwright/test';
const embedded = 'http://127.0.0.1:4420/';
const standalone = 'http://127.0.0.1:4426/';
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const picker = (page: Page, name: string) => page.getByRole('combobox', { name, exact: true });
async function capture(page: Page, view: string) {
  if (!process.env.STUDIO_CAPTURE) return;
  await page.screenshot({ path: process.env.STUDIO_CAPTURE + '/' + view + '.png' });
}
async function setup(page: Page) {
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.setViewportSize({ width: 1600, height: 1000 });
  await page.addInitScript(() => {
    const callbacks: ((e: unknown) => void)[] = [];
    const skin = { name: 'Sky', author: 'Nori', source: 'lazer', id: 'original' };
    const files = {
      'skin.ini': btoa('[General]\nName: Sky\nVersion: latest'),
      'cursor.png':
        'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=',
    };
    let token = 0;
    Object.assign(window, {
      isTauri: true,
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
      __TAURI_INTERNALS__: {
        transformCallback: (cb: (e: unknown) => void) => callbacks.push(cb) - 1,
        unregisterCallback() {},
        async invoke(
          command: string,
          args: { event?: string; handler?: number; name?: string; files?: Record<string, string> },
        ) {
          switch (command) {
            case 'plugin:event|listen':
              if (args.event === 'studio-drop')
                Object.assign(window, {
                  emitDrop: () =>
                    callbacks[args.handler!]!({
                      payload: { token: ++token, names: ['decor.png'] },
                    }),
                });
              return args.handler;
            case 'viewer_installed_skins': {
              const id = localStorage.getItem('id') ?? 'original';
              return {
                skins: [
                  { ...skin, id: 'other', source: 'stable' },
                  ...(id ? [{ ...skin, id }] : []),
                ],
                unavailable: 0,
              };
            }
            case 'viewer_search':
              return { rows: [], next: null, unavailable: false };
            case 'viewer_attempts':
            case 'score_sources':
            case 'music_collections':
              return [];
            case 'studio_import':
            case 'viewer_installed_skin':
              return files;
            case 'studio_drop':
              return { 'decor.png': files['cursor.png'] };
            case 'studio_export':
              localStorage.setItem('exported', JSON.stringify(args.files));
              return true;
            default:
              return null;
          }
        },
      },
    });
  });
}
async function create(page: Page, client: string, name: string) {
  await button(page, 'New skin').click();
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('Game client').selectOption(client);
  await dialog.getByLabel('Skin name').fill(name);
  await button(page, 'Create skin').click();
  await expect(page.getByRole('heading', { name, exact: true })).toBeVisible();
  await expect(page.getByText(/Working copy saved/)).toBeVisible();
}
for (const [host, url] of Object.entries({ toolbox: embedded, standalone })) {
  test(host + ' edits, recovers and compares skins at the same ratio', async ({ page }) => {
    const errors: string[] = [];
    page.on('pageerror', (e) => errors.push(e.message));
    await setup(page);
    await page.goto(url);
    if (host === 'toolbox') await page.getByRole('link', { name: 'Open Skin Studio' }).click();
    await create(page, 'lazer', 'Afterglow');
    await expect(page.getByLabel('X', { exact: true })).toBeVisible();
    const x = page.getByLabel('X', { exact: true });
    await x.fill('64');
    await x.press('Enter');
    await x.blur();
    await expect(x).toHaveValue('64');
    await button(page, 'Save checkpoint').click();
    await expect(page.getByText(/Preview checkpoint saved/)).toBeVisible();
    await page.mouse.move(0, 0);
    await capture(page, host + '-A');
    await button(page, 'Preview').click();
    await expect(x).toHaveCount(0);
    await capture(page, host + '-B');
    await picker(page, 'Aspect ratio').selectOption('4:3');
    const canvas = page.locator('canvas[aria-label="Gameplay preview"]');
    await expect
      .poll(async () => {
        const box = await canvas.boundingBox();
        return box!.width / box!.height;
      })
      .toBeCloseTo(4 / 3, 2);
    await button(page, 'Edit').click();
    await page.evaluate(() => Reflect.get(window, 'emitDrop')());
    await button(page, 'Add images to HUD').click();
    await expect(page.getByText(/decor.png/).first()).toBeVisible();
    await button(page, 'skin.ini').click();
    await page.goBack();
    await expect(canvas).toBeVisible();
    await button(page, 'skin.ini').click();
    const ini = page.getByLabel('skin.ini source');
    await ini.fill('[General]\nName: Afterglow\nAuthor: Nori');
    await expect(page.getByText(/Working copy saved/)).toBeVisible();
    if (host === 'toolbox') {
      await page.getByRole('link', { name: 'Back to Toolbox' }).click();
      await page.getByRole('link', { name: 'Open Skin Studio' }).click();
      await expect(ini).toHaveValue(/Nori/);
    }
    await page.reload();
    await button(page, 'skin.ini').click();
    await expect(ini).toHaveValue(/Nori/);
    await button(page, 'Switch skin').click();
    await create(page, 'stable', 'Sunset');
    await picker(page, 'Scene').selectOption('song-select');
    await button(page, 'Open song').click();
    await button(page, 'Mods').click();
    await button(page, 'Close menu').click();
    await picker(page, 'Scene').selectOption('hud');
    await expect(page.getByText(/Stable fixes/)).toBeVisible();
    await button(page, 'Switch skin').click();
    await button(page, 'Use as donor').nth(1).click();
    await expect(button(page, 'Copy 1 to draft')).toBeVisible();
    await button(page, 'Copy 1 to draft').click();
    await button(page, 'Workspace').click();
    await button(page, 'Compare').click();
    await expect(page.locator('canvas[aria-label="Reference preview"]')).toBeVisible();
    await capture(page, host + '-C');
    await button(page, 'Split wipe').click();
    const split = page.getByRole('slider', { name: 'Comparison split' });
    await split.press('ArrowRight');
    await expect(split).toHaveValue('0.505');
    await button(page, 'Export skin').click();
    await button(page, 'Save .osk').click();
    await expect
      .poll(() => page.evaluate(() => localStorage.getItem('exported')))
      .toContain('decor.png');
    expect(errors).toEqual([]);
  });
}
test('Viewer edits the right client, and favorites survive removal, movement and a restart', async ({
  page,
}) => {
  await setup(page);
  await page.goto(embedded + '#replay-viewer');
  await button(page, 'Skins').click();
  const row = page.getByRole('button', { name: /^Sky.*Nori.*osu!lazer/ });
  await row.click({ button: 'right' });
  await capture(page, 'viewer-edit');
  await button(page, 'Edit in Skin Studio').click();
  await expect(page.getByText(/osu!lazer.*Working copy saved/)).toBeVisible();
  await button(page, 'Favorite skin').click();
  await button(page, 'Element library').click();
  await button(page, 'Favorite element').click();
  await page.evaluate(() => localStorage.setItem('id', ''));
  await button(page, 'Favorites').click();
  await expect(page.getByText(/Source unavailable/)).toHaveCount(2);
  await page.reload();
  await page.evaluate(() => localStorage.setItem('id', 'new-location'));
  await button(page, 'Favorites').click();
  await expect(page.getByText(/osu!lazer · Installed/)).toHaveCount(2);
  await expect(page.getByText('cursor.png', { exact: true })).toBeVisible();
  await expect(page.getByText(/Source unavailable/)).toHaveCount(0);
});

test('a stale library list resumes the newest revision, then protects both editors', async ({
  page,
  context,
}) => {
  await page.goto(standalone);
  await create(page, 'lazer', 'Two windows');
  const second = await context.newPage();
  await second.goto(standalone);
  await button(second, 'Switch skin').click();
  await expect(button(second, 'Resume')).toBeVisible();
  async function coordinate(tab: Page, value: string) {
    const x = tab.getByRole('spinbutton', { name: 'X', exact: true });
    await x.fill(value);
    await x.blur();
    await expect(x).toHaveValue(value);
  }
  await coordinate(page, '213');
  await expect(page.getByText(/Working copy saved/)).toBeVisible();
  await button(second, 'Resume').click();
  await expect(second.getByRole('spinbutton', { name: 'X', exact: true })).toHaveValue('213');
  await coordinate(second, '341');
  await expect(second.getByText(/Working copy saved/)).toBeVisible();
  await coordinate(page, '291');
  await expect(page.getByText(/changed in another window/)).toBeVisible();
  await picker(page, 'Manage skin').selectOption('copy');
  await button(page, 'Duplicate').click();
  await expect(page.getByText(/Working copy saved/)).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Two windows copy' })).toBeVisible();
  await button(page, 'Switch skin').click();
  await expect(button(page, 'Resume')).toHaveCount(2);
});
test('lazer layer anchors support dragging, starring, and copying from a saved donor', async ({
  page,
}) => {
  await page.goto(standalone);
  await create(page, 'lazer', 'North');
  const anchor = page.getByRole('button', { name: 'Position Score Counter' }).first();
  const box = await anchor.boundingBox();
  if (!box) throw Error('Missing anchor');
  const x = page.getByRole('spinbutton', { name: 'X', exact: true });
  const before = Number(await x.inputValue());
  await page.mouse.move(box.x + 10, box.y + 10);
  await page.mouse.down();
  await page.mouse.move(box.x - 45, box.y + 60, { steps: 6 });
  await page.mouse.up();
  await expect.poll(async () => Number(await x.inputValue())).toBeLessThan(before);
  await button(page, 'Favorite HUD layer').click();
  await button(page, 'Switch skin').click();
  await create(page, 'lazer', 'South');
  await button(page, 'Favorites').click();
  await button(page, 'Use as donor').click();
  await expect(button(page, 'Copy HUD layer')).toBeVisible();
  await button(page, 'Compare on map').click();
  await button(page, 'Donor assets').click();
  await button(page, 'Copy HUD layer').click();
  await expect(page.getByText(/and its linked artwork/)).toBeVisible();
  await button(page, 'Undo').click();
  await button(page, 'Workspace').click();
  await button(page, 'Edit').click();
  await expect(x).toHaveValue(String(before));
});
test('manage, rename and deliberately replace a draft, restore prior version and preview each mode', async ({
  page,
}) => {
  await page.goto(standalone);
  await create(page, 'stable', 'First');
  await picker(page, 'Manage skin').selectOption('rename');
  await page.getByLabel('Skin name', { exact: true }).fill('Renamed');
  await button(page, 'Rename').click();
  await expect(page.getByRole('heading', { name: 'Renamed' })).toBeVisible();
  await picker(page, 'Manage skin').selectOption('copy');
  await button(page, 'Duplicate').click();
  await expect(page.getByRole('heading', { name: 'Renamed copy' })).toBeVisible();
  for (const mode of ['1', '2', '3']) {
    await picker(page, 'Preview mode').selectOption(mode);
    await expect(picker(page, 'Preview mode')).toHaveValue(mode);
    await button(page, 'Save checkpoint').click();
  }
  const hit = page.getByRole('spinbutton', { name: 'HitPosition' });
  await hit.fill('410');
  await hit.blur();
  await picker(page, 'Manage skin').selectOption('overwrite');
  await button(page, 'Confirm overwrite').click();
  await button(page, 'skin.ini').click();
  await expect(page.getByLabel('skin.ini source')).toHaveValue(/HitPosition: 410/);
  await button(page, 'Switch skin').click();
  await button(page, 'Restore previous revision').first().click();
  await button(page, 'skin.ini').click();
  await expect(page.getByLabel('skin.ini source')).not.toHaveValue(/HitPosition/);
});

test('favorite follows the original widget, including after moving a duplicate above it', async ({
  page,
}) => {
  await page.goto(standalone);
  await create(page, 'lazer', 'Layers');
  const x = page.getByRole('spinbutton', { name: 'X', exact: true });
  await x.fill('-123');
  await x.blur();
  await button(page, 'Favorite HUD layer').click();
  await button(page, 'duplicate layer').click();
  const counters = page.getByRole('button', { name: /^Score Counter/ });
  await counters.nth(1).click();
  await x.fill('-456');
  await x.blur();
  await button(page, 'up layer').click();
  await expect(x).toHaveValue('-456');
  await expect(button(page, 'Favorite HUD layer')).toBeVisible();
  await expect(page.getByText(/Working copy saved/)).toBeVisible();
  await page.reload();
  await counters.first().click();
  await expect(x).toHaveValue('-456');
  await expect(button(page, 'Favorite HUD layer')).toBeVisible();
  await counters.nth(1).click();
  await expect(x).toHaveValue('-123');
  await expect(button(page, 'Unfavorite HUD layer')).toBeVisible();
  await button(page, 'Favorites').click();
  await button(page, 'Open').click();
  await button(page, 'Edit on map').click();
  await expect(x).toHaveValue('-123');
});
