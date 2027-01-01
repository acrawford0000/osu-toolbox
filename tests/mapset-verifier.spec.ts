import { expect, test, type Page } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';
import type { Report } from '../modules/mapset-verifier/src/desktop';

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
async function enter(page: Page) {
  await page.setViewportSize({ width: 1500, height: 950 });
  await page.goto(process.env.VERIFIER_TOOLBOX_URL ?? 'http://127.0.0.1:4420');
  await page.getByRole('link', { name: 'Open Mapset Verifier' }).click();
  await expect(page.getByRole('heading', { name: 'Choose a saved mapset' })).toBeVisible();
}

test('a single selection follows the mapper through all three views and back', async ({ page }) => {
  await page.addInitScript(() => {
    let text = '';
    Object.defineProperty(navigator, 'clipboard', {
      value: {
        writeText: async (value: string) => {
          text = value;
        },
        readText: async () => text,
      },
    });
  });
  await enter(page);
  await button(page, 'Try example').click();
  await expect(button(page, 'Findings')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByText('Line 42', { exact: true })).toBeVisible();
  await expect(button(page, 'Jump in editor')).toBeDisabled();
  await button(page, 'Copy time').click();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe('01:24:375');
  await button(page, 'Timeline').click();
  await expect(page.getByText('Line 43', { exact: true })).toBeVisible();
  await page.keyboard.press(']');
  await expect(page.getByRole('heading', { name: 'Kiai timing' })).toBeVisible();
  await page.keyboard.press('[');
  await expect(page.getByText('Line 43', { exact: true })).toBeVisible();
  await button(page, 'Matrix').click();
  const grid = page.getByRole('table', { name: 'Difficulty matrix' });
  await expect(grid.getByRole('columnheader')).toHaveCount(6);
  await grid.getByRole('button', { name: /Slider timing · Hard\.osu · 1 finding/ }).click();
  const finding = page.getByText('Slider starts 1 ms before a velocity change.', { exact: true });
  await expect(finding).toBeVisible();
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Open Mapset Verifier' }).click();
  await expect(button(page, 'Matrix')).toHaveAttribute('aria-pressed', 'true');
  await expect(finding).toBeVisible();
  const { violations } = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa']).analyze();
  expect(violations.map((v) => [v.id, v.nodes.map((n) => n.target)])).toEqual([]);
  await page.setViewportSize({ width: 390, height: 800 });
  await expect(grid).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
});

test('compact Timeline shortcuts pause while navigation is open', async ({ page }) => {
  await enter(page);
  await page.setViewportSize({ width: 1024, height: 800 });
  await button(page, 'Try example').click();
  await button(page, 'Timeline').click();
  const first = page.getByText('Line 43', { exact: true });
  await expect(first).toBeVisible();
  const navigation = button(page, 'Open navigation');
  await navigation.press('Enter');
  await expect(page.getByRole('dialog', { name: 'Navigation' })).toBeVisible();
  await page.keyboard.press(']');
  await page.keyboard.press('Escape');
  await expect(navigation).toBeFocused();
  await expect(first).toBeVisible();
  await page.keyboard.press(']');
  await expect(page.getByRole('heading', { name: 'Kiai timing' })).toBeVisible();
  await page.keyboard.press('[');
  await expect(first).toBeVisible();
});

