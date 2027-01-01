import { expect, type Page } from '@playwright/test';

// Each app supplies its own records. The shared sequence checks the keyboard
// contract without assuming matching results or the same supported filters.
export async function checkSearchSession(page: Page, name: string) {
  const search = page.getByRole('searchbox', { name, exact: true });
  const filters = page.getByRole('button', { name: 'Filters', exact: true });
  await filters.focus();
  await page.keyboard.press('/');
  await expect(search).toBeFocused();
  await search.fill('glass');
  await filters.press('Enter');
  const panel = page.getByRole('region', { name: 'Filters', exact: true });
  await panel.getByRole('button', { name: 'Done', exact: true }).press('Escape');
  await expect(filters).toBeFocused();
  await expect(panel).toBeHidden();
  await expect(search).toHaveValue('glass');
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await expect(page.getByRole('searchbox', { name: 'Find an app or task' })).toBeVisible();
  await page.goBack();
  await expect(search).toHaveValue('glass');
  await filters.press('Enter');
  await page.getByRole('button', { name: 'Reset filters', exact: true }).click();
  await expect(search).toHaveValue('');
  await expect(search).toBeFocused();
}
