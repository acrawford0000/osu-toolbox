import { test, expect, type Page } from '@playwright/test';
import type { Result, Issue } from '../modules/mapset-verifier/src/desktop';
import { delta, recordChanges } from '../modules/mapset-verifier/src/report';
import { snapshotKey } from '../modules/mapset-verifier/src/snapshots';

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const check = 'CheckUnsnaps';
function issue(time: number, message: string, evidence = ''): Issue {
  return { check, map: 0, time, message, level: 'Warning', evidence: [[evidence]] };
}
function fixture(changed = false): Result {
  return {
    run: 1,
    artwork: null,
    selection: { id: 'test', installation: 'folder', client: 'stable', title: 'Afterimage' },
    report: {
      artist: 'Luma Tide',
      title: 'Afterimage',
      files: [],
      warnings: [],
      maps: [
        {
          name: 'Insane',
          file: 'Insane.osu',
          creator: 'nori',
          mode: 0,
          cs: 4,
          ar: 9,
          hp: 6,
          od: 8,
          tier: 4,
          inferred: 4,
          objects: 2,
          timing: 1,
          duration: 120000,
          revision: changed ? 'b' : 'a',
          incomplete: false,
          records: {
            hits: [
              [12000, 12000, changed ? 160 : 128, 96, 1, changed ? 2 : 0, 0, 0],
              changed ? [52300, 52300, 332, 168, 1, 4, 0, 0] : [42000, 42000, 300, 160, 1, 0, 0, 0],
            ],
            points: [[0, 500, true, 4, 1, 0, changed ? 60 : 70, 0]],
          },
        },
      ],
      states: [[check, 0, null]],
      issues: [
        issue(
          12000,
          changed ? 'Object 1 starts 2 ms early.' : 'Object 1 starts 1 ms early.',
          changed ? 'Line 38' : 'Line 36',
        ),
        changed
          ? issue(52300, 'A new circle starts early.')
          : issue(42000, 'Previous circle starts early.'),
        { ...issue(60000, 'Hidden detail'), level: 'Minor' },
      ],
    },
  };
}

test('pairs exact duplicates before edits and never resolves incomplete checks', () => {
  const a = fixture(),
    b = fixture(true);
  a.report.issues = [issue(20, 'Duplicate', 'A'), issue(20, 'Duplicate', 'B')];
  b.report.issues = [...a.report.issues].reverse();
  expect(delta(a, b).unchanged).toBe(2);
  b.report.issues[1] = issue(20, 'Duplicate', 'C');
  const result = delta(a, b);
  expect(result.unchanged).toBe(1);
  expect(result.changed).toHaveLength(1);
  expect(result.originals.get(result.changed[0]!)?.evidence).toEqual([['A']]);
  b.report.issues = [];
  b.report.states[0]![2] = 'Missing timing';
  expect(delta(a, b).unverified).toHaveLength(2);
  expect(delta(a, b).resolved).toHaveLength(0);
  b.report.states[0]![2] = null;
  b.report.maps[0]!.tier = 3;
  expect(delta(a, b).resolved).toHaveLength(0);
  b.report.maps[0]!.tier = 4;
  b.selection.installation = 'another';
  expect(delta(a, b).resolved).toHaveLength(0);
});

test('position, sound, added and removed notes and timing survive equal totals without findings', () => {
  const a = fixture().report.maps[0]!,
    b = fixture(true).report.maps[0]!;
  expect(recordChanges(a, b)?.map((x) => x.kind)).toEqual([
    'Changed object',
    'Added object',
    'Removed object',
    'Changed timing point',
  ]);
  expect(recordChanges(a, { ...b, records: undefined })).toBeNull();
  b.records!.hits = [...a.records!.hits].reverse();
  expect(recordChanges(a, b)?.map((x) => x.kind)).toEqual(['Changed timing point']);
});

async function setup(page: Page) {
  let current = fixture();
  await page.setViewportSize({ width: 1500, height: 950 });
  await page.exposeFunction('historyInvoke', (command: string) => {
    if (command === 'verifier_run') return current;
    if (['score_sources', 'music_collections', 'chart_players'].includes(command)) return [];
    return null;
  });
  await page.addInitScript(() =>
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: { invoke: Reflect.get(window, 'historyInvoke') },
    }),
  );
  async function open(value: Result) {
    current = value;
    await page.goto(process.env.VERIFIER_HOST ?? 'http://127.0.0.1:4420/#mapset-verifier');
    await button(page, 'Open mapset folder').click();
    await button(page, 'Snapshots').click();
  }
  await open(current);
  await button(page, 'Save snapshot').click();
  await expect(page.getByText(/Snapshot saved on this device/)).toBeVisible();
  return open;
}

