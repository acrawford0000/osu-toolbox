import { expect, test, type Page } from '@playwright/test';
import { recording } from './replay-recording';

const viewerUrl = 'http://127.0.0.1:4420/#replay-viewer';
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
async function installReplays(
  page: Page,
  kind: 'mixed' | 'demo' | 'drums' | 'mania' | 'standard' = 'mixed',
) {
  await page.addInitScript(
    ({ beatmap, replay, kind }) => {
      const mania = kind === 'mania',
        drums = kind === 'drums',
        demo = kind === 'demo';
      if (drums) beatmap.mode = replay.mode = 1;
      if (mania) {
        beatmap.mode = replay.mode = 3;
        beatmap.cs = 4;
      }
      const rows = (demo ? [0, 1, 2, 3] : mania ? [3, 3, 3, 3] : [1, 2, 3, 1]).map((mode, i) => ({
        ...replay,
        id: String(i + 1),
        hash: String(i + 1).repeat(32),
        mode,
        player: ['Ren', 'Em', 'Ivy', 'Sora'][i],
        source: 'stable',
        filename: null,
        title: beatmap.title,
        artist: beatmap.artist,
        difficulty: demo
          ? ['Insane', 'Oni', 'Salad', '4K'][i]
          : mania
            ? 'Keys ' + i
            : ['Oni', 'Salad', '4K', 'Inner Oni'][i],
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
      if (kind === 'standard') {
        replay.mods = 16;
        replay.frames = replay.frames.map(([t, x, y, keys]) => [t, x, 384 - y, keys]);
        for (const [i, row] of rows.entries()) {
          row.mode = 0;
          row.hash = replay.hash;
          row.difficulty = beatmap.version;
          row.mods = 16;
          row.modsDisplay = 'HR';
          if (i === 1) {
            row.version = 30_000_019;
            row.source = 'lazer';
          }
          row.frames = replay.frames.map(([time, x, y, keys]) => [
            time,
            x + i * 23,
            y + i * 12,
            i % 2 && keys ? 10 : keys,
          ]);
        }
      }
      Object.assign(window, {
        isTauri: true,
        __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
        __TAURI_INTERNALS__: {
          transformCallback: () => 1,
          unregisterCallback() {},
          async invoke(
            command: string,
            args: {
              hash?: string;
              query?: { offset: number; search?: string };
              scoreId?: string;
              filters?: { mode?: number; hash?: string; offset?: number };
              id?: string;
              session?: string;
            } = {},
          ) {
            switch (command) {
              case 'viewer_beatmap': {
                const mode = Number(args.hash?.[0]) - 1;
                return {
                  ...beatmap,
                  mode,
                  cs: 4,
                  version: rows[mode]?.difficulty,
                  offset: [120, 0, 200, 120][mode],
                };
              }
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
                if (demo && args.filters?.hash && !args.filters.offset)
                  return { rows: [], next: 20, unavailable: false };
                return {
                  rows: rows.filter(
                    (row) =>
                      (!demo || row.mode !== 2) &&
                      (args.filters?.mode == null || args.filters.mode === row.mode),
                  ),
                  next: null,
                  indexing: demo && args.filters?.mode === 1,
                  unavailable: false,
                  players: [],
                };
              case 'viewer_installed_skins':
                return { skins: [], unavailable: 0 };
              case 'viewer_same_audio':
                return !localStorage.getItem('badAudio');
              case 'viewer_waveform':
                return [];
              case 'viewer_media':
                return new ArrayBuffer(0);
              case 'beatmap_search':
                if (demo) {
                  const start = args.query?.offset ?? 0;
                  Reflect.set(window, 'demoMapQuery', args.query);
                  if (args.query?.search === 'Broad') return { total: 101, items: [] };
                  return {
                    unknown: 2,
                    items: rows
                      .slice(start, start + 2)
                      .map((row) => ({ ...row, revision: row.hash, installations: ['stable'] })),
                    total: 4,
                  };
                }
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
    { ...recording(), kind },
  );
}

test('analysis cursor shows five same-map players, seeks backward and leaves grids alone', async ({
  page,
  context,
}) => {
  const errors: string[] = [];
  context.on('weberror', (e) => errors.push(e.error().message));
  await page.setViewportSize({ width: 1600, height: 980 });
  await installReplays(page, 'standard');
  await page.goto(viewerUrl);
  await button(page, 'Open replay').click();
  const seek = page.getByRole('slider', { name: 'Replay position' });
  await seek.fill('84375');
  const cursor = (win: Page) => win.getByRole('checkbox', { name: 'Analysis cursor' });
  const solo = page.locator('canvas[aria-label="Replay playfield"]');
  const pixels = () => solo.evaluate((c: HTMLCanvasElement) => c.toDataURL());
  const original = await pixels();
  await button(page, 'Viewer options').click();
  await expect(cursor(page)).not.toBeChecked();
  await cursor(page).press('Space');
  await expect(cursor(page)).toBeChecked();
  await page.keyboard.press('Escape');
  await expect(button(page, 'Viewer options')).toBeFocused();
  await expect.poll(async () => (await pixels()) !== original).toBe(true);
  const folder = process.env.REPLAY_CAPTURE;
  if (folder) await page.screenshot({ path: folder + '/analysis-solo.png' });
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Open Replay Viewer' }).click();
  await expect(seek).toHaveValue('84375');
  await button(page, 'Viewer options').click();
  await expect(cursor(page)).toBeChecked();
  await page.keyboard.press('Escape');
  await button(page, 'Compare').click();
  for (const [index, id] of [...'BCDE'].entries()) {
    await button(page, 'Add replay').click();
    const parent = index === 0 ? 'A' : index === 2 ? 'C' : 'window';
    await page.getByLabel('Placement', { exact: true }).selectOption(parent);
    const child = parent === 'window' ? context.waitForEvent('page') : null;
    await page.locator('[data-watch="compare-' + (index + 1) + '"]').click();
    if (child) await expect(button(await child, 'Skin for ' + id)).toBeVisible();
    await expect(button(page, 'Hide players · ' + (index + 2) + '/10')).toBeVisible();
  }
  await page.getByLabel(/^A · Nori/).fill('#00ff00');
  await page.getByLabel(/^B · Ren/).fill('#00ff00');
  await button(page, 'Linked windows').click();
  await page.getByLabel('New grid layout', { exact: true }).selectOption('compare');
  const opened = context.waitForEvent('page');
  await button(page, 'Open replay grid').click();
  const grid = await opened;
  await grid.setViewportSize({ width: 1200, height: 800 });
  const fields = grid.getByRole('group', { name: 'Game views' }).locator('canvas');
  await expect(fields).toHaveCount(1);
  await expect(grid.getByText('Two cursors')).toBeVisible();
  await button(grid, 'Viewer options').click();
  await cursor(grid).check();
  await button(grid, 'Done').click();
  await expect(grid.getByText('Analysis · A + B + C + D + E')).toBeVisible();
  const frame = () => fields.evaluate((c: HTMLCanvasElement) => c.toDataURL());
  const initial = await frame();
  if (folder) {
    await grid.screenshot({ path: folder + '/analysis-five.png' });
    await grid.setViewportSize({ width: 830, height: 580 });
    await grid.emulateMedia({ colorScheme: 'dark' });
    await grid.screenshot({ path: folder + '/analysis-narrow.png' });
    await grid.setViewportSize({ width: 1200, height: 800 });
    await grid.emulateMedia({ colorScheme: 'light' });
  }
  await button(page, 'Back to viewer').click();
  await seek.fill('87000');
  await expect.poll(async () => (await frame()) !== initial).toBe(true);
  await seek.fill('84375');
  await expect.poll(async () => (await frame()) === initial).toBe(true);
  await page.getByLabel(/^E · Sora/).fill('#ff00ff');
  await expect.poll(async () => (await frame()) !== initial).toBe(true);
  await page.getByRole('button', { name: /^Remove E ·/ }).click();
  await expect(grid.getByText('Analysis · A + B + C + D')).toBeVisible();
  await grid.getByLabel('Grid layout', { exact: true }).selectOption('4');
  await button(grid, 'Grid options').click();
  await grid.getByLabel('Tile 3', { exact: true }).selectOption('C');
  await grid.getByLabel('Tile 4', { exact: true }).selectOption('D');
  await expect(fields).toHaveCount(4);
  await button(grid, 'Grid options').click();
  await button(grid, 'Viewer options').click();
  await expect(cursor(grid)).toHaveCount(0);
  await button(grid, 'Done').click();
  await grid.getByLabel('Grid layout', { exact: true }).selectOption('compare');
  await expect(grid.getByText('Two cursors')).toBeVisible();
  expect(errors).toEqual([]);
});

test('toolbox · four-mode local demonstration verifies offsets and fills missing recordings', async ({
  page,
  context,
}) => {
  await page.setViewportSize({ width: 1560, height: 980 });
  await installReplays(page, 'demo');
  await page.goto(viewerUrl);
  await button(page, 'Search replays').click();
  await button(page, 'Four-mode demo').click();
  await page.getByRole('searchbox', { name: 'Song or artist' }).fill('Broad stars>0');
  await button(page, 'Find song').click();
  await expect(page.getByText(/More than 100 difficulties match/)).toBeVisible();
  await page.getByRole('searchbox', { name: 'Song or artist' }).fill('Echo sr>2');
  await page.evaluate(() => localStorage.setItem('badAudio', '1'));
  await button(page, 'Find song').click();
  await expect(page.getByText(/Could not verify four playable/)).toBeVisible();
  await expect(page.getByText(/2 skipped for missing base/)).toBeVisible();
  expect(await page.evaluate(() => Reflect.get(window, 'demoMapQuery'))).toMatchObject({
    limit: 100,
    offset: 2,
    search: 'Echo',
    comparisons: [{ field: 'stars', operator: '>', value: 2 }],
  });
  await expect(button(page, 'Open synchronized windows')).toHaveCount(0);
  expect(context.pages()).toHaveLength(1);
  await page.evaluate(() => localStorage.removeItem('badAudio'));
  await button(page, 'Find song').click();
  await expect(page.getByText(/Identical audio.*120/)).toBeVisible();
  await expect(page.getByText(/Identical audio.*80/)).toBeVisible();
  await expect(page.getByText(/Auto · No usable/)).toHaveCount(1);
  await expect(page.getByRole('checkbox', { name: /Use Auto for/ })).toHaveCount(3);
  const folder = process.env.REPLAY_CAPTURE;
  if (folder) await page.screenshot({ path: folder + '/toolbox-demo.png', animations: 'disabled' });
  await button(page, 'Open synchronized windows').click();
  await expect(button(page, 'Hide players · 4/10')).toBeVisible({ timeout: 16000 });
  expect(context.pages()).toHaveLength(4);
});
test('toolbox · ten attempts in stacked taiko with removal and skin access', async ({
  page,
  context,
}) => {
  test.setTimeout(90000);
  await page.setViewportSize({ width: 1680, height: 1050 });
  await installReplays(page, 'drums');
  await page.goto(viewerUrl);
  await button(page, 'Open replay').click();
  await button(page, 'Compare').click();
  for (const [i, id] of [...'BCDEFGHIJ'].entries()) {
    await button(page, 'Add replay').click();
    const parent = String.fromCharCode(65 + i);
    if (i % 2 === 0) await page.getByLabel('Placement', { exact: true }).selectOption(parent);
    await page.getByLabel('Mode', { exact: true }).selectOption('1');
    const child = i % 2 ? context.waitForEvent('page') : null;
    await page
      .getByRole('button', {
        name: new RegExp('^' + (child ? 'Pop out ' + id : 'Split with ' + parent) + ' .*Oni'),
      })
      .first()
      .click();
    if (child) await expect(button(await child, 'Skin for ' + id)).toBeVisible();
    await expect(button(page, 'Hide players · ' + (i + 2) + '/10')).toBeVisible();
  }
  await expect(button(page, 'Add replay')).toBeDisabled();
  await page.getByRole('slider', { name: 'Replay position' }).fill('25000');
  const folder = process.env.REPLAY_CAPTURE;
  if (folder) await page.screenshot({ path: folder + '/toolbox-ten.png' });
  await button(page, 'Manage comparison skins').click();
  await expect(button(page, 'Skin for J')).toBeVisible();
  if (folder) await page.screenshot({ path: folder + '/toolbox-ten-skins.png' });
  await button(page, 'Back to viewer').click();
  await page.getByRole('button', { name: /^Remove F ·/ }).click();
  await expect(button(page, 'Hide players · 9/10')).toBeVisible();
  await expect(button(page, 'Add replay')).toBeEnabled();
});
test('toolbox keeps search destinations, skins and cross-mode inputs separate through split and rejoin', async ({
  page,
  context,
}) => {
  const errors: string[] = [];
  context.on('weberror', (e) => errors.push(e.error().message));
  await page.setViewportSize({ width: 1600, height: 960 });
  await installReplays(page);
  await page.goto(viewerUrl);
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
  await drums.getByLabel('E misses', { exact: true }).check();
  await drums.getByLabel('B misses', { exact: true }).uncheck();
  await drums.getByLabel('Tint misses', { exact: true }).check();
  await expect(fruit.getByLabel('E misses', { exact: true })).toHaveCount(0);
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
  await expect(drums.getByLabel('E misses', { exact: true })).toBeChecked();
  await expect(drums.getByLabel('B misses', { exact: true })).not.toBeChecked();
  await expect(drums.getByLabel('Tint misses', { exact: true })).toBeChecked();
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
});

test('toolbox loads four modes in one grid with independent skins, timed inputs and shared transport', async ({
  page,
  context,
}) => {
  test.setTimeout(60000);
  const errors: string[] = [];
  context.on('weberror', (e) => errors.push(e.error().message));
  await installReplays(page);
  await context.addInitScript(() => {
    if (!window.opener) return;
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        async invoke(command: string) {
          if (command === 'monitor_refresh') return 30;
          throw Error('Read-only preview');
        },
      },
    });
  });
  await page.addInitScript(() => {
    localStorage.setItem(
      'osu-toolbox.performance.v1',
      JSON.stringify({
        enabled: true,
        metrics: ['fps', 'draws'],
        corner: 'br',
        size: 13,
        interval: 500,
        color: null,
        seconds: 30,
      }),
    );
    if (localStorage.getItem('replay.skin.0') !== null) return;
    for (const [mode, skin] of ['1', '2', '0', '3'].entries())
      localStorage.setItem('replay.skin.' + mode, JSON.stringify(skin));
  });
  await page.goto(viewerUrl);
  await button(page, 'Open replay').click();
  await button(page, 'Linked windows').click();
  await page.getByLabel('New grid layout', { exact: true }).selectOption('2');
  const opened = context.waitForEvent('page');
  await button(page, 'Open replay grid').click();
  const grid = await opened;
  await grid.setViewportSize({ width: 1536, height: 930 });
  const canvases = grid.getByRole('group', { name: 'Game views' }).locator('canvas');
  const geometry = async (count: number, fill = false) => {
    await expect(canvases).toHaveCount(count);
    await expect
      .poll(() =>
        canvases.evaluateAll((nodes, fill) => {
          const boxes = nodes.map((n) => n.getBoundingClientRect());
          const first = boxes[0]!;
          const stage = nodes[0]!.closest('[role="group"]')!.parentElement!.getBoundingClientRect();
          return (
            first.height > 50 &&
            boxes.every(
              (r, i) =>
                (fill
                  ? Math.abs(r.width * 2 - stage.width) < 1 &&
                    Math.abs(r.height * 2 - stage.height) < 1
                  : Math.abs(r.width / r.height - 16 / 9) < 0.025) &&
                Math.abs(first.width - r.width) < 1 &&
                Math.abs(first.height - r.height) < 1 &&
                Math.abs(first.x + (i % 2) * first.width - r.x) < 1 &&
                Math.abs(first.y + Math.floor(i / 2) * first.height - r.y) < 1,
            )
          );
        }, fill),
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
  const drums = grid.getByLabel('Grid inputs').getByRole('button', { name: /^(Rim|Don) [LR]$/ });
  await expect(drums).toHaveText(['Rim L', 'Don L', 'Don R', 'Rim R']);
  await grid.getByLabel('Grid layout', { exact: true }).selectOption('4');
  await add(3, 'C', '2', 'Salad');
  await add(4, 'D', '3', '4K');
  await geometry(4);
  const workers = () => grid.workers().filter((w) => w.url().includes('tile.worker'));
  await expect.poll(() => workers().length).toBe(4);
  const painted = () =>
    canvases.evaluateAll((nodes) =>
      nodes.every((node) => {
        const canvas = node as HTMLCanvasElement;
        return canvas
          .getContext('2d')!
          .getImageData(0, 0, canvas.width, canvas.height)
          .data.some((v) => v > 0);
      }),
    );
  await expect.poll(painted).toBe(true);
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
    await page.evaluate(() => [0, 1, 2, 3].map((m) => localStorage.getItem('replay.skin.' + m))),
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
  await grid.getByLabel('B · Ren · Recorded input layout', { exact: true }).selectOption('ddkk');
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
  const owner = page.getByRole('slider', { name: 'Replay position' });
  const follower = grid.getByRole('slider', { name: 'Seek', exact: true });
  await expect(owner).toHaveValue('26543');
  await expect(follower).toHaveValue('26543');
  const progress = async () =>
    Math.min(Number(await owner.inputValue()), Number(await follower.inputValue()));
  const overlay = grid.getByRole('complementary', { name: 'Performance overlay' });
  await expect(overlay).toContainText('30.00 Hz · display');
  await button(grid, 'Play').click();
  await expect(overlay).toContainText('FPS paced');
  await expect.poll(progress).toBeGreaterThan(26800);
  await button(grid, 'Pause').click();
  await expect(overlay).not.toContainText('FPS paced');
  await owner.fill('26543');
  await expect(follower).toHaveValue('26543');
  await button(grid, 'Viewer options').click();
  await grid.getByRole('checkbox', { name: 'Unlimited FPS' }).check();
  await button(grid, 'Done').click();
  // Delay the fourth worker reply. Three tile results must never advance
  // the synchronized counter or dispatch the next sample.
  await grid.evaluate(() => {
    let replies = 0;
    const Original = window.Worker;
    window.Worker = class extends Original {
      constructor(url: string | URL, options?: WorkerOptions) {
        super(url, options);
        if (options?.name !== 'Replay tile') return;
        this.addEventListener(
          'message',
          (event) => {
            document.body.dataset.replies = String(++replies);
            if (replies !== 4) return;
            event.stopImmediatePropagation();
            window.addEventListener(
              'release-tile',
              () => {
                window.Worker = Original;
                this.dispatchEvent(new MessageEvent('message', { data: event.data }));
              },
              { once: true },
            );
          },
          { once: true },
        );
      }
    };
  });
  await button(grid, 'Play').click();
  await expect(grid.locator('body')).toHaveAttribute('data-replies', '4');
  expect(await grid.evaluate(() => window.__replayFrames?.completed)).toBe(0);
  await grid.evaluate(() => window.dispatchEvent(new Event('release-tile')));
  await expect
    .poll(() => grid.evaluate(() => window.__replayFrames?.completed ?? 0))
    .toBeGreaterThan(2);
  const counts = await grid.evaluate(() => window.__replayFrames!);
  expect(counts.tiles).toBe(4 * counts.completed);
  await expect.poll(progress).toBeGreaterThan(26800);
  await button(grid, 'Viewer options').click();
  const unlimited = grid.getByRole('checkbox', { name: 'Unlimited FPS' });
  // Fail exactly one confirmed draw, leaving refresh-mode workers intact.
  await grid.evaluate(() => {
    const original = Worker.prototype.postMessage;
    Worker.prototype.postMessage = function (message, ...args) {
      if (message?.type === 'draw' && message.confirm) {
        Worker.prototype.postMessage = original;
        throw new Error('Simulated worker failure');
      }
      Reflect.apply(original, this, [message, ...args]);
    };
  });
  const failure = grid.getByText(/worker unavailable/).first();
  await expect(failure).toBeVisible();
  const stopped = await grid.evaluate(() => window.__replayFrames!.completed);
  await unlimited.uncheck();
  await expect(failure).toBeHidden();
  await unlimited.check();
  await expect
    .poll(() => grid.evaluate(() => window.__replayFrames!.completed))
    .toBeGreaterThan(stopped);
  await button(grid, 'Done').click();
  await owner.fill('10000');
  await expect.poll(async () => Number(await follower.inputValue())).toBeLessThan(20000);
  await button(grid, 'Pause').click();
  await expect(button(page, 'Play')).toBeVisible();
  const paused = await owner.inputValue();
  await expect(follower).toHaveValue(paused);
  await button(page, 'Play').click();
  await expect.poll(progress).toBeGreaterThan(Number(paused) + 250);
  await button(page, 'Pause').click();
  await expect(button(grid, 'Play')).toBeVisible();
  await expect(follower).toHaveValue(await owner.inputValue());
  await owner.fill('26543');
  await expect(follower).toHaveValue('26543');
  await grid.getByLabel('Input position', { exact: true }).selectOption('float');
  await button(grid, 'Grid options').click();
  const folder = process.env.REPLAY_CAPTURE;
  if (folder) {
    await grid.evaluate(() => document.fonts.ready);
    await grid.screenshot({
      path: folder + '/toolbox-grid-float.png',
      animations: 'disabled',
    });
  }
  await geometry(4, true);
  await button(grid, 'Grid options').click();
  await geometry(4, true);
  await expect(lanes).toHaveCount(3);
  await expect(right).toHaveCount(0);
  const panel = button(grid, 'Move A inputs');
  const other = button(grid, 'Move B inputs');
  const before = await anchor(other);
  const destination = { x: 750, y: 430 };
  await panel.hover();
  await grid.mouse.down();
  await grid.mouse.move(destination.x, destination.y, { steps: 4 });
  await grid.mouse.up();
  await expect
    .poll(async () => {
      const box = (await panel.boundingBox())!;
      return Math.hypot(
        box.x + box.width / 2 - destination.x,
        box.y + box.height / 2 - destination.y,
      );
    })
    .toBeLessThanOrEqual(2);
  await expect
    .poll(async () => (await anchor(other)).every((v, i) => Math.abs(v - before[i]!) < 0.01))
    .toBe(true);
  // Anchors follow the matrix as the available space changes.
  async function anchor(control = panel) {
    const field = (await grid.getByRole('group', { name: 'Game views' }).boundingBox())!;
    const box = (await control.locator('../..').boundingBox())!;
    return [
      (box.x - field.x) / (field.width - box.width),
      (box.y - field.y) / (field.height - box.height),
    ];
  }
  const normal = await anchor();
  await grid.evaluate(() => document.documentElement.setAttribute('data-window-fullscreen', ''));
  await grid.setViewportSize({ width: 1440, height: 1000 });
  await geometry(4, true);
  await expect
    .poll(async () => (await anchor()).every((v, i) => Math.abs(v - normal[i]!) < 0.01))
    .toBe(true);
  await grid.evaluate(() => document.documentElement.removeAttribute('data-window-fullscreen'));
  await grid.setViewportSize({ width: 800, height: 600 });
  await geometry(4, true);
  await expect
    .poll(async () => (await anchor()).every((v, i) => Math.abs(v - normal[i]!) < 0.01))
    .toBe(true);
  await expect(panel).toBeInViewport({ ratio: 0.99 });
  await grid.getByLabel('Input position', { exact: true }).selectOption('edges');
  await geometry(4);
  await expect(right).toBeVisible();
  await grid.getByLabel('Input position', { exact: true }).selectOption('float');
  await geometry(4, true);
  await grid.getByLabel('Grid layout', { exact: true }).selectOption('2');
  await geometry(2);
  await expect.poll(() => workers().length).toBe(2);
  await expect.poll(painted).toBe(true);
  await expect(panel).toBeVisible();
  await expect(other).toBeVisible();
  await button(page, 'Close grid 1').click();
  await expect(button(page, 'Close grid 1')).toHaveCount(0);
  expect(errors).toEqual([]);
});

test('toolbox keeps four mania grid speeds independent across two and four games', async ({
  page,
  context,
}) => {
  await installReplays(page, 'mania');
  await context.addInitScript(() => {
    Object.defineProperty(window, 'Worker', {
      value: class {
        constructor() {
          throw new Error('Worker unavailable');
        }
      },
    });
  });
  await page.goto(viewerUrl);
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
  await expect
    .poll(() =>
      tile(0).evaluate((canvas: HTMLCanvasElement) =>
        canvas
          .getContext('2d')!
          .getImageData(0, 0, canvas.width, canvas.height)
          .data.some((v) => v > 0),
      ),
    )
    .toBe(true);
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
