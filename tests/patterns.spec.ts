import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';
import { sample } from '../modules/score-explorer/src/sample';

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });

async function openScores(page: Page, colorScheme: 'light' | 'dark', failFirst = false) {
  await page.setViewportSize({ width: 1440, height: 960 });
  await page.emulateMedia({ colorScheme });
  await page.addInitScript(
    ({ base, failFirst }) => {
      const hash = (n: number) => n.toString(16).padStart(32, '0');
      const rows = [
        [
          ['skillset/jumps', 'skillset/streams', 'skillset/alt', 'jumps/sharp', 'jumps/wide'],
          ['skillset/jumps', 'skillset/streams', 'streams/bursts', 'jumps/stamina'],
          ['skillset/jumps', 'skillset/alt', 'tech/finger control', 'gimmick/playfield constraint'],
          ['skillset/jumps', 'tech/aim control'],
        ],
        [
          ['style/mono-heavy', 'tech/flow'],
          ['tech/flow', 'streams/bursts'],
        ],
        [
          ['gimmick/no hyperdashes', 'skillset/precision'],
          ['skillset/precision', 'tech/flow'],
        ],
        [
          ['style/chordjack', 'style/LN coordination'],
          ['style/chordjack', 'style/N+1'],
        ],
      ];
      const items = rows.flatMap((modeRows, mode) =>
        modeRows.map((tags, n) => ({
          revision: hash(10 * mode + n + 1),
          source: n === 1 ? 'estimated' : 'community',
          mode,
          tags,
        })),
      );
      const scores = items.map(({ revision, mode }, n) => ({
        ...base,
        id: 'aki-' + n,
        player: 'Aki',
        title: n === 0 ? 'Aurora' : 'Orbit ' + n,
        mode,
        mapHash: revision,
        hasArtwork: false,
        status: 'Ready',
        pp: 10 - n,
      }));
      scores.push(
        { ...scores[0]!, id: 'aki-conversion', mode: 1, title: 'Converted Orbit' },
        { ...scores[0]!, id: 'noa', player: 'Noa' },
        { ...scores[0]!, id: 'aki-retry', source: 'lazer', pp: 7.5 },
        { ...scores[0]!, id: 'aki-new', mapHash: hash(8), title: 'New map', pp: 11, stars: 2.3 },
      );
      let analyzeCount = 0;
      let cancel: (() => void) | undefined;
      const calls: boolean[] = [];
      const callbacks = new Map<number, (message: unknown) => void>();
      window.addEventListener('peer-community-update', () => {
        // The sibling app has fresher community labels for this revision.
        items[1] = { ...items[1]!, source: 'community', tags: ['skillset/streams'] };
      });
      Object.assign(window, {
        isTauri: true,
        patternCalls: calls,
        __TAURI_INTERNALS__: {
          transformCallback(cb: (message: unknown) => void) {
            const id = callbacks.size + 1;
            callbacks.set(id, cb);
            return id;
          },
          unregisterCallback(id: number) {
            callbacks.delete(id);
          },
          async invoke(command: string, args: { analyze: boolean; events: { id: number } }) {
            switch (command) {
              case 'update_startup':
                return {
                  enabled: true,
                  installed: false,
                  version: '0.1.0',
                  mode: 'manual',
                  configured: true,
                };
              case 'update_preferences':
                return { mode: 'manual', always: false, configured: true };
              case 'osu_api_status':
                return {
                  saved: false,
                  clientId: '',
                  enabled: false,
                  connected: false,
                  message: '',
                };
              case 'score_storage':
                return { ready: false, choices: [] };
              case 'score_sources':
                return [];
              case 'score_snapshot':
                return new TextEncoder().encode(JSON.stringify({ scores })).buffer;
              case 'score_progress':
                return { scan: { phase: 'idle' }, calculation: { running: false, updates: [] } };
              case 'score_prioritize':
                return;
              case 'score_replays':
                return { available: [], warning: false };
              case 'music_collections':
                return [];
              case 'score_cancel_patterns':
                cancel?.();
                return;
              case 'score_patterns': {
                calls.push(args.analyze);
                if (failFirst && calls.length === 1) throw Error('private-marker');
                const report = {
                  total: 11,
                  version: 'fixture-v1',
                  communityVersion: '2026-12-13',
                  items,
                  gaps: items.some((item) => item.revision === hash(8))
                    ? []
                    : [[hash(8), 0, 'pending']],
                  missing: 1,
                  reused: 4,
                  abstained: 0,
                  cancelled: false,
                };
                if (!args.analyze) return report;
                callbacks.get(args.events.id)!({ index: 0, message: [5, 11] });
                if (++analyzeCount === 1) {
                  await new Promise<void>((resolve) => (cancel = resolve));
                  return { ...report, items: [], cancelled: true };
                }
                await new Promise<void>((resolve) =>
                  window.addEventListener('finish-analysis', () => resolve(), { once: true }),
                );
                items.push({
                  revision: hash(8),
                  source: 'estimated',
                  mode: 0,
                  tags: ['skillset/jumps', 'skillset/alt'],
                });
                return { ...report, gaps: [], missing: 0 };
              }
              default:
                throw Error('Unexpected command ' + command);
            }
          },
        },
      });
    },
    { base: sample()[0]!, failFirst },
  );
  await page.goto('http://127.0.0.1:4420/');
  await page.getByRole('link', { name: 'Open Score Explorer' }).click();
  await button(page, 'Open imported scores').click();
  await page.getByLabel('Player', { exact: true }).selectOption('name:aki');
}

