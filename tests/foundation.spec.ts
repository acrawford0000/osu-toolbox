import { expect, test, type Page } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';

const desktop = 'http://127.0.0.1:4420/';
const gallery = 'http://127.0.0.1:4421/';

async function chooseTheme(page: Page, name: string) {
  const trigger = page.getByRole('button', { name: /^Change theme,/ });
  await trigger.click();
  await page.getByRole('dialog').getByRole('button', { name, exact: true }).click();
  await expect(trigger).toHaveAccessibleName('Change theme, ' + name);
  await expect(trigger).toBeFocused();
}

async function ready(page: Page, url: string) {
  await page.goto(url);
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
}

async function checkAccessibility(page: Page) {
  const result = await new AxeBuilder({ page })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21aa', 'wcag22aa'])
    .analyze();
  expect(
    result.violations.map((v) => [v.id, v.nodes.map((n) => [n.target, n.failureSummary])]),
  ).toEqual([]);
}

test('an empty installation needs no account, client, backend or remote assets', async ({
  page,
}) => {
  const external: string[] = [];
  await page.route('**/*', (route) => {
    const url = route.request().url();
    if (!url.startsWith(desktop)) {
      external.push(url);
      return route.abort();
    }
    return route.continue();
  });
  await ready(page, desktop);
  await expect(page.getByRole('link', { name: 'Open Beatmap Auditor' })).toHaveAttribute(
    'href',
    '#beatmap-auditor',
  );
  await expect(page.getByRole('link', { name: 'Open Medal Browser' })).toHaveAttribute(
    'href',
    '#medal-browser',
  );
  await expect(page.getByRole('link', { name: 'Open Score Explorer' })).toBeVisible();
  await expect(page.getByRole('link', { name: 'Open Replay Manager' })).toHaveAttribute(
    'href',
    '#replay-manager',
  );
  await expect(page.getByRole('link', { name: 'Open Collection Manager' })).toHaveAttribute(
    'href',
    '#collection-manager',
  );
  await expect(page.getByRole('link', { name: 'Components' })).toHaveCount(0);
  await page.keyboard.press('Tab');
  await expect(page.getByText('Skip to content')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('main')).toBeFocused();
  const about = page.getByRole('button', { name: 'About' });
  await about.press('Enter');
  await expect(page.getByRole('dialog')).toHaveAccessibleName('osu! Toolbox');
  await page.keyboard.press('Escape');
  await expect(about).toBeFocused();
  expect(external).toEqual([]);
});

test('the shell and the gallery render the same shared button and theme', async ({ page }) => {
  const styles = [];
  for (const url of [desktop, gallery]) {
    await ready(page, url);
    await chooseTheme(page, 'Explorer Dark');
    await page.reload();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    const button = page.getByRole('button', { name: url === desktop ? 'About' : 'Preview dialog' });
    await expect(button).toHaveCSS('height', '36px');
    styles.push(
      await button.evaluate((el) => {
        const style = getComputedStyle(el);
        return [
          style.backgroundColor,
          style.color,
          style.fontFamily,
          style.borderRadius,
          style.padding,
        ];
      }),
    );
    await page.reload();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    await chooseTheme(page, 'System');
    for (const colorScheme of ['light', 'dark'] as const) {
      await page.emulateMedia({ colorScheme });
      await expect(page.locator('html')).toHaveAttribute('data-theme', colorScheme);
    }
  }
  expect(styles[0]).toEqual(styles[1]);
});

test('theme selection still works if storage is unavailable', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(window, 'localStorage', {
      get() {
        throw new Error('storage blocked');
      },
    });
  });
  await ready(page, desktop);
  await chooseTheme(page, 'Explorer Dark');
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await expect(page.getByRole('status')).toContainText('this window');
});

test('shared fields, feedback, no results, reset and modal keyboard behavior', async ({ page }) => {
  await ready(page, gallery);
  await page.getByRole('button', { name: 'Primary' }).click();
  await expect(page.getByRole('status')).toHaveText('Primary selected.');
  const field = page.getByLabel('Display name');
  await field.fill('12345678901234567');
  await expect(field).toHaveAccessibleDescription('Use 16 characters or fewer.');
  await expect(field).toHaveAttribute('aria-invalid', 'true');
  const filter = page.getByRole('searchbox', { name: 'Filter components' });
  await filter.fill('nothing matches');
  await page.getByRole('button', { name: 'Clear filter', exact: true }).click();
  await expect(filter).toBeFocused();
  await expect(page.getByRole('table').getByRole('row')).toHaveCount(6);
  await filter.fill('Forms');
  await page.getByRole('button', { name: 'Clear filter components', exact: true }).click();
  await expect(filter).toBeFocused();
  await expect(filter).toHaveValue('');
  await filter.fill('Forms');
  await expect(page.getByRole('table').getByRole('row')).toHaveCount(2);
  const trigger = page.getByRole('button', { name: 'Preview dialog' });
  await trigger.press('Enter');
  const dialog = page.getByRole('dialog');
  await expect(dialog).toHaveAccessibleName('Reset examples?');
  for (let i = 0; i < 5; i++) {
    await page.keyboard.press('Tab');
    await expect(dialog.locator(':focus')).toHaveCount(1);
  }
  await checkAccessibility(page);
  await page.keyboard.press('Escape');
  await expect(trigger).toBeFocused();
  await expect(filter).toHaveValue('Forms');
  await trigger.click();
  await dialog.getByRole('button', { name: 'Reset examples' }).press('Enter');
  await expect(field).toHaveValue('');
  await expect(filter).toHaveValue('');
  await expect(trigger).toBeFocused();
});

test('navigation, retry and browser back', async ({ page }) => {
  await ready(page, gallery);
  await page.getByRole('link', { name: 'Patterns' }).click();
  await page.getByText('Skip to content').press('Enter');
  await expect(page.getByRole('main')).toBeFocused();
  await expect(page).toHaveURL(gallery + '#patterns');
  await expect(page.getByRole('alert')).toContainText('Couldn’t load');
  await page.getByRole('button', { name: 'Try again' }).click();
  await expect(page.getByText('No items')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Reset example' })).toBeFocused();
  await page.getByRole('link', { name: 'Tokens' }).click();
  await expect(page.getByText('--ring')).toBeVisible();
  await page.goBack();
  await expect(page.getByRole('link', { name: 'Patterns' })).toHaveAttribute(
    'aria-current',
    'page',
  );
});

for (const colorScheme of ['light', 'dark'] as const) {
  for (const [name, url] of Object.entries({
    shell: desktop,
    components: gallery,
    patterns: gallery + '#patterns',
    tokens: gallery + '#tokens',
  })) {
    test(name + ' · ' + colorScheme + ' · accessibility and visual baseline', async ({ page }) => {
      await page.emulateMedia({ colorScheme });
      await ready(page, url);
      if (process.platform === 'win32') {
        await expect(page).toHaveScreenshot(name + '-' + colorScheme + '.png', { fullPage: true });
      }
      await checkAccessibility(page);
      await page.setViewportSize({ width: 375, height: 700 });
      if (name === 'components') {
        const scroller = page.getByRole('region', { name: 'Shared controls' });
        await expect(scroller).toHaveAttribute('tabindex', '0');
        await scroller.press('ArrowRight');
        await expect.poll(() => scroller.evaluate((el) => el.scrollLeft)).toBeGreaterThan(0);
      }
      await checkAccessibility(page);
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
        375,
      );
    });
  }
}
