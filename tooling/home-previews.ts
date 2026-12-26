import type { Page } from '@playwright/test';
import { mkdtempSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { themeNames } from '../packages/ui/src/theme.ts';
import { workDir } from './work-files.mjs';

// Run only against an isolated Playwright page populated by a fictional fixture.
// Review the staged images before copying them into Toolbox's public assets.
export async function captureHomePreviews(page: Page, app: string) {
  const url = new URL(page.url());
  if (
    !/^https?:$/.test(url.protocol) ||
    !['127.0.0.1', 'localhost'].includes(url.hostname) ||
    !/^[a-z][a-z0-9-]*$/.test(app)
  )
    throw Error('Expected a local preview and an app ID.');
  const folder = mkdtempSync(join(workDir('screenshots'), app + '-home-'));
  const size = page.viewportSize();
  const original = await page.evaluate(() => {
    const { theme, scheme } = document.documentElement.dataset;
    return { theme, scheme };
  });
  const cdp = await page.context().newCDPSession(page);
  try {
    await page.setViewportSize({ width: 1440, height: 900 });
    for (const theme of Object.keys(themeNames)) {
      if (theme === 'system') continue;
      await page.evaluate(async (id) => {
        const root = document.documentElement;
        root.dataset.theme = id;
        root.dataset.scheme = id === 'light' || id === 'paper' ? 'light' : 'dark';
        await document.fonts.ready;
        await new Promise<void>((done) =>
          requestAnimationFrame(() => requestAnimationFrame(() => done())),
        );
      }, theme);
      await page.waitForTimeout(250);
      const { data } = await cdp.send('Page.captureScreenshot', { format: 'webp', quality: 84 });
      writeFileSync(join(folder, app + '-' + theme + '.webp'), Buffer.from(data, 'base64'), {
        flag: 'wx',
      });
    }
    return folder;
  } finally {
    await cdp.detach();
    await page.evaluate(({ theme, scheme }) => {
      const root = document.documentElement;
      if (theme) root.dataset.theme = theme;
      else delete root.dataset.theme;
      if (scheme) root.dataset.scheme = scheme;
      else delete root.dataset.scheme;
    }, original);
    if (size) await page.setViewportSize(size);
  }
}
