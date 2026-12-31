import { expect, test, type Page } from '@playwright/test';

const toolbox = 'http://127.0.0.1:4420/';
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const picker = (page: Page) => button(page, 'Lazer working copy');
const favorite = (page: Page) => page.getByRole('button', { name: /^Add .*Orbit.* to skin$/ });
const added = (page: Page) => page.getByText(/^Added .*Orbit.* to the global HUD/);

async function create(page: Page, client: 'stable' | 'lazer', name: string) {
  await button(page, 'New skin').click();
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('Game client').selectOption(client);
  await dialog.getByLabel('Skin name').fill(name);
  await button(page, 'Create skin').click();
  await expect(page.getByRole('heading', { name, exact: true })).toBeVisible();
  await expect(page.getByText(/Working copy saved/)).toBeVisible();
}

async function handoff(page: Page, favorite: boolean) {
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.locator('[data-home-app="pp-counter"]').click();
  await button(page, favorite ? 'Save to Studio Favorites' : 'Add to Skin Studio').click();
  await expect(page).toHaveURL(toolbox + '#skin-studio');
}

test('a counter favorite survives restart without a skin and can create a reusable HUD', async ({
  page,
}) => {
  await page.goto(toolbox + '#pp-counter');
  await button(page, 'Save to Studio Favorites').click();
  await expect(favorite(page)).toBeVisible();
  expect(await page.evaluate(() => localStorage.getItem('studio.active'))).toBeNull();
  await page.reload();
  await button(page, 'Favorites').click();
  await favorite(page).click();
  await expect(picker(page)).toContainText('New lazer skin');
  await page.getByLabel('Skin name', { exact: true }).fill('Snowfall');
  await button(page, 'Add to skin').click();
  await expect(added(page)).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Snowfall' })).toBeVisible();
  await button(page, 'Favorites').click();
  await page.getByRole('button', { name: /^Unfavorite .*Orbit/ }).click();
  await expect(favorite(page)).toHaveCount(0);
  await page.reload();
  await button(page, 'Favorites').click();
  await expect(favorite(page)).toHaveCount(0);
  await button(page, 'Workspace').click();
  await expect(page.getByRole('button', { name: /^Orbit PP/ })).toBeVisible();
});

test('choose a different lazer copy, undo the whole group, and reuse it on the active skin', async ({
  page,
}) => {
  await page.goto(toolbox + '#skin-studio');
  await create(page, 'lazer', 'Dusk');
  await button(page, 'Switch skin').click();
  await create(page, 'lazer', 'Dawn');
  await button(page, 'Switch skin').click();
  await create(page, 'stable', 'Fixed');
  await handoff(page, false);
  await picker(page).click();
  await expect(page.getByRole('button', { name: /^Fixed/ })).toHaveCount(0);
  await page.getByRole('button', { name: /^Dusk/ }).click();
  await button(page, 'Cancel').click();
  await expect(page.getByRole('heading', { name: 'Fixed', exact: true })).toBeVisible();

  await handoff(page, false);
  await picker(page).click();
  await page.getByRole('button', { name: /^Dusk/ }).click();
  await button(page, 'Add to skin').click();
  await expect(added(page)).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Dusk', exact: true })).toBeVisible();
  const pp = page.getByRole('button', { name: /^Orbit PP/ });
  await expect(pp).toHaveCount(1);
  await button(page, 'Undo').click();
  await expect(pp).toHaveCount(0);
  await expect(page.getByText(/Working copy saved/)).toBeVisible();
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Dusk', exact: true })).toBeVisible();
  await expect(pp).toHaveCount(0);
  await handoff(page, true);
  await favorite(page).click();
  await expect(picker(page)).toContainText('Dusk');
  await picker(page).click();
  await page.getByRole('button', { name: /^Dawn/ }).click();
  await button(page, 'Add to skin').click();
  await expect(added(page)).toBeVisible();
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Dawn', exact: true })).toBeVisible();
  await expect(pp).toHaveCount(1);
});

test('a stale selection cannot silently add a counter over another window’s changes', async ({
  page,
  context,
}) => {
  await page.goto(toolbox + '#skin-studio');
  await create(page, 'lazer', 'Lunar');
  await handoff(page, false);
  await expect(picker(page)).toContainText('Lunar');
  const other = await context.newPage();
  await other.goto(toolbox + '#skin-studio');
  await button(other, 'Add Player Info').click();
  await expect(other.getByText(/Working copy saved/)).toBeVisible();

  await button(page, 'Add to skin').click();
  await expect(page.getByRole('dialog')).toContainText('changed in another window');
  await button(page, 'Cancel').click();
  await page.reload();
  await expect(page.getByRole('button', { name: /^Player Info/ })).toBeVisible();
  await expect(page.getByRole('button', { name: /^Orbit PP/ })).toHaveCount(0);
});
