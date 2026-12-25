import { expect, test, type Page } from '@playwright/test';
import { recording } from './replay-recording';

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
async function installReplays(page: Page, mania = false) {
  await page.addInitScript(
    ({ beatmap, replay, mania }) => {
      if (mania) {
        beatmap.mode = replay.mode = 3;
        beatmap.cs = 4;
      }
      const rows = (mania ? [3, 3, 3, 3] : [1, 2, 3, 1]).map((mode, i) => ({
        ...replay,
        id: String(i + 1),
        hash: String(i + 1).repeat(32),
        mode,
        player: ['Ren', 'Em', 'Ivy', 'Sora'][i],
        source: 'stable',
        filename: null,
        title: beatmap.title,
        artist: beatmap.artist,
        difficulty: mania ? 'Keys ' + i : ['Oni', 'Salad', '4K', 'Inner Oni'][i],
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
    },
    { ...recording(), mania },
  );
}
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
      await installReplays(page);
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

  test(
    host +
      ' loads four modes in one grid with independent skins, timed inputs and shared transport',
    async ({ page, context }) => {
      test.setTimeout(60000);
      const errors: string[] = [];
      context.on('weberror', (e) => errors.push(e.error().message));
      await installReplays(page);
      await page.addInitScript(() => {
        if (localStorage.getItem('replay.skin.0') !== null) return;
        for (const [mode, skin] of ['1', '2', '0', '3'].entries())
          localStorage.setItem('replay.skin.' + mode, JSON.stringify(skin));
      });
      await page.goto(url);
      await button(page, 'Open replay').click();
      await button(page, 'Linked windows').click();
      await page.getByLabel('New grid layout', { exact: true }).selectOption('2');
      const opened = context.waitForEvent('page');
      await button(page, 'Open replay grid').click();
      const grid = await opened;
      await grid.setViewportSize({ width: 1536, height: 930 });
      const canvases = grid.getByRole('group', { name: 'Game views' }).locator('canvas');
      const geometry = async (count: number) => {
        await expect(canvases).toHaveCount(count);
        await expect
          .poll(() =>
            canvases.evaluateAll((nodes) => {
              const boxes = nodes.map((n) => n.getBoundingClientRect());
              const first = boxes[0]!;
              return (
                first.height > 50 &&
                boxes.every(
                  (r, i) =>
                    Math.abs(r.width / r.height - 16 / 9) < 0.025 &&
                    Math.abs(first.width - r.width) < 1 &&
                    Math.abs(first.height - r.height) < 1 &&
                    Math.abs(first.x + (i % 2) * first.width - r.x) < 1 &&
                    Math.abs(first.y + Math.floor(i / 2) * first.height - r.y) < 1,
                )
              );
            }),
          )
          .toBe(true);
      };
      async function add(i: number, id: string, mode: string, diff: string) {
        await button(page, 'Search for grid 1 tile ' + i).click();
        await page.getByLabel('Mode', { exact: true }).selectOption(mode);
        await page
          .getByRole('button', { name: new RegExp('^Add ' + id + ' to grid .*' + diff) })
          .first()
          .click();
        await expect(page.getByLabel('Grid 1 tile ' + i, { exact: true })).toHaveValue(id);
      }
      await add(2, 'B', '1', 'Oni');
      await geometry(2);
      await button(grid, 'Viewer options').click();
      await grid.getByLabel('Timeline order', { exact: true }).selectOption('kddk');
      await grid.getByLabel('Recorded input layout', { exact: true }).selectOption('line');
      await button(grid, 'Done').click();
      const drums = grid
        .getByLabel('Grid inputs')
        .getByRole('button', { name: /^(Rim|Don) [LR]$/ });
      await expect(drums).toHaveText(['Rim L', 'Don L', 'Don R', 'Rim R']);
      await grid.getByLabel('Grid layout', { exact: true }).selectOption('4');
      await add(3, 'C', '2', 'Salad');
      await add(4, 'D', '3', '4K');
      await geometry(4);
      await expect(drums).toHaveText(['Rim L', 'Don L', 'Don R', 'Rim R']);
      expect(context.pages()).toHaveLength(2);
      await button(grid, 'Grid options').click();
      await expect(button(grid, 'Skin for A')).toHaveText('Minimal');
      await expect(button(grid, 'Skin for B')).toHaveText('Sunset');
      await expect(button(grid, 'Skin for C')).toHaveText('Toolbox Default');
      await expect(button(grid, 'Skin for D')).toHaveText('Mint');
      await button(grid, 'Skin for B').click();
      await button(grid, 'Mint').click();
      await expect(button(grid, 'Skin for B')).toHaveText('Mint');
      await expect(button(grid, 'Skin for C')).not.toHaveText('Mint');
      expect(
        await page.evaluate(() =>
          [0, 1, 2, 3].map((m) => localStorage.getItem('replay.skin.' + m)),
        ),
      ).toEqual(['"1"', '"3"', '"0"', '"3"']);
      await grid.getByLabel('Input colors', { exact: true }).selectOption('mode');
      await grid.getByLabel('Input timeline', { exact: true }).click();
      const lanes = grid.getByRole('group', { name: 'Inputs · 4 seconds', exact: true });
      await expect(lanes).toHaveCount(4);
      await grid.getByLabel('D inputs', { exact: true }).click();
      await expect(lanes).toHaveCount(3);
      for (const dock of ['left', 'right', 'bottom']) {
        await grid.getByLabel('Input position', { exact: true }).selectOption(dock);
        await geometry(4);
      }
      await grid.getByLabel('Input position', { exact: true }).selectOption('edges');
      const left = grid.getByLabel('Left inputs', { exact: true });
      const right = grid.getByLabel('Right inputs', { exact: true });
      await expect(left).toContainText('C · Em');
      await expect(right).toContainText('B · Ren');
      await button(grid, 'Viewer options').click();
      await grid
        .getByLabel('B · Ren · Recorded input layout', { exact: true })
        .selectOption('ddkk');
      await button(grid, 'Done').click();
      await expect(right.getByRole('button', { name: /^(Rim|Don) [LR]$/ })).toHaveText([
        'Don L',
        'Don R',
        'Rim L',
        'Rim R',
      ]);
      const seek = grid.getByLabel('Replay position time');
      await seek.fill('00:26.543');
      await seek.press('Enter');
      await expect(page.getByRole('slider', { name: 'Replay position' })).toHaveValue('26543');
      await grid.getByLabel('Input position', { exact: true }).selectOption('float');
      await geometry(4);
      await expect(lanes).toHaveCount(3);
      await expect(right).toHaveCount(0);
      const panel = button(grid, 'Move A inputs');
      const other = button(grid, 'Move B inputs');
      const before = await anchor(other);
      await panel.hover();
      await grid.mouse.down();
      await grid.mouse.move(750, 430, { steps: 4 });
      await grid.mouse.up();
      await expect.poll(async () => (await panel.boundingBox())?.x).toBeGreaterThan(450);
      await expect
        .poll(async () => (await anchor(other)).every((v, i) => Math.abs(v - before[i]!) < 0.01))
        .toBe(true);
      // Anchors are relative to the game views, excluding any letterboxing.
      async function anchor(control = panel) {
        const field = (await grid.getByRole('group', { name: 'Game views' }).boundingBox())!;
        const box = (await control.locator('../..').boundingBox())!;
        return [
          (box.x - field.x) / (field.width - box.width),
          (box.y - field.y) / (field.height - box.height),
        ];
      }
      const normal = await anchor();
      await grid.evaluate(() =>
        document.documentElement.setAttribute('data-window-fullscreen', ''),
      );
      await grid.setViewportSize({ width: 1440, height: 1000 });
      await expect
        .poll(async () => (await anchor()).every((v, i) => Math.abs(v - normal[i]!) < 0.01))
        .toBe(true);
      await grid.evaluate(() => document.documentElement.removeAttribute('data-window-fullscreen'));
      await grid.setViewportSize({ width: 800, height: 600 });
      await expect
        .poll(async () => (await anchor()).every((v, i) => Math.abs(v - normal[i]!) < 0.01))
        .toBe(true);
      await expect(panel).toBeInViewport({ ratio: 0.99 });
      await grid.getByLabel('Grid layout', { exact: true }).selectOption('2');
      await geometry(2);
      await expect(panel).toBeVisible();
      await expect(other).toBeVisible();
      await button(page, 'Close grid 1').click();
      await expect(button(page, 'Close grid 1')).toHaveCount(0);
      expect(errors).toEqual([]);
    },
  );
}

test('toolbox keeps four mania grid speeds independent across two and four games', async ({
  page,
  context,
}) => {
  await installReplays(page, true);
  await page.goto('http://127.0.0.1:4420/#replay-viewer');
  await button(page, 'Open replay').click();
  await button(page, 'Linked windows').click();
  await page.getByLabel('New grid layout', { exact: true }).selectOption('2');
  const opened = context.waitForEvent('page');
  await button(page, 'Open replay grid').click();
  const grid = await opened;
  const layout = grid.getByLabel('Grid layout', { exact: true });
  const tile = (i: number) =>
    grid.getByRole('group', { name: 'Game views' }).locator('canvas').nth(i);
  const speed = (id: string) =>
    grid.getByLabel(id + ' · Mania scroll speed number', { exact: true });
  async function add(i: number, id: string) {
    await button(page, 'Search for grid 1 tile ' + i).click();
    await page.getByLabel('Mode', { exact: true }).selectOption('3');
    await page
      .getByRole('button', { name: new RegExp('^Add ' + id + ' to grid .*Keys ' + (i - 2)) })
      .first()
      .click();
    await expect(tile(i - 1)).toBeVisible();
  }
  await add(2, 'B');
  await button(grid, 'Grid options').click();
  await speed('A').fill('18.5');
  await speed('A').press('Enter');
  await tile(1).click();
  await grid.keyboard.press('F4');
  await expect(speed('B')).toHaveValue('9');
  await layout.selectOption('4');
  await add(3, 'C');
  await add(4, 'D');
  await tile(2).click();
  await grid.keyboard.press('Control+Minus');
  await tile(3).click();
  await grid.keyboard.press('Control+Equal');
  await grid.keyboard.press('F4');
  await expect(speed('A')).toHaveValue('18.5');
  await expect(speed('B')).toHaveValue('9');
  await expect(speed('C')).toHaveValue('7');
  await expect(speed('D')).toHaveValue('10');
  await button(grid, 'Reset C · Mania scroll speed').click();
  await expect(speed('C')).toHaveValue('8');
  await layout.selectOption('2');
  await expect(tile(2)).toHaveCount(0);
  await tile(1).click();
  await grid.keyboard.press('F3');
  await expect(speed('B')).toHaveValue('8');
  await layout.selectOption('4');
  await expect(speed('D')).toHaveValue('10');
});