test('saved sets, severity totals, hidden results, safe editor jumps and incomplete rechecks', async ({
  page,
}) => {
  const selection = { id: 'set', installation: 'grant', client: 'lazer', title: 'Test spread' };
  const report: Report = {
    title: selection.title,
    artist: 'Fiction',
    references_complete: false,
    files: [
      ...Array.from({ length: 201 }, (_, i) => ({
        name: 'samples/' + i + '.wav',
        size: 10,
        available: true,
      })),
      {
        name: 'audio/theme.ogg',
        size: 3210,
        available: true,
        detail: 'Ogg Vorbis · 1:23 · 160 kbps · 44.1 kHz stereo',
        references: { maps: [0], shared: false },
        spectrum: {
          status: 'measured',
          rate: 44100,
          frames: 65536,
          window: 2048,
          peak: (46 * 44100) / 2048,
          bands: [
            [0, 120, 0],
            [120, 500, 10],
            [500, 2000, 75],
            [2000, 8000, 14.98],
            [8000, 16000, 0.02],
            [16000, 22050, 0],
          ],
        },
      },
      { name: 'backup/theme.ogg', size: 42, available: false },
      { name: 'illustration.jpg', size: 200, available: true, detail: 'Background · 1920 × 1080' },
      {
        name: 'story.mp4',
        size: 10432,
        available: true,
        detail: 'MP4 · 1280 × 720 · no audio track',
        video: {
          video_tracks: 2,
          audio_tracks: 0,
          tracks: [
            { dimensions: [1280, 720], duration_ms: 61425, sample_entry: 'avc1' },
            { dimensions: [640, 360], duration_ms: null, sample_entry: null },
          ],
        },
        references: { maps: [], shared: true },
      },
    ],
    warnings: [],
    maps: ['Insane', 'Expert'].map((name, i) => ({
      name,
      file: name + '.osu',
      mode: 0,
      cs: 4,
      ar: 9,
      od: 7,
      hp: 5,
      tier: 4 + i,
      inferred: 4 + i,
      creator: 'Test',
      objects: 24,
      timing: 6,
      duration: 100000,
      revision: '1',
      incomplete: false,
    })),
    issues: [
      {
        check: 'CheckConcurrentLines',
        map: 0,
        level: 'Problem',
        time: 84375,
        file: 'audio/theme.ogg',
        message: 'Conflicting points.',
        evidence: [],
      },
      {
        check: 'CheckConcurrentLines',
        map: 0,
        level: 'Minor',
        time: 90000,
        file: 'audio/theme.ogg',
        message: 'Different volumes.',
        evidence: [],
      },
      {
        check: 'CheckConcurrentLines',
        map: 1,
        level: 'Minor',
        time: 92000,
        message: 'Different banks.',
        evidence: [],
      },
      {
        check: 'CheckPreview',
        map: 0,
        level: 'Warning',
        time: null,
        message: 'Choose a preview time.',
        evidence: [],
      },
    ],
    states: [
      ['CheckConcurrentLines', 0, null],
      ['CheckConcurrentLines', 1, null],
      ['CheckPreview', 0, null],
      ['CheckPreview', 1, null],
    ],
  };
  const calls: { command: string; args: unknown }[] = [];
  let run = 0;
  await page.exposeFunction('testInvoke', (command: string, args: unknown) => {
    calls.push({ command, args });
    if (command === 'score_sources')
      return [{ kind: 'lazer', id: 'grant', path: 'Test lazer', available: true }];
    if (command === 'verifier_search') return { items: [selection], total: 1, previews: {} };
    if (command === 'verifier_run') {
      run++;
      if (run === 2) {
        report.issues = report.issues.slice(2);
        report.states[0]![2] = 'Missing timing lines.';
      }
      if (run === 3) throw new Error('Cancelled by test');
      return { selection, report, artwork: null, run };
    }
    if (command === 'music_collections' || command === 'chart_players') return [];
    return null;
  });
  await page.addInitScript(() => {
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: { invoke: Reflect.get(window, 'testInvoke') },
    });
  });
  await enter(page);
  await expect(page.getByLabel('Game installation')).toContainText('Test lazer');
  await page.getByRole('searchbox', { name: 'Search saved mapsets' }).fill('spread');
  await button(page, 'Search').click();
  await page.getByRole('button', { name: 'Open ' + selection.title }).click();
  const negligible = page.getByRole('checkbox', { name: 'Show negligible (2)' });
  await expect(negligible).not.toBeChecked();
  await button(page, 'Overview').click();
  const search = page.getByLabel('Search filenames or media details');
  const filterFiles = page.getByLabel('File evidence');
  await button(page, 'Next page').click();
  await expect(button(page, 'Inspect samples/25.wav')).toBeVisible();
  await search.fill('1920');
  await button(page, 'Inspect illustration.jpg').click();
  await expect(page.getByText('16:9', { exact: true })).toBeVisible();
  await search.fill('');
  await page.getByLabel('File type').selectOption('Video');
  const source = page.getByLabel('Referenced by', { exact: true });
  await source.selectOption('shared');
  await search.fill('AVC1');
  await button(page, 'Inspect story.mp4').click();
  await expect(page.getByText('Video 1 · First sample entry')).toBeVisible();
  await expect(page.getByText('61.425 s')).toBeVisible();
  await expect(page.getByText('640 × 360 px')).toBeVisible();
  await expect(page.getByText('Video 2 · Media duration')).toHaveCount(0);
  await expect(page.getByText('Referenced by the shared storyboard.')).toBeVisible();
  await expect(page.getByText('no audio track', { exact: true })).toBeVisible();
  await button(page, 'Clear file filters').click();
  await expect(search).toBeFocused();
  await expect(source).toHaveValue('');
  await filterFiles.selectOption('metadata');
  await button(page, 'Inspect backup/theme.ogg').click();
  await expect(page.getByText('No visible findings linked to this file.')).toBeVisible();
  await expect(page.getByText('No confirmed difficulty references.')).toBeVisible();
  await filterFiles.selectOption('');
  await source.selectOption('1');
  await expect(page.getByText(/No files match these filters/)).toBeVisible();
  await source.selectOption('0');
  await expect(page.getByText(/1 of 205 files/)).toBeVisible();
  await expect(page.getByText(/Only confirmed references are shown/)).toBeVisible();
  await filterFiles.selectOption('findings');
  await expect(button(page, 'Inspect backup/theme.ogg')).toHaveCount(0);
  await button(page, 'Inspect audio/theme.ogg').click();
  await expect(page.getByText('44.1 kHz stereo', { exact: true })).toBeVisible();
  await expect(page.getByText('Referenced by Insane · Insane.osu')).toBeVisible();
  await expect(page.getByText('990.5 Hz', { exact: true })).toBeVisible();
  await expect(page.getByText('0.0%', { exact: true })).toHaveCount(2);
  await expect(page.getByText('<0.1%', { exact: true })).toBeVisible();
  await expect(page.getByText(/Different volumes/)).toHaveCount(0);
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Open Mapset Verifier' }).click();
  await expect(filterFiles).toHaveValue('findings');
  await expect(source).toHaveValue('0');
  await page
    .getByRole('button', { name: /Problem · Concurrent timing points · Conflicting points/ })
    .click();
  expect(run).toBe(1);
  await button(page, 'Jump in editor').click();
  await negligible.click();
  await expect(negligible).toBeChecked();
  expect(calls.find((c) => c.command === 'verifier_search')?.args).toEqual({
    installation: 'grant',
    query: 'spread',
    offset: 0,
  });
  expect(calls.find((c) => c.command === 'verifier_run')?.args).toEqual({
    request: { kind: 'set', installation: 'grant', id: 'set' },
    overrides: {},
  });
  expect(calls.find((c) => c.command === 'verifier_jump')?.args).toEqual({ run: 1, issue: 0 });
  await button(page, 'Checks & criteria').last().click();
  const criterion = 'general/timing/no-two-uninherited-two-inherited';
  await button(page, 'Read wiki source for ' + criterion)
    .first()
    .click();
  expect(calls.find((c) => c.command === 'verifier_criterion')?.args).toEqual({ id: criterion });
  await button(page, 'Back to findings').click();
  await button(page, 'Timeline').click();
  await button(page, 'Without a time (1)').click();
  await expect(page.getByText('Choose a preview time.', { exact: true }).first()).toBeVisible();
  await button(page, 'Matrix').click();
  const grid = page.getByRole('table', { name: 'Difficulty matrix' });
  const cell = grid.getByRole('button', {
    name: /Concurrent timing points · Insane\.osu · 2 findings/,
  });
  await expect(cell).toHaveText(/2\s*findings/);
  await cell.click();
  await button(page, 'Next finding').click();
  await expect(page.getByText('Different volumes.', { exact: true })).toBeVisible();
  const filter = page.getByLabel('Filter findings');
  await filter.fill('Conflicting');
  await expect(grid.getByText('Hidden', { exact: true })).toBeVisible();
  await page.getByLabel('Checks to show').selectOption('unavailable');
  await expect(grid.getByRole('rowheader')).toHaveCount(0);
  await page.getByLabel('Checks to show').selectOption('attention');
  expect(run).toBe(1);
  await button(page, 'Recheck F5').click();
  await expect.poll(() => run).toBe(2);
  await expect(filter).toHaveValue('Conflicting');
  await expect(button(page, 'Matrix')).toHaveAttribute('aria-pressed', 'true');
  await button(page, 'Snapshots').click();
  await expect(page.getByText(/2 could not be compared reliably/)).toBeVisible();
  await button(page, 'Back to findings').click();
  await page.setViewportSize({ width: 1024, height: 800 });
  await expect(button(page, 'Open navigation')).toBeVisible();
  await page.keyboard.press('F5');
  await expect(page.getByText(/Cancelled by test/)).toBeVisible();
  await expect(button(page, 'Matrix')).toHaveAttribute('aria-pressed', 'true');
});