for (const colorScheme of ['light', 'dark'] as const) {
  test(
    colorScheme + ' · graph respects player, mode, source and score filters',
    async ({ page }, testInfo) => {
      await openScores(page, colorScheme);
      const requests = () => page.evaluate(() => Reflect.get(window, 'patternCalls'));
      expect(await requests()).toEqual([]);
      const trigger = button(page, 'Gameplay tags');
      await trigger.click();
      const dialog = page.getByRole('dialog', { name: 'Gameplay tags' });
      const choice = dialog.getByLabel('Gameplay tag', { exact: true });
      await expect(choice).toHaveValue('skillset/jumps');
      expect(await requests()).toEqual([false]);
      await expect(
        dialog.getByRole('option', { name: 'Jumps · 4 maps · 3 community · 1 estimated' }),
      ).toHaveCount(1);
      const graph = dialog.getByRole('group', { name: 'Gameplay tag connections' });
      const coverage = dialog.getByRole('table', { name: 'Untagged maps by star rating' });
      await expect(coverage.getByRole('columnheader', { name: 'Unprocessed' })).toBeVisible();
      await expect(coverage.getByRole('row', { name: /2–<3 .* 1 1/ })).toHaveCount(1);
      await expect(coverage.getByRole('row', { name: 'Total 5 1 1' })).toHaveCount(1);
      await expect(graph.getByRole('button')).toHaveCount(8);
      const capture = async (name: string) => {
        await page.mouse.move(0, 0);
        await page.evaluate(() => document.fonts.ready);
        await page.screenshot({ path: testInfo.outputPath(name + '.png') });
      };
      await capture('standard');
      const result = await new AxeBuilder({ page })
        .include('[role=dialog]')
        .withTags(['wcag2a', 'wcag2aa', 'wcag21aa', 'wcag22aa'])
        .analyze();
      expect(
        result.violations.map((v) => [v.id, v.nodes.map((n) => [n.target, n.failureSummary])]),
      ).toEqual([]);
      const streams = graph.getByRole('button', { name: /Focus on Streams · 2 maps/ });
      await streams.focus();
      await streams.press('Enter');
      await expect(choice).toHaveValue('skillset/streams');
      await graph.getByRole('button', { name: /Focus on Jumps/ }).click();
      await dialog.getByLabel('Tag player').selectOption('name:noa');
      await expect(coverage).toHaveCount(0);
      await expect(dialog.getByRole('option', { name: /Jumps · 1 map · 1 community/ })).toHaveCount(
        1,
      );
      await dialog.getByLabel('Tag player').selectOption('name:aki');
      const mode = dialog.getByLabel('Tag mode');
      for (const [index, tag, name] of [
        ['1', 'tech/flow', 'taiko'],
        ['2', 'skillset/precision', 'catch'],
        ['3', 'style/chordjack', 'mania'],
      ] as const) {
        await mode.selectOption(index);
        await expect(choice).toHaveValue(tag);
        if (index === '1') {
          await expect(coverage.getByRole('columnheader', { name: 'Conversion' })).toBeVisible();
          await expect(coverage.getByRole('row', { name: 'Total 3 1 1' })).toHaveCount(1);
        } else await expect(coverage).toHaveCount(0);
        await expect(graph.getByRole('button')).toHaveCount(2);
        await capture(name);
      }
      await page.setViewportSize({ width: 375, height: 740 });
      await mode.selectOption('0');
      await expect(graph.getByRole('button')).toHaveCount(4);
      const region = dialog.getByRole('region', { name: 'Untagged maps by star rating' });
      await page.setViewportSize({ width: 300, height: 740 });
      await expect(region).toHaveAttribute('tabindex', '0');
      await region.focus();
      await region.press('ArrowRight');
      await expect.poll(() => region.evaluate((el) => el.scrollLeft)).toBeGreaterThan(0);
      await page.setViewportSize({ width: 375, height: 740 });
      expect(await dialog.evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0);
      await graph.scrollIntoViewIfNeeded();
      await capture('narrow');
      await page.setViewportSize({ width: 1440, height: 960 });
      await dialog.getByRole('checkbox', { name: 'Include estimates' }).click();
      await expect(
        dialog.getByRole('option', { name: 'Jumps · 3 maps · 3 community' }),
      ).toHaveCount(1);
      await button(page, 'Filter scores').click();
      await expect(trigger).toBeFocused();
      await expect(page.getByRole('article')).toHaveCount(4);
      await page.getByRole('searchbox').fill('Aurora');
      await expect(page.getByRole('article')).toHaveCount(2);
      await page
        .getByRole('button', { name: /Inspect Aurora/ })
        .first()
        .click();
      await expect(page.getByRole('dialog')).toContainText('Community tags');
      await page.keyboard.press('Escape');
      await page.getByRole('searchbox').fill('');
      await button(page, 'Remove Jumps · community only').click();
      await expect(page.getByRole('article')).toHaveCount(6);
      await trigger.click();
      await mode.selectOption('1');
      await expect(choice).toHaveValue('tech/flow');
      await button(page, 'Filter scores').click();
      await expect(page.getByRole('article')).toHaveCount(2);
      await expect(page.getByText('Converted Orbit', { exact: true })).toHaveCount(0);
      await page.getByRole('button', { name: /Inspect Orbit 5/ }).click();
      await expect(page.getByRole('dialog')).toContainText('Estimated tags');
      await page.keyboard.press('Escape');
      await button(page, 'Saved searches').click();
      await page.getByLabel('Search name').fill('Flow tags');
      await button(page, 'Save current search').click();
      await page.keyboard.press('Escape');
      await page.reload();
      if (!page.url().includes('#'))
        await page.getByRole('link', { name: 'Open Score Explorer' }).click();
      await button(page, 'Saved searches').click();
      await button(page, 'Flow tags').click();
      await expect(page.getByRole('article')).toHaveCount(2);
      await expect(page.getByLabel('Mode', { exact: true })).toHaveValue('1');
      expect(await requests()).toEqual([false]);
      await page.getByLabel('Mode', { exact: true }).selectOption('3');
      await expect(page.getByRole('button', { name: /Remove Flow/ })).toHaveCount(0);
    },
  );
}
test('failed lookup, progress, cancellation and successful retry', async ({ page }) => {
  await openScores(page, 'dark', true);
  await button(page, 'Gameplay tags').click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('alert')).toContainText('Could not load gameplay tags');
  await expect(dialog).not.toContainText('private-marker');
  await button(page, 'Try again').click();
  await button(page, 'Analyze local maps').click();
  await expect(dialog).toContainText('5 / 11 maps');
  await button(page, 'Cancel analysis').click();
  await expect(dialog).toContainText('Analysis stopped');
  await expect(dialog.getByRole('option', { name: /Jumps · 4 maps/ })).toHaveCount(1);
  await button(page, 'Analyze local maps').click();
  await page.keyboard.press('Escape');
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Open Score Explorer' }).click();
  await button(page, 'Progression').click();
  await button(page, 'Back to scores').click();
  await button(page, 'Analyzing tags…').click();
  await expect(dialog).toContainText('5 / 11 maps');
  await page.evaluate(() => window.dispatchEvent(new Event('finish-analysis')));
  await expect(dialog.getByRole('option', { name: /Jumps · 5 maps/ })).toHaveCount(1);
  await expect(dialog.getByRole('table', { name: 'Untagged maps by star rating' })).toHaveCount(0);
  await button(page, 'Filter scores').click();
  await expect(page.getByRole('article')).toHaveCount(6);
  await page.evaluate(() => window.dispatchEvent(new Event('peer-community-update')));
  await button(page, 'Gameplay tags').click();
  await expect(dialog.getByRole('option', { name: /Jumps · 4 maps/ })).toHaveCount(1);
  await page.keyboard.press('Escape');
  await expect(page.getByRole('article')).toHaveCount(5);
  expect(await page.evaluate(() => Reflect.get(window, 'patternCalls'))).toEqual([
    false,
    false,
    true,
    true,
    false,
  ]);
});
