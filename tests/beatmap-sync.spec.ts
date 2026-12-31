import { test, expect, type Page } from '@playwright/test';
import { captureHomePreviews } from '../tooling/home-previews';
import { join } from 'node:path';
import type {
  Difficulty,
  Entry,
  Finding,
  Inventory,
  Query,
  Summary,
} from '../modules/beatmap-sync/src/desktop';

const port = process.env.SYNC_TOOLBOX_PORT ?? '4420';
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const click = (page: Page, name: string) => button(page, name).click();
const hash = (s: string) => s.padEnd(32, '0');
const side = (s: string, copies = 1) => ({ revision: hash(s), copies });
const mixed: Difficulty[] = [
  { name: 'Normal', id: 8101, finding: 'match', stable: side('6a3cfed2'), lazer: side('6a3cfed2') },
  { name: 'Hard', id: 8102, finding: 'toLazer', stable: side('bb859221'), lazer: null },
  {
    name: 'Expert',
    id: 8103,
    finding: 'conflict',
    stable: side('27ba13e9'),
    lazer: side('8f0c61a2'),
  },
];
function rows(): Entry[] {
  const names = [
    'Low Tide',
    'Paper Moon',
    'North Pier',
    'Half Light',
    'After the Rain',
    'An extremely long title '.repeat(16),
    'Second Wind',
    'Moonrise',
  ];
  return Array.from({ length: 48 }, (_, i) => {
    const finding: Finding =
      i === 0
        ? 'mixed'
        : i === 1
          ? 'duplicate'
          : i === 4
            ? 'unknown'
            : i === 5
              ? 'conflict'
              : i >= 16
                ? 'match'
                : [3, 9, 12, 15].includes(i)
                  ? 'toStable'
                  : 'toLazer';
    const difficulties: Difficulty[] =
      i === 0
        ? mixed
        : i === 5
          ? [mixed[2]!]
          : Array.from({ length: i === 2 ? 4 : i === 3 ? 2 : 1 }, (_, j) => ({
              name: j ? 'Hard ' + j : 'Easy',
              id: i === 4 ? null : 9000 + i * 5 + j,
              finding,
              stable:
                finding === 'toStable'
                  ? null
                  : side((9000 + i * 5 + j).toString(16), i === 1 ? 2 : 1),
              lazer:
                finding === 'toLazer' || finding === 'unknown'
                  ? null
                  : side((9000 + i * 5 + j).toString(16)),
            }));
    return {
      key: String(i),
      title: names[i] ?? 'Song ' + i,
      artist: ['Kite Atlas', 'Sola', 'Onyx Lake', 'Aster Fold'][i] ?? 'Winter',
      mapper: ['Rei', 'Kim', 'Lu', 'Lio'][i] ?? 'Nao',
      finding,
      difficulties,
      stable: difficulties.filter((d) => d.stable).length,
      lazer: difficulties.filter((d) => d.lazer).length,
      files: null,
      bytes: null,
      failed: false,
    };
  });
}
async function open(page: Page, blocked = false) {
  const inventory: Inventory = {
    token: 'one',
    sources: [
      { id: 's', kind: 'stable', name: 'Studio', status: 'ready' },
      { id: 'l', kind: 'lazer', name: 'Laptop', status: 'ready' },
    ],
  };
  let run = 0;
  const state = {
    inventory,
    calls: [] as string[],
    items: rows(),
    wait: false,
    offline: false,
    fail: false,
    broken: false,
    small: false,
  };
  let stop = () => {};
  await page.exposeFunction(
    'syncFixture',
    async (cmd: string, args: { query: Query; retry: boolean; stable: string; lazer: string }) => {
      state.calls.push(cmd);
      if (cmd === 'sync_state') {
        if (state.offline) throw Error('Unavailable');
        return inventory;
      }
      if (cmd === 'sync_progress') return [2, 16];
      if (cmd === 'sync_cancel') {
        stop();
        return;
      }
      if (cmd === 'beatmap_refresh') {
        inventory.token = 'refreshed';
        return { warnings: 0 };
      }
      if (cmd === 'sync_compare' || cmd === 'sync_check') {
        if (state.wait)
          await new Promise<void>((_, reject) => {
            stop = () => {
              state.wait = false;
              reject(Error('Canceled'));
            };
          });
        if (state.fail) throw Error('busy');
        const checked = cmd === 'sync_check';
        const failed = checked && state.broken && !args.retry;
        const empty = !state.items.length;
        const result: Summary = {
          run: ++run,
          stable: 's',
          lazer: 'l',
          token: inventory.token,
          time: new Date(2026, 11, 31, 14, 32).getTime(),
          sets: state.items.length,
          held: empty ? 0 : 4,
          matched: empty ? 0 : 32,
          checked,
          toLazer: {
            sets: empty ? 0 : 8,
            files: checked && !failed ? 42 : null,
            bytes: checked && !failed ? 126000000 : null,
            failed: failed ? 1 : 0,
          },
          toStable: {
            sets: empty ? 0 : 4,
            files: checked ? 19 : null,
            bytes: checked ? (state.small ? 781 : 58000000) : null,
            failed: 0,
          },
        };
        if (state.items[2]) state.items[2].failed = failed;
        return result;
      }
      if (cmd === 'sync_page') {
        const q = args.query;
        if (q.run !== run) throw Error('stale');
        const list = state.items.filter(
          (r) =>
            !(
              (q.direction === 'toStable' && r.finding === 'toLazer') ||
              (q.direction === 'toLazer' && r.finding === 'toStable')
            ) &&
            (q.finding === 'all' ||
              (q.finding === 'differences' && r.finding !== 'match') ||
              (q.finding === 'failed' && r.failed) ||
              q.finding === r.finding ||
              (q.finding === 'conflict' && r.finding === 'mixed')) &&
            q.search
              .toLowerCase()
              .split(/\s+/)
              .every((term) => JSON.stringify(r).toLowerCase().includes(term)),
        );
        return { total: list.length, items: list.slice(q.offset, q.offset + q.limit) };
      }
      if (cmd === 'update_startup' || cmd === 'update_preferences')
        return { enabled: false, mode: 'manual', always: false, version: '0.1.0' };
      if (cmd === 'score_sources') return [];
      if (cmd === 'osu_api_status')
        return { connected: false, saved: false, enabled: false, clientId: '' };
      return null;
    },
  );
  await page.addInitScript((block) => {
    if (matchMedia('(prefers-color-scheme: dark)').matches)
      localStorage.setItem('osu-toolbox.theme.v1', 'dark');
    if (block)
      for (const key of ['getItem', 'setItem'] as const) {
        const original = Storage.prototype[key];
        Object.defineProperty(Storage.prototype, key, {
          value: function (...args: string[]) {
            if (args[0] === 'beatmap-sync.view.v1') throw Error('Blocked');
            return Reflect.apply(original, this, args);
          },
        });
      }
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: (cmd: string, args: unknown) =>
          (
            window as unknown as { syncFixture: (cmd: string, args: unknown) => Promise<unknown> }
          ).syncFixture(cmd, args ?? {}),
      },
    });
  }, blocked);
  await page.goto('http://127.0.0.1:' + port + '/');
  await page.getByRole('link', { name: 'Open Beatmap Sync' }).click();
  await expect(button(page, 'Compare libraries')).toBeEnabled();
  return state;
}
async function shot(page: Page, name: string) {
  await page.evaluate(() => document.fonts.ready);
  expect(
    await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth),
  ).toBeTruthy();
  if (process.env.SYNC_EVIDENCE)
    await page.screenshot({
      path: join(process.env.SYNC_EVIDENCE, name + '.png'),
      animations: 'disabled',
    });
}
test('Inspector and Table share the same report, selection, filters and Home session', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.setViewportSize({ width: 1440, height: 900 });
  const state = await open(page);
  await expect(button(page, 'Inspector')).toHaveAttribute('aria-pressed', 'true');
  expect(state.calls).not.toContain('sync_compare');
  expect(state.calls).not.toContain('beatmap_refresh');
  await click(page, 'Compare libraries');
  await expect(button(page, 'Inspect Expert')).toBeVisible();
  await expect(page.getByText(/Files and size unknown/).first()).toBeVisible();
  await click(page, 'Check files');
  await expect(button(page, 'Recheck files')).toBeVisible();
  await expect(page.getByText(/42\s+files/)).toBeVisible();
  await expect(button(page, 'Inspect Expert')).toBeVisible();
  await shot(page, 'Inspector');
  if (process.env.SYNC_HOME_PREVIEWS) console.log(await captureHomePreviews(page, 'beatmap-sync'));
  await click(page, 'Inspect Expert');
  await click(page, 'Table');
  await expect(button(page, 'Inspect Low Tide')).toBeFocused();
  await expect(button(page, 'Inspect Expert')).toHaveAttribute('aria-expanded', 'true');
  await click(page, 'Inspect Expert');
  await shot(page, 'Table');
  await page.keyboard.press('Escape');
  await expect(button(page, 'Inspect Low Tide')).toBeFocused();
  await click(page, 'Inspect Paper Moon');
  await expect(page.getByText(/Several indexed locations/)).toBeVisible();
  await click(page, 'Inspector');
  await page.keyboard.press('/');
  const search = page.getByRole('searchbox', { name: 'Search beatmaps' });
  await expect(search).toBeFocused();
  await search.fill('Kite Atlas');
  await expect(button(page, 'Inspect North Pier')).toHaveCount(0);
  await expect(page.getByText(/12\s+sets included/)).toBeVisible();
  state.offline = true;
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Open Beatmap Sync' }).click();
  await expect(button(page, 'Reload')).toBeVisible();
  await expect(button(page, 'Inspect Low Tide')).toHaveCount(0);
  state.offline = false;
  await click(page, 'Reload');
  await expect(search).toHaveValue('Kite Atlas');
  await expect(button(page, 'Reload')).toHaveCount(0);
  await click(page, 'Clear filters');
  await page.getByLabel('Direction', { exact: true }).selectOption('toStable');
  await expect(button(page, 'Inspect North Pier')).toHaveCount(0);
  await expect(page.getByText(/4\s+sets included/)).toBeVisible();
  await expect(button(page, 'Inspect Half Light')).toBeVisible();
  expect(state.calls.filter((c) => c === 'sync_compare' || c === 'sync_check')).toEqual([
    'sync_compare',
    'sync_check',
  ]);
  await click(page, 'Table');
  await page.reload();
  await expect(button(page, 'Table')).toHaveAttribute('aria-pressed', 'true');
});
test('cancel, retry estimates, reject stale coverage, refresh and recover empty sources', async ({
  page,
}) => {
  const state = await open(page, true);
  await click(page, 'Compare libraries');
  await expect(button(page, 'Inspect Low Tide')).toBeVisible();
  state.wait = true;
  await click(page, 'Check files');
  await expect(page.getByText(/2 \/ 16/)).toBeVisible();
  await expect(page.getByRole('searchbox', { name: 'Search beatmaps' })).toBeDisabled();
  await expect(page.getByLabel('Finding', { exact: true })).toBeDisabled();
  await click(page, 'Cancel');
  await expect(button(page, 'Inspect Low Tide')).toBeVisible();
  state.fail = true;
  await click(page, 'Check files');
  await expect(button(page, 'Retry')).toBeVisible();
  await expect(button(page, 'Inspect Low Tide')).toBeVisible();
  state.fail = false;
  state.small = true;
  state.broken = true;
  await click(page, 'Retry');
  await expect(page.getByText(/781 bytes/)).toBeVisible();
  await expect(button(page, 'Retry failed')).toBeVisible();
  await page.getByLabel('Finding', { exact: true }).selectOption('failed');
  await expect(button(page, 'Inspect North Pier')).toBeVisible();
  await click(page, 'Retry failed');
  await expect(button(page, 'Retry failed')).toHaveCount(0);
  await expect(page.getByText(/42\s+files/)).toBeVisible();
  await click(page, 'Table');
  await expect(button(page, 'Table')).toHaveAttribute('aria-pressed', 'true');
  state.inventory.sources[1]!.status = 'unavailable';
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await expect(page.getByText('Coverage incomplete')).toBeVisible();
  await expect(button(page, 'Compare libraries')).toBeDisabled();
  await expect(button(page, 'Inspect Low Tide')).toHaveCount(0);
  state.inventory.sources[1]!.status = 'ready';
  state.inventory.token = '';
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await expect(page.getByText('Refresh the library first')).toBeVisible();
  await click(page, 'Refresh library');
  await page.getByRole('dialog').getByRole('button', { name: 'Refresh library' }).click();
  await expect(button(page, 'Compare libraries')).toBeEnabled();
  state.items = [];
  await click(page, 'Compare libraries');
  await expect(page.getByText('Both indexes are empty')).toBeVisible();
});
test('narrow keyboard inspection, long titles and filtered empty recovery', async ({ page }) => {
  await page.setViewportSize({ width: 540, height: 820 });
  await page.emulateMedia({ colorScheme: 'light' });
  await open(page);
  await click(page, 'Compare libraries');
  await button(page, 'Inspect Low Tide').press('Enter');
  await expect(page.getByRole('dialog')).toBeVisible();
  await shot(page, 'Narrow');
  await page.keyboard.press('Escape');
  await expect(button(page, 'Inspect Low Tide')).toBeFocused();
  await click(page, 'Table');
  await click(page, 'Next page');
  await expect(button(page, 'Inspect After the Rain')).toBeVisible();
  await shot(page, 'NarrowTable');
  await page.getByRole('searchbox', { name: 'Search beatmaps' }).fill('zzzzzz');
  await expect(page.getByText('No matching sets')).toBeVisible();
  await click(page, 'Clear filters');
  await expect(button(page, 'Inspect Low Tide')).toBeVisible();
});

