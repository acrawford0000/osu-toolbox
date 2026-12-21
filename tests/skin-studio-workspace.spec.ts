import { expect, test, type Page } from '@playwright/test';

const standalone = process.env.STUDIO_WORKSPACE_TEST_URL ?? 'http://127.0.0.1:4426/';
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const picker = (page: Page, name: string) => page.getByRole('combobox', { name, exact: true });

test('editing lazer song select uses the same layer in preview and keeps properties collapsed on single click', async ({
  page,
}) => {
  await page.addInitScript(() => {
    const files = {
      'skin.ini': btoa('[General]\nName: Studio Test'),
      'skininfo.json': btoa(
        '{"Name":"Studio Test","InstantiationInfo":"osu.Game.Skinning.LegacySkin, osu.Game"}',
      ),
      'SongSelect.json': btoa(
        JSON.stringify({
          Version: 1,
          DrawableInfo: {
            global: [
              {
                Type: 'osu.Game.Skinning.Components.TextElement, osu.Game',
                Position: { X: 310, Y: 228 },
                Scale: { X: 1, Y: 1 },
                Settings: { text: 'Song label', font: 3, text_weight: 400, text_colour: '#22aadd' },
              },
            ],
          },
        }),
      ),
    };
    Object.assign(window, {
      isTauri: true,
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
      __TAURI_INTERNALS__: {
        transformCallback() {
          return 1;
        },
        unregisterCallback() {},
        async invoke(command: string) {
          switch (command) {
            case 'plugin:event|listen':
              return 1;
            case 'viewer_installed_skins':
              return { skins: [], unavailable: 0 };
            case 'studio_catalog':
            case 'viewer_attempts':
            case 'score_sources':
            case 'music_collections':
              return [];
            case 'studio_import':
              return files;
            default:
              return null;
          }
        },
      },
    });
  });
  await page.goto(standalone);
  await button(page, 'Import .osk').click();
  await expect(page.getByRole('heading', { name: 'Studio Test', exact: true })).toBeVisible();
  await picker(page, 'Scene').selectOption('song-select');
  await button(page, 'Collapse properties').click();
  const layer = button(page, 'Position Text Element');
  await layer.click();
  await expect(layer).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByRole('spinbutton', { name: 'X', exact: true })).toHaveCount(0);
  await layer.dblclick();
  await expect(page.getByRole('spinbutton', { name: 'X', exact: true })).toHaveValue('310');
  await picker(page, 'Font').selectOption('0');
  await expect(picker(page, 'Font weight')).toHaveValue('700');
  await button(page, 'Resize Text Element').press('Shift+ArrowRight');
  const scale = page.getByRole('spinbutton', { name: 'Scale', exact: true });
  await expect.poll(async () => Number(await scale.inputValue())).toBeGreaterThan(1);
  await picker(page, 'Aspect ratio').selectOption('4:3');
  const canvas = page.locator('canvas[aria-label="Song select preview"]');
  await expect(canvas).toBeVisible();
  await expect
    .poll(async () => {
      const box = await canvas.boundingBox();
      return box ? Math.abs(box.width - (box.height * 4) / 3) : Infinity;
    })
    .toBeLessThanOrEqual(1);
  await button(page, 'Preview').click();
  await expect(layer).toHaveCount(0);
  await expect(canvas).toBeVisible();

  await picker(page, 'Scene').selectOption('results');
  const result = page.locator('canvas[aria-label="Results preview"]');
  await expect(result).toBeVisible();
  const pixels = () => result.evaluate((el: HTMLCanvasElement) => el.toDataURL());
  const first = await pixels();
  await picker(page, 'Result grade').selectOption('SH');
  await expect.poll(pixels).not.toBe(first);
});
