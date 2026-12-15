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
      if (host === 'toolbox') await expect(button(page, 'Play audio')).toHaveCount(0);
      else await expect(idle).toBeVisible();
      expect(await page.evaluate(() => localStorage.getItem('osu-toolbox.volume.v1'))).toBe('0.49');
    },
  );
}
