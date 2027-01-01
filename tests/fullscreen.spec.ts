import { expect, test, type Page } from '@playwright/test';
import { recording } from './replay-recording';

const fullscreen = (page: Page) => page.locator('html[data-window-fullscreen]');
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });

const toolbox = 'http://127.0.0.1:4420/';
for (const [app, route] of [
  ['Toolbox', ''],
  ['Replay Viewer', '#replay-viewer'],
  ['Skin Studio', '#skin-studio'],
] as const) {
  test(app + ' browser fullscreen follows the document and restores on exit', async ({ page }) => {
    await page.goto(toolbox + route);
    await expect(page.getByRole('main')).toBeVisible();
    await page.keyboard.press('Alt+Enter');
    await expect(fullscreen(page)).toHaveCount(1);
    expect(await page.evaluate(() => document.fullscreenElement === document.documentElement)).toBe(
      true,
    );
    await page.keyboard.press('F11');
    await expect(fullscreen(page)).toHaveCount(0);
    await page.keyboard.press('F11');
    await expect(fullscreen(page)).toHaveCount(1);
    // Browser UI and OS shortcuts can leave fullscreen without a page keydown.
    await page.evaluate(() => document.exitFullscreen());
    await expect(fullscreen(page)).toHaveCount(0);
    await page.keyboard.press('Alt+Enter');
    await expect(fullscreen(page)).toHaveCount(1);
    await page.keyboard.press('Escape');
    await expect(fullscreen(page)).toHaveCount(0);
    await expect(page.getByRole('main')).toBeVisible();
  });
}

async function openReplay(page: Page) {
  await page.context().addInitScript((play) => {
    let active = false;
    const actions: unknown[] = [];
    Object.assign(window, {
      isTauri: true,
      fullscreenActions: actions,
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        unregisterCallback() {},
        async invoke(
          command: string,
          args: { action?: string; id?: string; session?: string } = {},
        ) {
          switch (command) {
            case 'window_fullscreen':
              if (args.action !== 'read') actions.push(args);
              if (args.action === 'toggle') active = !active;
              if (args.action === 'exit') active = false;
              return active;
            case 'open_preview_window':
              window.open('#preview-' + args.id + '-' + args.session, '_blank');
              return;
            case 'viewer_open':
              return play;
            case 'viewer_search':
              return { rows: [], next: null, unavailable: false };
            case 'viewer_difficulty':
              return Array.from({ length: 600 }, (_, i) =>
                i < 25 || i > 570
                  ? 0
                  : Math.sin(i * 0.025) ** 2 * (0.65 + 0.35 * Math.cos(i * 0.4)),
              );
            case 'viewer_media':
              return new ArrayBuffer(0);
            case 'viewer_installed_skins':
              return { skins: [], unavailable: 0 };
            case 'music_collections':
              return [];
            default:
              return null;
          }
        },
      },
    });
  }, recording());
  await page.goto(toolbox + '#replay-viewer');
  await button(page, 'Open replay').click();
}

test('solo difficulty keeps the seek range and marker actions', async ({ page }) => {
  await openReplay(page);
  const position = page.getByRole('slider', { name: 'Replay position' });
  await expect(position).toHaveAccessibleDescription('Relative difficulty over time');
  await position.fill('25000');
  await expect(position).toHaveValue('25000');
  await button(page, 'Collapse timeline').click();
  await expect(position).toHaveValue('25000');
  await button(page, 'Expand timeline').click();
  await expect(position).toHaveAccessibleDescription('Relative difficulty over time');
  const timeline = page.getByRole('region', { name: 'Replay timeline' });
  await timeline
    .getByRole('button', { name: /^Estimated miss/ })
    .first()
    .click();
  await expect(position).toHaveValue('38250');
  if (process.env.REPLAY_CAPTURE)
    await page.screenshot({ path: process.env.REPLAY_CAPTURE + '/difficulty.png' });
  await button(page, 'Compare').click();
  await expect(position).not.toHaveAccessibleDescription('Relative difficulty over time');
});

test('solo expand owns only the native fullscreen it entered', async ({ page }) => {
  await openReplay(page);
  await button(page, 'Full screen').click();
  await expect(fullscreen(page)).toHaveCount(1);
  await expect(button(page, 'Exit full screen')).toBeVisible();
  const options = button(page, 'Viewer options');
  await expect(options.locator('xpath=ancestor::*[@inert][1]')).toHaveCount(1);
  await expect(page.getByRole('complementary', { name: 'Replay inspector' })).toHaveCount(0);
  expect(await page.evaluate(() => document.fullscreenElement)).toBeNull();
  await button(page, 'Exit full screen').click();
  await expect(fullscreen(page)).toHaveCount(0);
  await expect(button(page, 'Full screen')).toBeFocused();
  await button(page, 'Full screen').click();
  await expect(fullscreen(page)).toHaveCount(1);
  await page.keyboard.press('F11');
  await expect(button(page, 'Full screen')).toBeVisible();
  await expect(fullscreen(page)).toHaveCount(0);
  expect(await page.evaluate(() => Reflect.get(window, 'fullscreenActions'))).toEqual([
    { action: 'toggle' },
    { action: 'exit' },
    { action: 'toggle' },
    { action: 'toggle' },
  ]);
});

