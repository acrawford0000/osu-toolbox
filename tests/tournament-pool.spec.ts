import { expect, test, type Page } from '@playwright/test';
import { join } from 'node:path';
import { append, difficulty, sheet, slots, readiness } from '../modules/tournament-client/src/pool';

const data =
  'Slot\tLink\tTitle\nNM1\thttps://osu.ppy.sh/beatmapsets/9#osu/321\tSkyline\nHD2\t321\tSkyline\nTB1\t987\tWinter';
test('pool import preserves duplicate map occurrences, exact links and source rows', () => {
  const parsed = sheet(data, [], 'HR');
  expect(parsed.errors).toEqual([]);
  const cards = append([], parsed.valid);
  expect(slots(cards).map((r) => r.slot)).toEqual(['NM1', 'HD2', 'TB1']);
  expect(cards.map((c) => c.beatmapId)).toEqual([321, 321, 987]);
  expect(difficulty('https://osu.ppy.sh/beatmapsets/1#mania/32')).toEqual({
    beatmapId: 32,
    rulesetId: 3,
  });
  for (const v of [
    'https://osu.ppy.sh/beatmapsets/32',
    'https://example.com/beatmaps/91',
    'https://osu.ppy.sh/beatmaps/3#x',
    '-3',
    '0',
  ])
    expect(difficulty(v)).toBeUndefined();
  expect(sheet('NM1 123\nHD1 555\nTB3 12 48', cards, 'NM').errors).toEqual([
    expect.stringContaining('Row 1'),
    expect.stringContaining('Row 3'),
  ]);
  expect(
    sheet(Array.from({ length: 33 }, (_, i) => i + 1).join('\n'), [], 'NM').errors[0],
  ).toContain('32 slots');
  expect(
    readiness(
      { ...cards[0]!, revision: 'b'.repeat(32) },
      {
        beatmapId: 321,
        status: 'ready',
        artist: '',
        title: '',
        difficulty: '',
        rulesetId: 0,
        revision: 'a'.repeat(32),
      },
    ),
  ).toBe('Revision changed');
});
const btn = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const field = (page: Page, name: string) => page.getByLabel(name, { exact: true });
const mock = async (page: Page) =>
  page.evaluate(() => {
    const actions: { name: string; args: unknown }[] = [];
    Object.assign(window, {
      actions,
      __TAURI_INTERNALS__: {
        invoke: async (
          name: string,
          args: { ids: number[]; source: string; request: { name: string; slots: unknown[] } },
        ) => {
          actions.push({ name, args });
          if (name === 'score_sources')
            return [
              { id: 's', kind: 'stable', path: 'Stable · Practice', available: true },
              { id: 'l', kind: 'lazer', path: 'Lazer · Broadcast', available: true },
            ];
          if (name === 'tournament_check')
            return args.ids.map((beatmapId) => ({
              beatmapId,
              status: args.source === 'l' && beatmapId === 987 ? 'missing' : 'ready',
              revision: beatmapId === 987 ? 'a'.repeat(32) : 'b'.repeat(32),
              rulesetId: 0,
              title: 'Synthetic',
              artist: 'Sky',
              difficulty: 'Extra',
            }));
          if (name === 'tournament_export')
            return { output: 'Pool-Finals', slots: args.request.slots.length, unique: 2 };
          if (name === 'tournament_stable_launch') return false;
        },
      },
    });
  });
