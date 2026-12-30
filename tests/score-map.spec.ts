import { atlasMetrics } from './atlas-metrics';
import { join } from 'node:path';
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';
import { sample } from '../modules/score-explorer/src/sample';
import type { PatternEntry, Score } from '../packages/score-queries/src';

const toolbox = 'http://127.0.0.1:4420/';
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const plot = (page: Page) => page.locator('canvas[aria-label="Score map"]');
const search = (page: Page) => page.getByRole('searchbox', { name: 'Search score map' });
const details = (page: Page) => page.getByRole('dialog', { name: 'Play details' });
const list = (page: Page) => page.getByRole('table', { name: 'Matching plays' });
const captures = process.env.SCORE_MAP_CAPTURE;

async function openScores(page: Page, colorScheme: 'light' | 'dark', dense = false) {
  await page.setViewportSize({ width: 1500, height: 960 });
  await page.emulateMedia({ colorScheme });
  await page.addInitScript(
    ({ base, dense }) => {
      // Keep revision order independent of import date, even for the large fixture.
      const hash = (n: number) =>
        n ? (Math.imul(n, 0x9e3779b1) >>> 0).toString(16).padStart(8, '0').repeat(4) : '';
      const items: PatternEntry[] = [];
      function snapshot() {
        // Keep the synthetic snapshot out of the renderer once it reaches the real score worker.
        const scores: Score[] = [];
        function add(revision: number, mode: number, title: string, patch: Partial<Score> = {}) {
          const i = scores.length;
          scores.push({
            ...base,
            id: 'play-' + i,
            player: 'Aki',
            title,
            artist: 'Kinu',
            difficulty: 'Beyond',
            mapper: 'Nori',
            titleRomanized: undefined,
            artistRomanized: undefined,
            mode,
            mapHash: hash(revision),
            sources: ['stable'],
            hasArtwork: false,
            date: new Date(Date.UTC(2026, 9, 18, 19, 36) - i * 600_000).toISOString(),
            rawScore: 987_654 - i,
            pp: 166.8,
            status: 'Ready',
            ...patch,
          });
        }
        // Three attempts, one linked copy, another player and a conversion of the same revision.
        add(1, 0, 'Afterglow', {
          pp: 308.4,
          sources: ['stable', 'lazer'],
          combo: 832,
          maxCombo: 940,
          n300: 916,
          n100: 18,
          accuracy: 98.61,
        });
        add(1, 0, 'Afterglow', { pp: 256.2 });
        add(1, 0, 'Afterglow', { pp: 190.8, source: 'lazer', sources: ['lazer'] });
        add(1, 0, 'Afterglow', { player: 'Noa' });
        add(1, 1, 'Afterglow');
        add(2, 1, 'Northbound', { player: 'Noa' });
        add(3, 2, 'Air Mail', {
          pp: 132.9,
          fc: true,
          ss: true,
          combo: 500,
          n300: 500,
          misses: 0,
          accuracy: 100,
          fcPp: null,
        });
        add(4, 3, 'Signal Path');
        add(5, 0, 'High Tide');
        add(0, 0, 'Cloud Bank', { pp: null, stars: null, fcPp: null, status: 'Missing map' });
        items.push(
          {
            revision: hash(1),
            mode: 0,
            source: 'community',
            tags: ['skillset/streams', 'tech/aim control'],
          },
          { revision: hash(2), mode: 1, source: 'estimated', tags: ['style/mono-heavy'] },
          { revision: hash(3), mode: 2, source: 'community', tags: ['skillset/precision'] },
          { revision: hash(4), mode: 3, source: 'community', tags: ['style/chordjack'] },
        );
        if (dense) {
          const traits = [
            [
              'skillset/jumps',
              'skillset/streams',
              'skillset/alt',
              'tech/slider tech',
              'tech/aim control',
              'skillset/precision',
              'skillset/reading',
              'skillset/speed',
              'streams/bursts',
              'streams/stamina',
              'streams/spaced streams',
              'tech/flow aim',
            ],
            ['style/mono-heavy', 'tech/rhythm', 'tech/drum rolls', 'tech/finishers'],
            ['skillset/precision', 'tech/wiggles', 'tech/flow'],
            [
              'style/chordjack',
              'style/handstream',
              'style/jumpstream',
              'style/long notes',
              'style/speedjack',
            ],
          ];
          const first = ['Starlit', 'Cold', 'Midnight', 'Glass', 'Sky', 'Silver', 'Deep', 'Lunar'];
          const last = ['Run', 'Air', 'Dream', 'House', 'Rail', 'Rain', 'Sea', 'Path', 'Tide'];
          for (let i = 0; scores.length < 61_206; i++) {
            const revision = i + 10;
            const mode = [0, 0, 0, 0, 0, 1, 2, 3, 3][i % 9]!;
            const tags = traits[mode]!;
            const n = Math.floor(i / 9);
            if (i % 13 !== 0) {
              items.push({
                revision: hash(revision),
                mode,
                source: i % 4 === 0 ? 'estimated' : 'community',
                tags: [tags[n % tags.length]!, tags[(n + 1) % tags.length]!],
              });
            }
            const title = first[i % first.length] + ' ' + last[n % last.length];
            for (let j = 0; j < 3 && scores.length < 61_206; j++) {
              const source = (i + j) % 4 === 0 ? 'lazer' : 'stable';
              add(revision, mode, title, {
                player: i % 7 === 0 ? 'Noa' : 'Aki',
                artist: ['Aoi', 'Kite', 'Meridian', 'Static Blue', 'Stratus'][i % 5]!,
                difficulty: ['Focus', 'Hard', 'Insane', 'Expert'][i % 4]!,
                source,
                sources: [source],
                gameplayLazer: source === 'lazer',
                pp: (2900 - ((i * 71 + j * 113) % 2800)) / 10,
                mods: [0, 8, 16, 64, 72, 576, 0][(i + j) % 7]!,
              });
            }
          }
        }
        return new TextEncoder().encode(JSON.stringify({ scores })).buffer;
      }
      Object.assign(window, {
        isTauri: true,
        __TAURI_INTERNALS__: {
          transformCallback: () => 1,
          unregisterCallback() {},
          async invoke(command: string, args: { analyze: boolean }) {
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
              case 'score_snapshot':
                return snapshot();
              case 'score_progress':
                return { scan: { phase: 'idle' }, calculation: { running: false, updates: [] } };
              case 'score_prioritize':
                return;
              case 'score_replays':
                return { available: [], warning: false };
              case 'music_collections':
                return [];
              case 'score_patterns': {
                if (args.analyze)
                  items.push({
                    revision: hash(5),
                    mode: 0,
                    source: 'estimated',
                    tags: ['skillset/alt'],
                  });
                const total = dense ? 20_404 : 5;
                const missing = args.analyze ? 0 : 1;
                return {
                  total,
                  version: 'fixture-v1',
                  communityVersion: '2026-12-13',
                  items,
                  missing,
                  converted: 1,
                  reused: 1,
                  abstained: total - items.length - missing,
                  cancelled: false,
                };
              }
              default:
                throw Error('Unexpected command ' + command);
            }
          },
        },
      });
    },
    { base: sample()[0]!, dense },
  );
  await page.goto(toolbox);
  await page.getByRole('link', { name: 'Open Score Explorer' }).click();
  await button(page, 'Open imported scores').click();
  await expect(button(page, 'Score map')).toBeVisible();
}

