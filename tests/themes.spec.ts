import { expect, test } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';
import { themeNames } from '../packages/ui/src/theme';

const gallery = 'http://127.0.0.1:4421/';

function luminance(hex: string) {
  const linear = (i: number) => {
    const channel = parseInt(hex.slice(i, i + 2), 16) / 255;
    return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * linear(1) + 0.7152 * linear(3) + 0.0722 * linear(5);
}

test('the theme picker shows every palette and restores focus on Escape', async ({ page }) => {
  await page.goto(gallery);
  const picker = page.getByRole('button', { name: /^Change theme,/ });
  await picker.press('Enter');
  const dialog = page.getByRole('dialog');
  await expect(dialog).toHaveAccessibleName('Choose a theme');
  await expect(dialog.locator('[aria-pressed]')).toHaveCount(Object.keys(themeNames).length);
  await expect(dialog.getByRole('button', { name: 'System' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  if (process.platform === 'win32') await expect(dialog).toHaveScreenshot('picker.png');
  await page.keyboard.press('Escape');
  await expect(picker).toBeFocused();
});

test('Enter and Space select the highlighted theme before closing', async ({ page }) => {
  await page.goto(gallery);
  const picker = page.getByRole('button', { name: /^Change theme,/ });
  for (const [name, key] of [
    ['Catppuccin', 'Enter'],
    ['Paper', 'Space'],
  ] as const) {
    await picker.press('Enter');
    await page.getByRole('dialog').getByRole('button', { name, exact: true }).press(key);
    await expect(picker).toHaveAccessibleName('Change theme, ' + name);
    await expect(picker).toBeFocused();
  }
  await page.reload();
  await expect(picker).toHaveAccessibleName('Change theme, Paper');
});

for (const [id, name] of Object.entries(themeNames)) {
  if (id === 'system') continue;
  test(name + ' persists, has accessible roles and keeps the app readable', async ({ page }) => {
    await page.goto(gallery);
    await page.getByRole('button', { name: /^Change theme,/ }).click();
    await page.getByRole('dialog').getByRole('button', { name, exact: true }).click();
    await expect(page.locator('html')).toHaveAttribute('data-theme', id);
    await page.reload();
    await expect(page.getByRole('button', { name: 'Change theme, ' + name })).toBeVisible();
    await expect(page.locator('html')).toHaveAttribute('data-theme', id);
    await page.getByLabel('Display name').fill('12345678901234567');
    const result = await new AxeBuilder({ page }).withRules(['color-contrast']).analyze();
    expect(
      result.violations.flatMap((item) => item.nodes.map((n) => [n.target, n.failureSummary])),
    ).toEqual([]);

    const pairs: [string, string, number][] = [];
    for (const surface of ['background', 'card', 'sidebar', 'field', 'secondary', 'accent']) {
      for (const text of [
        'foreground',
        'primary',
        'muted-foreground',
        'success',
        'destructive',
        'info',
        'warning',
      ])
        pairs.push([text, surface, 4.5]);
      for (const edge of ['input', 'ring', 'chart-1', 'chart-2', 'chart-3', 'chart-4', 'chart-5'])
        pairs.push([edge, surface, 3]);
    }
    for (const fill of [
      'primary',
      'secondary',
      'accent',
      'card',
      'popover',
      'success',
      'destructive',
      'warning',
      'info',
      'sidebar',
      'sidebar-accent',
      'sidebar-primary',
    ]) {
      pairs.push([fill + '-foreground', fill, 4.5]);
    }
    const colors = await page.evaluate(
      (names) => {
        const style = getComputedStyle(document.documentElement);
        const ctx = document.createElement('canvas').getContext('2d')!;
        return Object.fromEntries(
          names.map((key) => {
            const css = style.getPropertyValue('--' + key).trim();
            if (!CSS.supports('color', css)) throw new Error('Missing or invalid color ' + key);
            ctx.fillStyle = css;
            return [key, ctx.fillStyle];
          }),
        );
      },
      [...new Set(pairs.flatMap(([a, b]) => [a, b]))],
    );
    for (const [a, b, min] of pairs) {
      const first = luminance(colors[a]!);
      const second = luminance(colors[b]!);
      const ratio = (Math.max(first, second) + 0.05) / (Math.min(first, second) + 0.05);
      expect.soft(ratio, name + ' ' + a + ' on ' + b).toBeGreaterThanOrEqual(min);
    }
  });
}

test('unknown stored themes use the system preference', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('osu-toolbox.theme.v1', 'toString'));
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.goto(gallery);
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await expect(page.getByRole('button', { name: 'Change theme, System' })).toBeVisible();
});