for (const host of ['standalone', 'toolbox']) {
  const url =
    host === 'standalone'
      ? 'http://127.0.0.1:' + (process.env.TOURNAMENT_APP_PORT ?? 4434) + '/'
      : 'http://127.0.0.1:' + (process.env.TOURNAMENT_TOOLBOX_PORT ?? 4420) + '/#tournament-client';
  test(
    host + ' fills a pool by ID and prepares a player ZIP from files without any installation',
    async ({ page }) => {
      await page.goto(url);
      await expect(btn(page, 'Manage mappool')).toBeVisible();
      await page.evaluate(() => {
        const calls: string[] = [];
        Object.assign(window, {
          calls,
          __TAURI_INTERNALS__: {
            invoke: async (
              name: string,
              args: { beatmapId: number; request: { action: { kind: string } } },
            ) => {
              calls.push(name);
              if (name === 'score_sources') return [];
              if (name === 'tournament_details')
                return {
                  beatmapId: args.beatmapId,
                  revision: 'b'.repeat(32),
                  title: 'Orbit',
                  artist: 'North',
                  difficulty: 'Star',
                  rulesetId: 3,
                };
              if (name === 'tournament_export' && args.request.action.kind === 'files')
                return { slots: 1, unique: 1, output: 'Pool-Cup.zip' };
            },
          },
        });
      });
      await btn(page, 'Manage mappool').click();
      await field(page, 'Beatmap ID or link').fill('777');
      await btn(page, 'Add map · 0/32').click();
      await expect(
        page.getByRole('table').getByText('Beatmap #777', { exact: true }),
      ).toBeVisible();
      await expect(page.getByText(/1 unique difficulty · 0 without IDs/)).toBeVisible();
      await field(page, 'Round name').fill('Cup');
      await btn(page, 'Look up titles online').click();
      await expect(page.getByRole('table').getByText(/Orbit/)).toBeVisible();
      await btn(page, 'Export').click();
      await field(page, 'Export format').selectOption('files');
      await expect(field(page, 'Map installation')).toHaveCount(0);
      await expect(btn(page, 'Check maps')).toHaveCount(0);
      if (process.env.TOURNEY_SHOTS)
        await page.screenshot({
          path: join(process.env.TOURNEY_SHOTS, host + '-pool-files.png'),
          animations: 'disabled',
        });
      await btn(page, 'Choose files and create ZIP').click();
      await expect(page.getByText(/Pool-Cup.zip/)).toBeVisible();
      expect(await page.evaluate(() => Reflect.get(window, 'calls'))).not.toContain(
        'beatmap_refresh',
      );
      await page.keyboard.press('Escape');
      await btn(page, 'Open lobby').click();
      await field(page, 'Lobby ID or URL').fill('1234');
      await field(page, 'Room command').selectOption('map');
      await field(page, 'Choose from mappool').selectOption({ index: 1 });
      await expect(page.getByText('!mp map 777 3', { exact: true })).toBeVisible();
    },
  );
  test(
    host + ' preflights a pasted pool, exports, restores and stages a lobby command',
    async ({ page }) => {
      test.setTimeout(48000);
      await page.setViewportSize({ width: 1500, height: 980 });
      const open = async () => {
        await expect(btn(page, 'Manage mappool')).toBeVisible();
        await mock(page);
        await btn(page, 'Manage mappool').click();
        await expect(btn(page, 'Paste links')).toBeEnabled();
      };
      const shot = async (name: string) => {
        if (process.env.TOURNEY_SHOTS)
          await page.screenshot({
            path: join(process.env.TOURNEY_SHOTS, host + '-pool-' + name + '.png'),
            animations: 'disabled',
          });
      };
      await page.goto(url);
      await open();
      await btn(page, 'Paste links').click();
      await field(page, 'Spreadsheet rows').fill(data + '\nNM3 https://osu.ppy.sh/beatmapsets/4');
      await expect(btn(page, 'Add 3 slots')).toBeDisabled();
      await field(page, 'Spreadsheet rows').fill(data);
      await btn(page, 'Add 3 slots').click();
      await field(page, 'Round name').fill('Finals');
      await btn(page, 'Export').click();
      await field(page, 'Map installation').selectOption('l');
      await btn(page, 'Check maps').click();
      await expect(btn(page, 'Copy missing links')).toBeVisible();
      await expect(btn(page, 'Create mappool ZIP')).toBeDisabled();
      await field(page, 'Map installation').selectOption('s');
      await expect(btn(page, 'Copy missing links')).toHaveCount(0);
      await btn(page, 'Refresh library and recheck').click();
      await expect(btn(page, 'Create mappool ZIP')).toBeEnabled();
      await shot('check');
      await btn(page, 'Create mappool ZIP').click();
      await expect(page.getByText(/Pool-Finals · 3 slots · 2 unique/)).toBeVisible();
      await field(page, 'Export format').selectOption('collection');
      await btn(page, 'Export collection').click();
      await expect(page.getByText(/Never overwrite/)).toBeVisible();
      await field(page, 'Export format').selectOption('charts');
      await btn(page, 'Download charts ZIP').click();
      await expect(page.getByText(/Only difficulty files/)).toBeVisible();
      await btn(page, 'Host setup').click();
      await field(page, 'Tournament acronym').fill('SCT');
      await field(page, 'Team size').selectOption('3');
      await page.getByText('Choose a local .osk skin when preparing').click();
      await shot('host');
      await btn(page, 'Prepare host folder').click();
      await expect(page.getByText(/Host setup.txt before launch/)).toBeVisible();
      await btn(page, 'Launch separate client').click();
      await expect(page.getByText('Launch cancelled.')).toBeVisible();
      const requests = await page.evaluate(() =>
        Reflect.get(window, 'actions').filter(
          (c: { name: string }) => c.name === 'tournament_export',
        ),
      );
      expect(requests).toHaveLength(4);
      expect(requests[3].args.request).toMatchObject({
        source: 's',
        action: { kind: 'host', size: 3, skin: true, acronym: 'SCT' },
        slots: [
          { beatmapId: 321, slot: 'NM1' },
          { beatmapId: 321, slot: 'HD2' },
          { beatmapId: 987, slot: 'TB1' },
        ],
      });
      await btn(page, 'Round').click();
      await btn(page, 'Save round').click();
      await expect(page.getByText(/Saved Finals with/)).toBeVisible();
      await page.reload();
      await open();
      await field(page, 'Saved round').selectOption('Finals');
      await btn(page, 'Open round').click();
      await btn(page, 'Load maps').click();
      await expect(page.getByText('HD2', { exact: true })).toBeVisible();
      await field(page, 'Edit slot').selectOption({ index: 3 });
      await field(page, 'Difficulty ID or link').fill('734');
      await btn(page, 'Set difficulty').click();
      await btn(page, 'Update slot').click();
      await expect(page.getByRole('table').getByText(/#734/)).toBeVisible();
      await page.keyboard.press('Escape');
      await expect(btn(page, 'Manage mappool')).toBeFocused();
      await btn(page, 'Open lobby').click();
      await field(page, 'Lobby ID or URL').fill('1234');
      await field(page, 'Room command').selectOption('map');
      await field(page, 'Choose from mappool').selectOption({ index: 3 });
      await expect(field(page, 'Beatmap ID or URL')).toHaveValue('734');
      await expect(page.getByText('!mp map 734', { exact: true })).toBeVisible();
      expect(
        await page.evaluate(() =>
          Reflect.get(window, 'actions').filter(
            (c: { name: string }) => c.name === 'lazer_referee_control',
          ),
        ),
      ).toHaveLength(0);
    },
  );
}