test('restart with reused run ID, same-source comparison and confirmed deletion', async ({
  page,
}) => {
  const open = await setup(page);
  const raw = await page.evaluate((key) => localStorage.getItem(key)!, snapshotKey);
  expect(raw).toContain('Hidden detail');
  expect(raw).not.toMatch(/"(run|artwork|files)":/);
  await page.goto('about:blank');
  const other = fixture(true);
  other.selection.client = 'lazer';
  await open(other);
  await expect(page.getByRole('button', { name: /^Compare Afterimage/ })).toHaveCount(0);
  await page.goto('about:blank');
  await open(fixture(true));
  await page.getByRole('button', { name: /^Compare Afterimage/ }).click();
  for (const name of [
    'New · 1',
    'Resolved · 1',
    'Changed · 1',
    'Added object',
    'Removed object',
    'Changed object',
    'Changed timing point',
  ]) {
    await expect(page.getByText(name, { exact: true })).toBeVisible();
  }
  await expect(page.getByText(/Before · .*Object 1 starts 1 ms/)).toBeVisible();
  await expect(page.getByText(/Current · .*Object 1 starts 2 ms/)).toBeVisible();
  if (process.env.VERIFIER_PNG)
    await page.screenshot({ path: process.env.VERIFIER_PNG, fullPage: true });
  await page.setViewportSize({ width: 390, height: 800 });
  await expect
    .poll(() => page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
    .toBe(true);
  await page.setViewportSize({ width: 1500, height: 950 });
  const remove = page.getByRole('button', { name: /^Delete Afterimage/ });
  await remove.click();
  await page.keyboard.press('Escape');
  await expect(remove).toBeFocused();
  await remove.click();
  await button(page, 'Delete').click();
  await expect(page.getByText('No earlier check yet')).toBeVisible();
  await expect(button(page, 'Save snapshot')).toBeFocused();
  expect(await page.evaluate((key) => localStorage.getItem(key), snapshotKey)).toBeNull();
});

test('keep readable snapshots through damaged records and failed writes', async ({ page }) => {
  const open = await setup(page);
  await page.evaluate((key) => {
    const items = JSON.parse(localStorage.getItem(key)!);
    const bad = structuredClone(items[0]);
    bad.id = 'bad';
    bad.data.report.issues[0].map = 99;
    localStorage.setItem(key, JSON.stringify([...items, bad]));
  }, snapshotKey);
  await page.goto('about:blank');
  await open(fixture(true));
  await button(page, 'Repair storage').click();
  await button(page, 'Repair').click();
  await expect(page.getByRole('button', { name: /^Compare Afterimage/ })).toHaveCount(1);
  const prior = await page.evaluate((key) => {
    Storage.prototype.setItem = () => {
      throw new DOMException('Full', 'QuotaExceededError');
    };
    return localStorage.getItem(key);
  }, snapshotKey);
  await button(page, 'Save snapshot').click();
  await expect(page.getByText(/Could not update local storage/)).toBeVisible();
  expect(await page.evaluate((key) => localStorage.getItem(key), snapshotKey)).toBe(prior);
});

test('preserves fractional shifts, combined hitsound flags and unknown values', () => {
  const before = fixture().report.maps[0]!;
  const after = structuredClone(before);
  const hit = after.records!.hits[0]!;
  hit[0] = hit[1] = 12000.8;
  const change = recordChanges(before, after)![0]!;
  expect(change.before).toContain('Circle (1)');
  expect(change.before).toContain('Normal (0)');
  expect(change.after).toContain('12000.8 ms');
  hit[0] = hit[1] = 12000;
  hit[5] = 10;
  expect(recordChanges(before, after)![0]!.after).toContain('Whistle + Clap (10)');
  hit[4] = 3;
  hit[5] = 16;
  expect(recordChanges(before, after)![0]!.after).toContain('Unknown object (3)');
  expect(recordChanges(before, after)![0]!.after).toContain('Unknown sound flags (16)');
  expect(recordChanges(before, before)).toEqual([]);
});

test('storage limits refuse extra saves without evicting earlier snapshots', async ({ page }) => {
  await setup(page);
  for (let i = 1; i < 12; i++) await button(page, 'Save snapshot').click();
  await expect(page.getByText(/12 of 12 saved/)).toBeVisible();
  const read = () => page.evaluate((key) => localStorage.getItem(key), snapshotKey);
  const prior = await read();
  await button(page, 'Save snapshot').click();
  await expect(page.getByText(/Snapshot limit reached/)).toBeVisible();
  expect(await read()).toBe(prior);
  await button(page, 'Settings').click();
  await button(page, 'Clear all').click();
  await page.getByRole('dialog').getByRole('button', { name: 'Clear all' }).click();
  await expect.poll(read).toBeNull();
});
