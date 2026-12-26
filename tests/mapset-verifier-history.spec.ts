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

async function setup(page: Page, current = fixture()) {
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

function sequence(offset: number, count = 5) {
  const result = fixture();
  const map = result.report.maps[0]!;
  map.objects = count;
  map.records!.hits = Array.from({ length: count }, (_, i) => {
    const start = 1000 + i * 500 + offset;
    return [start, start, 10 + i, 20, 1, 0, 0, 0];
  });
  map.records!.details = Array.from({ length: count }, () => null);
  return result;
}

test('groups only uninterrupted matching sections, retaining each target across insertions', () => {
  const a = sequence(0).report.maps[0]!;
  const b = sequence(-50.5).report.maps[0]!;
  const r = b.records!;
  r.hits.unshift([100, 100, 30, 30, 1, 0, 0, 0]);
  r.details!.unshift(null);
  b.objects++;
  const changes = recordChanges(a, b)!;
  expect(changes[0]!.kind).toBe('Added object');
  expect(
    changes.slice(1).every((row) => row.section?.includes('Section shift -50.5 ms · 5 objects')),
  ).toBe(true);
  expect(changes.at(-1)!.time).toBe(2949.5);
  for (const field of [0, 1, 2, 5] as const) {
    const edited = structuredClone(b);
    edited.records!.hits[3]![field] += 1;
    expect(recordChanges(a, edited)!.some((row) => row.section)).toBe(false);
  }
  r.details![3] = ['', '1:0:0:0:clap.wav', '', ''];
  expect(recordChanges(a, b)!.some((row) => row.section)).toBe(false);
  delete r.details;
  expect(recordChanges(a, b)!.some((row) => row.section)).toBe(false);
});

test('does not infer moves among simultaneous or repeated notes', () => {
  const a = sequence(0, 3).report.maps[0]!;
  const b = sequence(50, 3).report.maps[0]!;
  for (const map of [a, b]) {
    const r = map.records!;
    r.hits[1] = [...r.hits[0]!];
  }
  expect(recordChanges(a, b)!.map((row) => row.kind)).toEqual([
    'Added object',
    'Added object',
    'Changed object',
    'Removed object',
    'Removed object',
  ]);
  for (const map of [a, b]) {
    const r = map.records!;
    r.hits[1]![0] = r.hits[1]![1] += 500;
    r.hits[2]![2] = 10;
  }
  expect(recordChanges(a, b)!.every((row) => row.kind !== 'Changed object')).toBe(true);
});

test('reports path markers, middle nodes, custom samples and edges with exact occurrence matching', () => {
  const a = sequence(0, 2).report.maps[0]!;
  const r = a.records!;
  r.hits = Array.from({ length: 2 }, () => [1000, 1200, 10, 20, 2, 4, 1, 40]);
  r.details = [
    ['B|20:20|L|30:20', '1:2:3:40:hit.wav', 'inherit', ''],
    ['P|20:20|30:20', '', '', ''],
  ];
  const b = structuredClone(a);
  const details = b.records!.details!.reverse();
  expect(recordChanges(a, b)).toEqual([]);
  details[1] = ['B|20:20|B|30:20', '', '', '0:0|2:3'];
  const [row] = recordChanges(a, b)!;
  expect(row!.before).toContain('path node 2 · L');
  expect(row!.after).toContain('path node 2 · B');
  expect(row!.before).toContain('hit.wav · banks 1/2 · index 3 · volume 40%');
  expect(row!.after).toContain('default sample');
  expect(row!.before).toContain('edge sounds inherit');
  expect(row!.after).toContain('edge banks 0:0|2:3');
  details[1]![0] = 'B|21:20|L|30:20';
  expect(recordChanges(a, b)![0]!.after).toContain('path node 1 · 21:20');
  details[1] = ['B|20.0:020|L|30:20', '1:2:3:40:hit.wav', 'inherit', ''];
  expect(recordChanges(a, b)).toEqual([]);
  details[1]![1] = '1:2:3:40:other.wav';
  expect(recordChanges(a, b)![0]!.after).toContain('other.wav');
  delete r.details;
  expect(recordChanges(a, b)).toEqual([]);
});

test('saved section shifts remain navigable across pages with clipboard recovery', async ({
  page,
}) => {
  const open = await setup(page, sequence(0, 22));
  await page.goto('about:blank');
  await open(sequence(100, 22));
  await page.getByRole('button', { name: /^Compare Afterimage/ }).click();
  await expect(page.getByText(/Section shift \+100 ms · 22 objects/)).toHaveCount(1);
  await expect(page.getByText('Shifted object', { exact: true })).toHaveCount(19);
  await button(page, 'Next page').click();
  await expect(page.getByText(/Section shift \+100 ms · 22 objects/)).toHaveCount(1);
  const copy = button(page, 'Copy time 00:11:100 · Insane');
  await page.evaluate(() =>
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: {
        writeText: async (text: string) => {
          document.body.dataset.copied = text;
        },
      },
    }),
  );
  await copy.focus();
  await page.keyboard.press('Enter');
  await expect(copy).toBeFocused();
  await expect(page.locator('body')).toHaveAttribute('data-copied', '00:11:100');
  await page.evaluate(() => Object.defineProperty(navigator, 'clipboard', { value: undefined }));
  await copy.click();
  await expect(page.getByText(/Clipboard unavailable. Select 00:11:100/)).toBeVisible();
});

test('preserves detailed saves, rejects misaligned records and compares legacy fields', async ({
  page,
}) => {
  const a = sequence(0, 1);
  const r = a.report.maps[0]!.records!;
  r.hits[0] = [1000, 1200, 10, 20, 2, 4, 1, 40];
  r.details = [['B|20:20|30:20', '1:2:3:40:hit.wav', 'inherit', '']];
  const open = await setup(page, a);
  await page.goto('about:blank');
  const b = structuredClone(a);
  b.report.maps[0]!.records!.details = [['B|21:20|30:20', '', '', '']];
  await open(b);
  await page.getByRole('button', { name: /^Compare Afterimage/ }).click();
  await expect(page.getByText(/path node 1 · 20:20.*hit.wav/)).toBeVisible();
  await expect(page.getByText(/path node 1 · 21:20.*default sample/)).toBeVisible();
  await page.evaluate((key) => {
    const [saved] = JSON.parse(localStorage.getItem(key)!);
    const damaged = structuredClone(saved);
    damaged.id = 'misaligned';
    damaged.data.report.maps[0].records.details = [];
    delete saved.data.report.maps[0].records.details;
    localStorage.setItem(key, JSON.stringify([saved, damaged]));
  }, snapshotKey);
  await page.goto('about:blank');
  await open(b);
  await expect(button(page, 'Repair storage')).toBeVisible();
  await page.getByRole('button', { name: /^Compare Afterimage/ }).click();
  await expect(
    page.getByText(/Slider paths, custom samples and section shifts are unavailable/),
  ).toBeVisible();
  await expect(page.getByText('Changed object', { exact: true })).toHaveCount(0);
});