test('solo fullscreen remembers its controls separately from the main rail', async ({ page }) => {
  await openReplay(page);
  const rail = page.getByRole('region', { name: 'Replay timeline' });
  const position = rail.getByRole('slider', { name: 'Replay position' });
  await button(page, 'Full screen').click();
  await expect(rail).toHaveCount(0);
  await page.keyboard.press('Escape');
  await button(page, 'Collapse timeline').click();
  await button(page, 'Viewer options').click();
  await page.getByRole('checkbox', { name: 'Show timeline in fullscreen' }).check();
  await page.keyboard.press('Escape');
  await page.reload();
  await button(page, 'Open replay').click();
  await expect(button(page, 'Expand timeline')).toBeVisible();
  await button(page, 'Full screen').click();
  await expect(position).toHaveAccessibleDescription('Relative difficulty over time');
  await expect(button(page, 'Set A')).toHaveCount(0);
  await expect(button(page, 'Expand timeline')).toHaveCount(0);
  await button(page, 'Play').click();
  await button(page, 'Pause').click();
  await position.fill('25000');
  await rail.getByRole('slider', { name: 'Replay volume' }).fill('0.45');
  await rail.getByLabel('Playback speed').selectOption('1.5');
  await expect(rail).toContainText('/ 03:00');
  if (process.env.REPLAY_CAPTURE)
    await page.screenshot({ path: process.env.REPLAY_CAPTURE + '/full-controls.png' });
  await page.keyboard.press('Escape');
  await expect(fullscreen(page)).toHaveCount(0);
  await expect(button(page, 'Expand timeline')).toBeVisible();
  await expect(rail.getByLabel('Playback speed')).toHaveValue('1.5');
  await expect(rail.getByRole('slider', { name: 'Replay volume' })).toHaveValue('0.45');
  await expect(position).toHaveValue('25000');
  await button(page, 'Full screen').click();
  await expect(fullscreen(page)).toHaveCount(1);
  await page.evaluate(() => {
    location.hash = '';
  });
  await expect(fullscreen(page)).toHaveCount(0);
  await page.evaluate(() => {
    location.hash = 'replay-viewer';
  });
  await expect(button(page, 'Full screen')).toBeVisible();
  await expect(position).toHaveValue('25000');
});

test('native shortcuts stay with the focused replay or popout and preserve playback', async ({
  page,
}) => {
  await openReplay(page);
  const position = page.getByRole('slider', { name: 'Replay position' });
  await position.fill('25000');
  await page.keyboard.press('Alt+Enter');
  await expect(fullscreen(page)).toHaveCount(1);
  await button(page, 'Full screen').click();
  await expect(button(page, 'Exit full screen')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(button(page, 'Full screen')).toBeVisible();
  await expect(fullscreen(page)).toHaveCount(1);
  await page.keyboard.press('F11');
  await expect(fullscreen(page)).toHaveCount(0);
  await expect(position).toHaveValue('25000');

  await button(page, 'Linked windows (0)').click();
  const popup = page.waitForEvent('popup');
  await button(page, 'Pop out replay').click();
  const child = await popup;
  await expect(button(child, 'Window skin')).toBeVisible();
  await child.keyboard.press('Shift+F11');
  await child.keyboard.press('Control+Alt+Enter');
  await child.keyboard.down('F11');
  await child.keyboard.down('F11');
  await child.keyboard.up('F11');
  await expect(fullscreen(child)).toHaveCount(1);
  await expect(fullscreen(page)).toHaveCount(0);
  expect(await child.evaluate(() => document.fullscreenElement)).toBeNull();
  await child.keyboard.press('Escape');
  await expect(fullscreen(child)).toHaveCount(0);
  expect(await child.evaluate(() => Reflect.get(window, 'fullscreenActions'))).toEqual([
    { action: 'toggle' },
    { action: 'exit' },
  ]);
  await expect(button(child, 'Window skin')).toBeVisible();
});

test('fullscreen grid keeps game views and inputs while hiding the toolbar and transport', async ({
  page,
}) => {
  await page.addInitScript(() => localStorage.setItem('replay.fullscreenTimeline', 'true'));
  await openReplay(page);
  await button(page, 'Linked windows').click();
  const popup = page.waitForEvent('popup');
  await button(page, 'Open replay grid').click();
  const grid = await popup;
  const options = button(grid, 'Grid options');
  const transport = button(grid, 'Play');
  const inputs = grid.getByRole('complementary', { name: 'Grid inputs' });
  await expect(options).toBeVisible();
  await expect(transport).toBeVisible();
  await expect(inputs).toContainText('Nori');
  await options.press('Alt+Enter');
  await expect(fullscreen(grid)).toHaveCount(1);
  await expect(fullscreen(page)).toHaveCount(0);
  await expect(options).toBeHidden();
  await expect(transport).toBeHidden();
  await expect(grid.getByRole('group', { name: 'Game views' })).toBeVisible();
  await expect(inputs).toBeVisible();
  await grid.keyboard.press('F11');
  await expect(options).toBeVisible();
  await expect(transport).toBeVisible();
  await expect(inputs).toContainText('Nori');
});
