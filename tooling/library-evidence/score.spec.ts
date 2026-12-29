import { test, expect, type Page } from '@playwright/test';
import { sample } from '../../modules/score-explorer/src/sample';
async function importedNames(page: Page) {
  await page.addInitScript((base) => {
    const scores = ['Rin', 'Noa', 'Aki', 'Mika'].map((player, i) => ({
      ...base,
      id: 'play-' + i,
      player,

      title: 'Harbor',
      titleRomanized: null,
      artistRomanized: null,
      artist: 'Summer',
      difficulty: 'Normal',
      mapper: 'Ink',
      date: new Date(Date.UTC(2026, 5, 27 - i, 17, 20)).toISOString(),
      mapHash: 'a'.repeat(32),
      hasArtwork: true,
      status: 'Ready',
      pp: null,
      playerId: null,
      combo: 16,
      rawScore: 1000 + i,
      n300: 15,
      n100: 0,
      misses: 1,
      accuracy: 93.75,
      fc: false,
      fcPp: null,
      stars: null,
      maxCombo: null,
      sources: ['stable'],
      source: 'stable',
    }));
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        async invoke(command: string) {
          if (command === 'update_startup')
            return Promise.resolve({
              enabled: true,
              installed: false,
              version: '0.1.0',
              mode: 'manual',
              configured: true,
            });
          if (command === 'update_preferences')
            return Promise.resolve({ mode: 'manual', always: false, configured: true });
          if (command === 'score_storage') return Promise.resolve({ ready: false, choices: [] });
          switch (command) {
            case 'osu_api_status':
              return {
                saved: false,
                clientId: '',
                enabled: false,
                connected: false,
                message: '',
              };
            case 'score_sources':
              return [{ id: 'fixture', kind: 'stable', path: 'D:/fixture', available: true }];
            case 'score_progress':
              return { scan: { phase: 'idle' }, calculation: { running: false, updates: [] } };
            case 'score_artwork': {
              const canvas = document.createElement('canvas');
              canvas.width = 320;
              canvas.height = 180;
              const ctx = canvas.getContext('2d')!;
              const data = ctx.createImageData(320, 180);
              for (let y = 0; y < 180; y++)
                for (let x = 0; x < 320; x++) {
                  const color =
                    (x - 218) ** 2 + (y - 62) ** 2 < 900
                      ? [255, 235, 176]
                      : y > 75 + Math.floor(Math.abs(x - 160) / 3)
                        ? [26, 39, 75]
                        : [55 + Math.floor(y / 3), 90 + Math.floor(y / 2), 230];
                  data.data.set([...color, 255], 4 * (y * 320 + x));
                }
              ctx.putImageData(data, 0, 0);
              return new Promise<ArrayBuffer>((resolve, reject) =>
                canvas.toBlob((blob) =>
                  blob ? blob.arrayBuffer().then(resolve, reject) : reject(Error('Fixture PNG')),
                ),
              );
            }
            case 'score_snapshot':
              return new TextEncoder().encode(JSON.stringify({ scores })).buffer;
            case 'score_prioritize':
              return;
            case 'score_replays':
              return { available: [], warning: false };
            default:
              throw Error('Unexpected command ' + command);
          }
        },
      },
    });
  }, sample()[0]!);
}

for (const shell of ['standalone', 'toolbox'])
  for (const state of ['sample', 'imported']) {
    test(shell + ' ' + state, async ({ page }) => {
      const errors: string[] = [];
      page.on('pageerror', (error) => errors.push(error.message));
      if (state === 'imported') await importedNames(page);
      const button = (name: string) => page.getByRole('button', { name, exact: true });
      await page.goto(
        'http://127.0.0.1:' +
          (shell === 'toolbox' ? 49432 : 49431) +
          '/' +
          (shell === 'toolbox' ? '#score-explorer' : ''),
      );
      const open = button(state === 'imported' ? 'Open imported scores' : 'Try sample');
      async function capture(stage: string) {
        for (const [width, height] of [
          [1440, 900],
          [480, 800],
        ] as const) {
          await page.setViewportSize({ width, height });
          await page.evaluate(() => document.fonts.ready);
          await page.evaluate(
            () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))),
          );
          if (stage !== 'details') {
            await page.evaluate(() => window.scrollTo({ top: 0, behavior: 'instant' }));
            await expect.poll(() => page.evaluate(() => window.scrollY)).toBe(0);
          }
          const name = shell + '-' + stage + '-' + width + 'x' + height;
          expect(
            await page.evaluate(() => document.documentElement.scrollWidth),
          ).toBeLessThanOrEqual(width);
          await page.screenshot({
            path: process.env.LIBRARY_EVIDENCE + '/tauri/' + name + '.png',
            animations: 'disabled',
          });
        }
        await page.setViewportSize({ width: 1440, height: 900 });
      }
      await expect(open).toBeVisible();
      if (state === 'sample') await capture('start');
      await open.click();
      await expect(page.getByRole('article').first()).toBeVisible();
      await page.waitForLoadState('networkidle');
      if (state === 'imported')
        await expect(page.locator('article img[src^="blob:"]').first()).toBeVisible();
      await capture(state);
      if (state === 'imported') {
        await page.getByLabel('Player', { exact: true }).selectOption('name:noa');
        await expect(page.getByRole('article')).toHaveCount(1);
        await expect(page.getByRole('article').first()).toContainText('26 Jun 2026');
        await expect(page.locator('article img[src^="blob:"]').first()).toBeVisible();
        await capture('filtered');
      } else {
        await page.getByLabel('Scores per page').selectOption('12');
        const start = Date.now();
        await button('Next page').click();
        await expect(page.getByText(/13–24 of 73/)).toBeVisible();
        console.log(shell, 'Tauri next click through visible range (ms)', Date.now() - start);
        await capture('page2');
        await page
          .getByRole('button', { name: /^Inspect / })
          .first()
          .click();
        await expect(page.getByRole('dialog').first()).toBeVisible();
        await capture('details');
        const details = page.getByRole('dialog').first();
        await details.getByRole('button', { name: 'Previous play' }).click();
        await expect(details).toContainText('12 / 73');
        await details.getByRole('button', { name: 'Next play' }).click();
        await expect(details).toContainText('13 / 73');
        await page.goBack();
        await expect(details).toBeHidden();
        await page.goForward();
        await expect(details).toContainText('13 / 73');
        await page.keyboard.press('Escape');
        await expect(page.getByText(/13–24 of 73/)).toBeVisible();
        await button('Progression').click();
        await expect(button('Back to scores')).toBeVisible();
        await capture('progression');
        await button('Back to scores').click();
        await expect(page.getByText(/13–24 of 73/)).toBeVisible();
        await button('Score map').click();
        await expect(page.locator('canvas[aria-label="Score map"]')).toBeVisible();
        await capture('score-map');
        const plot = page.locator('canvas[aria-label="Score map"]');
        // Browser history must preserve the existing score page, including after
        // traversing forward again.
        await page.goBack();
        await expect(page.getByText(/13–24 of 73/)).toBeVisible();
        await expect(page.getByLabel('Scores per page')).toHaveValue('12');
        await page.goForward();
        await expect(plot).toBeVisible();
        await page.goBack();
        await expect(page.getByText(/13–24 of 73/)).toBeVisible();
      }
      expect(errors).toEqual([]);
    });
  }