for (const colorScheme of ['light', 'dark'] as const) {
  test(
    'toolbox ' +
      colorScheme +
      ' · Score map keeps retries, selection and camera separate from Explore',
    async ({ page }) => {
      await openScores(page, colorScheme);
      const player = page.getByLabel('Player', { exact: true });
      const mode = page.getByLabel('Mode', { exact: true });
      const explore = page.getByRole('searchbox', { name: 'Search scores' });
      await player.selectOption('name:noa');
      await mode.selectOption('0');
      await explore.fill('Afterglow');
      await button(page, 'Filters').click();
      await page.getByLabel('Max stars').fill('12');
      await page.keyboard.press('Escape');
      await expect(page.getByRole('article')).toHaveCount(1);

      const retry = button(page, 'Retry list');
      const map = button(page, 'Score map');
      await retry.press('Tab');
      await expect(map).toBeFocused();
      expect((await map.boundingBox())!.y).toBeGreaterThan((await retry.boundingBox())!.y);
      await map.press('Enter');
      await expect(map).toHaveAttribute('aria-current', 'page');
      await expect(page.getByRole('heading', { name: 'Score map', level: 1 })).toBeVisible();
      await expect(page.getByText('10 plays', { exact: true })).toBeVisible();
      await expect(player).toHaveValue('');
      await expect(mode).toHaveValue('');
      await expect(search(page)).toHaveValue('');
      await expect(button(page, 'Map')).toHaveAttribute('aria-pressed', 'true');
      await button(page, 'Map').press('Tab');
      await expect(button(page, 'List')).toBeFocused();
      await page.keyboard.press('Tab');
      await expect(button(page, 'Back to scores')).toBeFocused();
      await search(page).press('Tab');
      await expect(player).toBeFocused();
      await page.keyboard.press('Tab');
      await expect(mode).toBeFocused();

      await search(page).fill('aim control');
      await expect(page.getByText('4 of 10 plays', { exact: true })).toBeVisible();
      await player.selectOption('name:aki');
      await mode.selectOption('0');
      await expect(page.getByText('3 of 10 plays', { exact: true })).toBeVisible();
      await button(page, 'List').click();
      const rows = list(page).getByRole('row');
      await expect(rows).toHaveCount(4);
      await rows
        .filter({ hasText: '190.8' })
        .getByRole('button', { name: /^Select / })
        .click();
      const selected = page.getByRole('article');
      await expect(selected).toContainText('190.8');
      await button(page, 'Map').click();
      await expect(selected).toContainText('190.8');
      await button(page, '3 attempts').click();
      const attempts = page.getByRole('table', { name: 'Attempts on this map' });
      await expect(attempts.getByRole('row')).toHaveCount(4);
      await attempts
        .getByRole('row')
        .filter({ hasText: '256.2' })
        .getByRole('button', { name: /^Select attempt / })
        .press('Enter');
      await expect(attempts).toBeHidden();
      await expect(button(page, '3 attempts')).toBeFocused();
      await expect(selected).toContainText('256.2');
      await button(page, 'Fit map').click();
      const zoom = page.getByRole('main').getByText(/^\d+%$/);
      await expect(zoom).toHaveText('100%');
      await button(page, 'Zoom in').click();
      await expect(zoom).not.toHaveText('100%');
      const level = await zoom.innerText();
      const marker = page.locator('[data-atlas-selection]');
      // Zoom centers the selection. Wait for the browser's layout as well
      // as the percentage label before measuring the drag in screen pixels.
      const box = (await plot(page).boundingBox())!;
      await expect
        .poll(async () => {
          const dot = await marker.boundingBox();
          return dot ? dot.x + dot.width / 2 : null;
        })
        .toBeCloseTo(box.x + box.width / 2, 0);
      const before = (await marker.boundingBox())!;
      await page.mouse.move(before.x, before.y);
      await page.mouse.down();
      await page.mouse.move(before.x + 80, before.y + 40, { steps: 6 });
      await page.mouse.up();
      // The selected marker is painted on the next animation frame after the final move.
      await expect.poll(async () => (await marker.boundingBox())?.x).toBeCloseTo(before.x + 80, 0);
      const panned = (await marker.boundingBox())!;
      await button(page, 'Play details').click();
      await expect(details(page)).toContainText('987,653 score');
      await expect(details(page)).toContainText('Community tags');
      const history = details(page).getByRole('table', { name: 'Attempt history' });
      await expect(history.getByRole('row').filter({ hasText: 'This play' })).toContainText(
        '256.2',
      );
      await page.goBack();
      await expect(details(page)).toBeHidden();
      await expect(button(page, 'Play details')).toBeFocused();
      await expect(zoom).toHaveText(level);
      await expect(selected).toContainText('256.2');
      await button(page, 'Back to scores').click();
      await expect(player).toHaveValue('name:noa');
      await expect(explore).toHaveValue('Afterglow');
      await expect(page.getByRole('article')).toHaveCount(1);
      await page.goBack();
      await expect(search(page)).toHaveValue('aim control');
      await expect(player).toHaveValue('name:aki');
      await expect(mode).toHaveValue('0');
      await expect(selected).toContainText('256.2');
      await expect(zoom).toHaveText(level);
      expect((await marker.boundingBox())!.x).toBeCloseTo(panned.x, 0);
      expect((await marker.boundingBox())!.y).toBeCloseTo(panned.y, 0);
      await button(page, 'Zoom out').press('Enter');
      await expect(zoom).toHaveText('100%');
      await expect(button(page, 'Zoom out')).toBeFocused();
      await button(page, 'List').click();
      await expect(
        rows.filter({ hasText: '256.2' }).getByRole('button', { name: /^Select / }),
      ).toHaveAttribute('aria-pressed', 'true');
    },
  );

  test(
    'toolbox ' +
      colorScheme +
      ' · Score map handles conversions, estimates, linked clients and missing maps',
    async ({ page }) => {
      await openScores(page, colorScheme);
      await button(page, 'Score map').click();
      await button(page, 'List').click();
      const rows = list(page).getByRole('row');
      await expect(rows).toHaveCount(11);
      const mode = page.getByLabel('Mode', { exact: true });
      for (const [value, title] of [
        ['2', 'Air Mail'],
        ['3', 'Signal Path'],
      ] as const) {
        await mode.selectOption(value);
        await expect(rows).toHaveCount(2);
        await expect(list(page)).toContainText(title);
      }
      await mode.selectOption('1');
      await expect(rows).toHaveCount(3);
      const estimates = page.getByRole('checkbox', { name: 'Include estimates' });
      await estimates.uncheck();
      await expect(rows).toHaveCount(3);
      const filters = button(page, 'Filters');
      const tag = page.getByLabel('Gameplay tag', { exact: true });
      await filters.click();
      await tag.selectOption('__untagged');
      await page.goBack();
      await expect(filters).toBeFocused();
      await expect(rows).toHaveCount(3);
      await estimates.check();
      await expect(rows).toHaveCount(2);
      await expect(list(page)).toContainText('Afterglow');
      await button(page, 'Play details').click();
      await expect(details(page)).toContainText('osu!taiko');
      await expect(details(page)).not.toContainText('Community tags');
      await page.keyboard.press('Escape');

      await filters.click();
      await tag.selectOption('');
      await page.keyboard.press('Escape');
      await mode.selectOption('');
      await search(page).fill('mono-heavy');
      await expect(rows).toHaveCount(2);
      await expect(list(page)).toContainText('Northbound');
      await button(page, 'Play details').click();
      await expect(details(page)).toContainText('Estimated tags');
      await page.keyboard.press('Escape');
      await search(page).fill('Cloud Bank');
      await expect(list(page)).toContainText('Cloud Bank');
      await button(page, 'Play details').click();
      await expect(details(page)).toContainText('This play has no map revision to match.');
      await expect(details(page)).toContainText('Missing map');
      await page.keyboard.press('Escape');

      await search(page).clear();
      await filters.click();
      const source = page.getByLabel('Source', { exact: true });
      await source.selectOption('lazer');
      await page.keyboard.press('Escape');
      await expect(rows).toHaveCount(3);
      await expect(list(page)).toContainText('308.4');
      await expect(list(page)).toContainText('190.8');
      await filters.click();
      await button(page, 'Reset filters').click();
      await page.keyboard.press('Escape');
      await expect(rows).toHaveCount(11);
      await search(page).fill('alt');
      await expect(page.getByText('0 of 10 plays', { exact: true })).toBeVisible();
      await button(page, 'Analyze local maps').click();
      await expect(rows).toHaveCount(2);
      await expect(list(page)).toContainText('High Tide');
    },
  );

  test(
    'toolbox ' + colorScheme + ' · Score map selects individual dots by keyboard and pointer',
    async ({ page }) => {
      await openScores(page, colorScheme);
      await button(page, 'Score map').click();
      const canvas = plot(page);
      const zoom = page.getByRole('main').getByText(/^\d+%$/);
      const marker = page.locator('[data-atlas-selection]');
      await expect(marker).toBeVisible();
      const help = button(page, 'About the score map');
      await help.click();
      await expect(page.getByRole('dialog', { name: 'About the score map' })).toContainText(
        'Community tags',
      );
      await page.goBack();
      await expect(help).toBeFocused();
      const result = await new AxeBuilder({ page })
        .withTags(['wcag2a', 'wcag2aa', 'wcag21aa', 'wcag22aa'])
        .analyze();
      expect(
        result.violations.map((v) => [v.id, v.nodes.map((n) => [n.target, n.failureSummary])]),
      ).toEqual([]);
      await canvas.press('+');
      await expect(zoom).not.toHaveText('100%');
      await canvas.press('Home');
      await expect(zoom).toHaveText('100%');
      await expect(page.getByRole('article')).toContainText('308.4');
      await page.evaluate(() => document.fonts.ready.then(() => true));
      // Let ResizeObserver settle the fitted view before recording a dot in a tight cluster.
      await canvas.click({ trial: true });
      const box = (await canvas.boundingBox())!;
      const dot = (await marker.boundingBox())!;
      await canvas.press('ArrowRight');
      await canvas.press('Enter');
      await expect(details(page)).toContainText('Hit judgments');
      await expect(details(page)).not.toContainText('987,654 score');
      await page.keyboard.press('Escape');
      await expect(canvas).toBeFocused();
      await button(page, 'Fit map').click();
      // Pick the previous play at its rendered position without assuming a particular layout.
      await canvas.click({
        position: {
          x: dot.x + dot.width / 2 - box.x,
          y: dot.y + dot.height / 2 - box.y,
        },
      });
      await expect(page.getByRole('article')).toContainText('308.4');
      await canvas.press('Enter');
      await expect(details(page)).toContainText('987,654 score');
      await expect(details(page)).toContainText('stable + lazer');
      await page.keyboard.press('Escape');
      const jump = page.getByLabel('Jump to region');
      const mania = jump.getByRole('option', { name: /osu!mania.*Chordjack/ });
      await jump.selectOption((await mania.getAttribute('value'))!);
      await expect(page.getByRole('article')).toContainText('Signal Path');
      await expect(zoom).not.toHaveText('100%');
      await page.setViewportSize({ width: 375, height: 740 });
      await expect
        .poll(() => page.evaluate(() => document.documentElement.scrollWidth))
        .toBeLessThanOrEqual(375);
      await button(page, 'Play details').scrollIntoViewIfNeeded();
      await expect(button(page, 'Play details')).toBeInViewport({ ratio: 1 });
    },
  );

  test(
    'toolbox ' + colorScheme + ' preserves Explore when Back leaves a scoped Retry list',
    async ({ page }) => {
      await openScores(page, colorScheme);
      const player = page.getByLabel('Player', { exact: true }),
        mode = page.getByLabel('Mode', { exact: true });
      const explore = page.getByRole('searchbox', { name: 'Search scores' });
      const retry = page.getByRole('button', { name: /^Retry list/ });
      const map = button(page, 'Score map');
      await player.selectOption('name:aki');
      await mode.selectOption('0');
      await explore.fill('Afterglow');
      await map.click();
      await search(page).fill('Northbound');
      await expect(page.getByRole('article')).toContainText('Northbound');
      const zoom = page.getByRole('main').getByText(/^\d+%$/);
      const chosenZoom = await zoom.innerText();
      await button(page, 'Pin for retry').click();
      await retry.click();
      await expect(player).toHaveValue('name:noa');
      await expect(mode).toHaveValue('1');
      await expect(button(page, 'Open play')).toBeVisible();
      await button(page, 'Back to scores').click();
      await expect(player).toHaveValue('name:aki');
      await expect(mode).toHaveValue('0');
      await expect(explore).toHaveValue('Afterglow');
      await page.goBack();
      await expect(player).toHaveValue('name:noa');
      await expect(mode).toHaveValue('1');
      await button(page, 'Back to scores').click();
      await expect(player).toHaveValue('name:aki');
      await expect(mode).toHaveValue('0');
      await expect(explore).toHaveValue('Afterglow');
      await map.click();
      await expect(search(page)).toHaveValue('Northbound');
      await expect(zoom).toHaveText(chosenZoom);
      await expect(button(page, 'Unpin from retry list')).toBeVisible();
    },
  );
}
// Opt into high-density review with SCORE_MAP_CAPTURE=../Score-map-actual.
// Keep timings diagnostic. Browser, graphics backend and hardware affect them.
if (captures)
  test('toolbox · navigate and capture 61,206 plays', async ({ page }) => {
    test.setTimeout(90_000);
    await openScores(page, 'dark', true);
    const capture = async (name: string) => {
      await page.mouse.move(0, 0);
      await page.evaluate(() => document.fonts.ready);
      await page.screenshot({ path: join(captures, 'toolbox-' + name + '.png') });
    };
    const start = performance.now();
    await button(page, 'Score map').click();
    await expect(plot(page)).toBeVisible({ timeout: 30_000 });
    await expect(page.getByText('61,206 plays', { exact: true })).toBeVisible();
    await expect(page.getByRole('article')).toContainText('308.4');
    const openMs = Math.round(performance.now() - start);
    await capture('A');
    const cdp = await page.context().newCDPSession(page);
    const heap = await cdp.send('Runtime.getHeapUsage');
    await cdp.detach();
    const box = (await plot(page).boundingBox())!;
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.down();
    const recording = await page.evaluateHandle(() => {
      const frames: number[] = [];
      function frame(t: number) {
        frames.push(t);
        id = requestAnimationFrame(frame);
      }
      let id = requestAnimationFrame(frame);
      return () => {
        cancelAnimationFrame(id);
        return frames
          .slice(1)
          .map((t, i) => t - frames[i]!)
          .sort((a, b) => a - b);
      };
    });
    await page.mouse.move(box.x + box.width * 0.7, box.y + box.height * 0.7, { steps: 45 });
    await page.mouse.up();
    const times = await recording.evaluate((stop) => stop());
    await recording.dispose();
    await button(page, 'Fit map').click();
    const zoom = page.getByRole('main').getByText(/^\d+%$/);
    for (let n = 0; n < 12 && parseInt(await zoom.innerText()) < 600; n++) {
      await button(page, 'Zoom in').click();
    }
    expect(parseInt(await zoom.innerText())).toBeGreaterThanOrEqual(600);
    await capture('Zoom');
    await button(page, '3 attempts').click();
    await expect(page.getByRole('table', { name: 'Attempts on this map' })).toBeVisible();
    await capture('Attempts');
    await page.keyboard.press('Escape');
    await button(page, 'List').click();
    const rows = list(page).getByRole('row');
    await expect(rows).toHaveCount(21);
    await capture('List');
    await button(page, 'Next page').click();
    await expect(page.getByText(/21–40 of 61,206/)).toBeVisible();
    await rows
      .nth(3)
      .getByRole('button', { name: /^Select / })
      .click();
    await button(page, 'Map').click();
    await plot(page).press('Enter');
    // Row 3 on page 2 is the 23rd newest play, regardless of repeated title or mods.
    await expect(details(page)).toContainText('987,632 score');
    await page.keyboard.press('Escape');
    await button(page, 'Fit map').click();
    await page.setViewportSize({ width: 375, height: 740 });
    await expect
      .poll(() => page.evaluate(() => document.documentElement.scrollWidth))
      .toBeLessThanOrEqual(375);
    await plot(page).scrollIntoViewIfNeeded();
    await capture('Narrow');
    await button(page, 'Play details').scrollIntoViewIfNeeded();
    await capture('NarrowSelection');
    await page.setViewportSize({ width: 1500, height: 960 });
    const region = page.getByLabel('Jump to region');
    const precision = region.getByRole('option', { name: /osu!standard.*Precision/ });
    await region.selectOption((await precision.getAttribute('value'))!);
    for (let i = 0; i < 4; i++) await button(page, 'Zoom in').click();
    const before = await zoom.innerText();
    const estimates = page.getByLabel('Include estimates');
    await estimates.uncheck();
    await expect(button(page, 'Analyze local maps')).toBeEnabled();
    await expect(page.locator('[data-atlas-selection]')).toBeInViewport();
    await expect(zoom).toHaveText(before);
    console.log('toolbox', {
      openMs,
      pageHeapMiB: Math.round(heap.usedSize / 1_048_576),
      panFrames: times.length,
      medianMs: times[Math.floor(times.length / 2)]?.toFixed(1),
      p95Ms: times[Math.floor(times.length * 0.95)]?.toFixed(1),
    });
  });

atlasMetrics('Score', async (page) => {
  await openScores(page, 'dark', true);
  await button(page, 'Score map').click();
  return plot(page);
});
