import { expect, test, type Page } from '@playwright/test';
import { recording } from './replay-recording';

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
for (const [host, url] of [
  ['toolbox', 'http://127.0.0.1:4420/#replay-viewer'],
  ['standalone', 'http://127.0.0.1:4425/'],
] as const) {
  test(
    host +
      ' keeps search destinations, skins and cross-mode inputs separate through split and rejoin',
    async ({ page, context }) => {
      const errors: string[] = [];
      context.on('weberror', (e) => errors.push(e.error().message));
      await page.setViewportSize({ width: 1600, height: 960 });
      await page.addInitScript(({ beatmap, replay }) => {
        const rows = [1, 2, 3, 1].map((mode, i) => ({
          ...replay,
          id: String(i + 1),
          hash: String(i + 1).repeat(32),
          mode,
          player: ['Ren', 'Em', 'Ivy', 'Sora'][i],
          source: 'stable',
          filename: null,
          title: beatmap.title,
          artist: beatmap.artist,
          difficulty: ['Oni', 'Salad', '4K', 'Inner Oni'][i],
          modsDisplay: 'HD',
          rawScore: 12345,
          n300: 300,
          n100: 12,
          n50: 2,
          nGeki: 0,
          nKatu: 0,
          pp: 255,
          stars: 5.6,
        }));
        Object.assign(window, {
          isTauri: true,
          __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
          __TAURI_INTERNALS__: {
            transformCallback: () => 1,
            unregisterCallback() {},
            async invoke(
              command: string,
              args: {
                scoreId?: string;
                filters?: { mode?: number };
                id?: string;
                session?: string;
              } = {},
            ) {
              switch (command) {
                case 'viewer_open': {
                  const row = rows.find((x) => x.id === args.scoreId);
                  return row
                    ? {
                        replay: row,
                        beatmap: { ...beatmap, mode: row.mode, version: row.difficulty, cs: 4 },
                      }
                    : { replay, beatmap };
                }
                case 'viewer_search':
                  return {
                    rows: rows.filter(
                      (row) => args.filters?.mode == null || args.filters.mode === row.mode,
                    ),
                    next: null,
                    unavailable: false,
                    players: [],
                  };
                case 'viewer_installed_skins':
                  return { skins: [], unavailable: 0 };
                case 'viewer_same_audio':
                  return true;
                case 'viewer_media':
                  return new ArrayBuffer(0);
                case 'beatmap_search':
                  return { items: [], total: 0 };
                case 'open_preview_window':
                  window.open('#preview-' + args.id + '-' + args.session, '_blank');
                  return;
                case 'music_collections':
                  return [];
                default:
                  return null;
              }
            },
          },
        });
      }, recording());
      await page.goto(url);
      await button(page, 'Open replay').click();
      await button(page, 'Compare').click();
      await expect(button(page, 'Open replay')).toHaveCount(0);
      await expect(page.getByText('HP unavailable')).toHaveCount(0);
      async function add(id: string, mode: string, diff: string) {
        await button(page, 'Add replay').click();
        await expect(
          page.getByRole('searchbox', { name: 'Search replays', exact: true }),
        ).toBeFocused();
        await page.getByLabel('Mode', { exact: true }).selectOption(mode);
        const newWin = context.waitForEvent('page');
        await page
          .getByRole('button', { name: new RegExp('^Pop out ' + id + ' .*' + diff) })
          .first()
          .click();
        const child = await newWin;
        await expect(button(child, 'Skin for ' + id)).toBeVisible();
        return child;
      }
      const drums = await add('B', '1', 'Oni');
      const fruit = await add('C', '2', 'Salad');
      const keys = await add('D', '3', '4K');
      await drums.getByRole('button', { name: /Inputs from/ }).click();
      await drums.getByRole('checkbox', { name: /^D · Ivy/ }).click();
      await expect(drums.getByRole('region', { name: /^D · Ivy/ })).toBeVisible();
      await expect(fruit.getByRole('region', { name: /^D · Ivy/ })).toHaveCount(0);
      await button(page, 'Add replay').click();
      await page.getByLabel('Placement', { exact: true }).selectOption('B');
      await page.getByLabel('Mode', { exact: true }).selectOption('1');
      await page
        .getByRole('button', { name: /^Split with B .*Inner Oni/ })
        .first()
        .click();
      await expect(button(drums, 'Skin for E')).toBeVisible();
      await expect(drums.getByRole('region', { name: /^D · Ivy/ })).toBeVisible();
      await button(drums, 'Skin for E').click();
      await expect(drums.getByRole('searchbox', { name: 'Search skins' })).toBeFocused();
      await button(drums, 'Sunset').click();
      await expect(button(drums, 'Skin for E')).toHaveText('Sunset');
      await button(drums, 'Skin for B').click();
      await button(drums, 'Mint').click();
      await expect(button(drums, 'Skin for B')).toHaveText('Mint');
      const detached = context.waitForEvent('page');
      await button(drums, 'Pop out E').click();
      const other = await detached;
      await button(other, 'Join B').click();
      await expect(drums.getByRole('region', { name: /^D · Ivy/ })).toBeVisible();
      await expect(button(drums, 'Skin for E')).toBeVisible();
      await expect(button(drums, 'Skin for E')).toHaveText('Sunset');
      await expect(button(drums, 'Skin for B')).toHaveText('Mint');
      const clock = keys.getByLabel('Replay position time');
      await clock.fill('01:05.123');
      await clock.press('Enter');
      await expect(page.getByRole('slider', { name: 'Replay position' })).toHaveValue('65123');
      await expect(drums.getByRole('slider', { name: 'Seek' })).toHaveValue('65123');
      await button(page, 'Linked windows').click();
      await expect(page.getByRole('heading', { name: 'Linked windows' })).toBeVisible();
      await button(page, 'All inputs').first().click();
      await expect(page.getByText('E · Sora', { exact: true })).toBeVisible();
      expect(errors).toEqual([]);
    },
  );
}