test('page size, selection and direction survive Home until a different installation is chosen', async ({
  page,
}) => {
  const state = await open(page);
  await click(page, 'Compare libraries');
  await click(page, 'Table');
  await click(page, 'Next page');
  const inspect = button(page, 'Inspect After the Rain');
  await inspect.press('Space');
  const size = page.getByLabel('Results per page', { exact: true });
  await size.selectOption('8');
  await expect(button(page, 'Inspect Low Tide')).toBeVisible();
  await click(page, 'Inspector');
  await expect(inspect).toBeFocused();
  const direction = page.getByLabel('Direction', { exact: true });
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Open Beatmap Sync' }).click();
  await expect(size).toHaveValue('8');
  await expect(inspect).toBeFocused();
  await expect(inspect).toBeInViewport();
  await direction.selectOption('toLazer');
  await expect(page.getByText(/8\s+sets included/)).toBeVisible();
  await expect(button(page, 'Inspect Half Light')).toHaveCount(0);
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Open Beatmap Sync' }).click();
  await expect(direction).toHaveValue('toLazer');
  state.inventory.sources.push({ id: 's2', kind: 'stable', name: 'Desk', status: 'ready' });
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await page.getByLabel('stable installation', { exact: true }).selectOption('s2');
  await expect(page.getByRole('heading', { name: 'Compare indexed beatmaps' })).toBeVisible();
  await expect(button(page, 'Check files')).toHaveCount(0);
  expect(state.calls.filter((cmd) => cmd === 'sync_compare')).toHaveLength(1);
});

test('offline startup without installations offers Settings without a scan', async ({ page }) => {
  await page.goto('http://127.0.0.1:' + port + '/#beatmap-sync');
  await expect(page.getByText('Add both installations')).toBeVisible();
  await expect(button(page, 'Compare libraries')).toBeDisabled();
  await expect(button(page, 'Refresh library')).toHaveCount(0);
  await click(page, 'Open Global Settings');
  await click(page, 'Back to comparison');
  await expect(page.getByText('Add both installations')).toBeVisible();
});

test('a smaller viewport keeps Table and a named theme across Home', async ({ page }) => {
  await open(page);
  const theme = page.getByRole('button', { name: /^Change theme,/ });
  await theme.click();
  await click(page, 'Nord');
  await page.setViewportSize({ width: 780, height: 635 });
  await click(page, 'Compare libraries');
  await click(page, 'Table');
  await click(page, 'Inspect Paper Moon');
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Open Beatmap Sync' }).click();
  await expect(button(page, 'Inspect Paper Moon')).toBeFocused();
  await expect(button(page, 'Table')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'nord');
  await page.setViewportSize({ width: 480, height: 420 });
  await shot(page, 'MinimumTable');
});
