import { expect, test, type Page } from '@playwright/test';

const standalone = process.env.STUDIO_SAVE_URL ?? 'http://127.0.0.1:4426/';
const toolbox = process.env.STUDIO_SAVE_TOOLBOX_URL ?? 'http://127.0.0.1:4420/';
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const source = (page: Page) => page.getByLabel('skin.ini source');
async function create(page: Page, name: string) {
  await button(page, 'New skin').click();
  await page.getByRole('dialog').getByLabel('Game client').selectOption('stable');
  await page.getByLabel('Skin name', { exact: true }).fill(name);
  await button(page, 'Create skin').click();
  await expect(page.getByRole('heading', { name, exact: true })).toBeVisible();
}

async function edit(page: Page, author: string) {
  await source(page).fill('[General]\nName: Skylight\nAuthor: ' + author);
  await expect(page.getByText(/Working copy saved for recovery/)).toBeVisible();
}

async function restoreSkylight(page: Page) {
  await button(page, 'Switch skin').click();
  await button(page, 'Restore saved edits').click();
  await button(page, 'Restore saved version').click();
  // The sidebar remains clickable while IndexedDB restores the draft.
  // Activation returns to the workspace before the editor can be reopened.
  await expect(page.getByRole('heading', { name: 'Skylight', exact: true })).toBeVisible();
  await button(page, 'skin.ini').click();
}

async function mockDesktop(page: Page) {
  await page.addInitScript(() => {
    Object.assign(window, {
      isTauri: true,
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        unregisterCallback() {},
        async invoke(command: string, args: { files: Record<string, string> }) {
          switch (command) {
            case 'plugin:event|listen':
              return 1;
            case 'viewer_installed_skins':
              return { skins: [], unavailable: 0 };
            case 'score_sources':
            case 'studio_catalog':
            case 'music_collections':
            case 'viewer_attempts':
              return [];
            case 'studio_export':
              localStorage.setItem('exported', atob(args.files['skin.ini']!));
              return true;
            default:
              return null;
          }
        },
      },
    });
  });
}

for (const [host, url] of Object.entries({ standalone, toolbox })) {
  test(host + ' keeps saved edits independent of recovery and .osk export', async ({ page }) => {
    await mockDesktop(page);
    await page.goto(url);
    if (host === 'toolbox') await page.getByRole('link', { name: 'Open Skin Studio' }).click();
    await create(page, 'Skylight');
    await button(page, 'skin.ini').click();
    await edit(page, 'Original');
    await source(page).press('Control+s');
    await button(page, 'Save in Studio').click();
    await expect(page.getByText('Saved “Skylight” in Skin Studio.')).toBeVisible();
    expect(await page.evaluate(() => localStorage.getItem('exported'))).toBeNull();

    await edit(page, 'Intermediate');
    await expect(page.getByText('Saved “Skylight” in Skin Studio.')).toHaveCount(0);
    await edit(page, 'Portable');
    await button(page, 'Save edits').click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toHaveAccessibleName('Overwrite saved edits?');
    await expect(dialog).toContainText('Overwrite “Skylight” saved on');
    await button(page, 'Cancel').click();
    await button(page, 'Export skin').click();
    await button(page, 'Export .osk').click();
    await expect(page.getByText('Skin archive exported.')).toBeVisible();
    expect(await page.evaluate(() => localStorage.getItem('exported'))).toContain('Portable');

    await page.reload();
    await button(page, 'skin.ini').click();
    await expect(source(page)).toHaveValue(/Portable/);
    await restoreSkylight(page);
    await expect(source(page)).toHaveValue(/Original/);
    await edit(page, 'New save');
    await button(page, 'Save edits').click();
    await button(page, 'Confirm overwrite').click();
    await expect(page.getByText('Saved “Skylight” in Skin Studio.')).toBeVisible();
    await edit(page, 'Unfinished');
    await restoreSkylight(page);
    await expect(source(page)).toHaveValue(/New save/);
    expect(await page.evaluate(() => localStorage.getItem('exported'))).toContain('Portable');
  });
}

test('a failed or stale working-copy overwrite preserves the source and undo history', async ({
  page,
  context,
}) => {
  await page.goto(standalone);
  await create(page, 'Destination');
  const other = await context.newPage();
  await other.goto(standalone);
  await button(other, 'skin.ini').click();
  await button(page, 'Switch skin').click();
  await create(page, 'Skylight');
  await button(page, 'skin.ini').click();
  await edit(page, 'Keep these changes');
  await page.getByLabel('Manage skin').selectOption('overwrite');
  await page.evaluate(() => {
    const put = IDBObjectStore.prototype.put;
    IDBObjectStore.prototype.put = function (value: unknown, key?: IDBValidKey) {
      const request = put.call(this, value, key);
      if (this.name === 'drafts') {
        IDBObjectStore.prototype.put = put;
        this.transaction.abort();
      }
      return request;
    };
  });
  await button(page, 'Confirm overwrite').click();
  await expect(page.getByRole('dialog')).toContainText(/interrupted|abort/i);
  await edit(other, 'Other window');
  await button(page, 'Confirm overwrite').click();
  await expect(page.getByRole('dialog')).toContainText(/changed in another window/);
  await button(page, 'Cancel').click();
  await expect(source(page)).toHaveValue(/Keep these changes/);
  await expect(button(page, 'Undo')).toBeEnabled();
  await button(page, 'Undo').click();
  await expect(source(page)).not.toHaveValue(/Keep these changes/);
});
