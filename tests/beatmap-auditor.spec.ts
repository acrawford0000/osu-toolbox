import { test, expect, type Page } from '@playwright/test';
import { join } from 'node:path';
import type { Query, Summary, Finding, Kind, Copy } from '../modules/beatmap-auditor/src/desktop';

const port = process.env.AUDIT_TOOLBOX_PORT ?? '4420';
const click = (p: Page, name: string) => p.getByRole('button', { name, exact: true }).click();
const observed = new Date(2026, 11, 25, 14, 12).getTime();
function fixtureRows(): Finding[] {
  const samples = [
    ['Glass Harbor', 'Mira Vale', 'Expert', 'missing'],
    ['Paper Satellites', 'Lumen Park', 'Insane', 'matching'],
    ['Low Tide', 'Orra', 'Hard', 'unchecked'],
    ['Signal Bloom', 'Yori Lane', 'Normal', 'changed'],
    ['Daybreak Circuit', 'Northbound', 'Hyper', 'matching'],
    ['Echoes of a Quiet City', 'Arden Reef', 'Another', 'missing'],
    ['After the Rain', 'Nami Coast', 'Insane', 'unchecked'],
  ] as const;
  return Array.from({ length: 21 }, (_, i) => {
    const [name, artist, difficulty, category] = samples[i % 7]!;
    const kind: Kind = i >= 12 ? 'unchecked' : category;
    const title = i < 7 ? name : name + ' ' + i;
    const id = String(i);
    const source = kind === 'unchecked' ? 'lazer 1' : 'stable 1';
    const reasons = {
      missing: 'The indexed file was absent from its accessible folder.',
      changed: 'File contents differ from the indexed revision.',
      unchecked: 'The folder or file could not be accessed safely.',
      matching: 'The indexed revision was readable here.',
    };
    const copies: Copy[] = [
      {
        id,
        source,
        status: kind === 'matching' ? 'readable' : kind,
        reason: reasons[kind],
        checked: observed,
      },
    ];
    if (kind === 'matching' || kind === 'missing')
      copies.push({
        id: 's' + i,
        source: kind === 'matching' ? 'stable 1' : 'lazer 1',
        status: 'readable',
        reason: reasons.matching,
        checked: observed,
      });
    return {
      id,
      source,
      title,
      difficulty,
      artist,
      kind,
      copies,
      copyTotal: copies.length,
      copyOffset: 0,
      revision: (i + 137).toString(16).padStart(32, 'a'),
    };
  });
}
async function fixture(page: Page) {
  const state = {
    report: null as Summary | null,
    calls: [] as string[],
    token: 'index-1',
    sources: ['stable 1', 'lazer 1'],
    hold: false,
    fail: false,
    rows: fixtureRows(),
  };
  let release = () => {};
  await page.exposeFunction(
    'auditFixture',
    async (cmd: string, args: { query: Query; scope: string; target: string }) => {
      state.calls.push(cmd);
      if (cmd === 'auditor_state')
        return { token: state.token, sources: state.sources, report: state.report };
      if (cmd === 'auditor_progress') return [3, 21];
      if (cmd === 'auditor_cancel') {
        release();
        return;
      }
      if (cmd === 'beatmap_refresh') {
        state.report = null;
        state.token = 'index-2';
        return { warnings: 0 };
      }
      if (cmd === 'auditor_check') {
        if (state.hold) {
          await new Promise<void>((resolve) => {
            release = resolve;
          });
          state.hold = false;
          throw Error('Canceled');
        }
        if (state.fail) throw Error('Busy');
        if (args.target === 'unchecked')
          state.rows = state.rows.filter((r) => r.kind !== 'unchecked');
        else if (args.target) state.rows = state.rows.filter((r) => r.id !== args.target);
        state.report = {
          run: (state.report?.run ?? 0) + 1,
          time: observed,
          scope: args.scope,
          checked: 1248,
          unchecked: state.rows.filter((r) => r.kind === 'unchecked').length,
          unavailable: [],
        };
        return state.report;
      }
      if (cmd === 'auditor_page') {
        const q = args.query;
        const rows = state.rows.filter(
          (r) =>
            (!q.kind || r.kind === q.kind) &&
            (!q.source || r.source === q.source) &&
            [r.title, r.asset, ...r.copies.map((c) => c.affected)].some((text) =>
              text?.toLowerCase().includes(q.search.toLowerCase()),
            ),
        );
        return {
          total: rows.length,
          items: rows.slice(q.offset, q.offset + q.limit).map((r) => {
            const copyOffset = q.detail === r.id ? q.copyOffset : 0;
            return { ...r, copyOffset, copies: r.copies.slice(copyOffset, copyOffset + 16) };
          }),
        };
      }
      if (cmd === 'update_startup' || cmd === 'update_preferences')
        return { enabled: false, mode: 'manual', always: false, version: '0.1.0' };
      if (cmd === 'score_sources') return [];
      if (cmd === 'osu_api_status')
        return { connected: false, saved: false, enabled: false, clientId: '' };
      return null;
    },
  );
  await page.addInitScript(() => {
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: (cmd: string, args: unknown) =>
          (
            window as unknown as { auditFixture: (c: string, a: unknown) => Promise<unknown> }
          ).auditFixture(cmd, args ?? {}),
      },
    });
  });
  await page.goto('http://127.0.0.1:' + port + '/');
  await page.getByRole('link', { name: 'Open Beatmap Auditor' }).click();
  await expect(page.getByText('Check indexed files', { exact: true })).toBeVisible();
  return state;
}
async function shot(page: Page, name: string) {
  const folder = process.env.AUDIT_EVIDENCE;
  await page.evaluate(() => document.fonts.ready);
  expect(
    await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth),
  ).toBeTruthy();
  if (folder) await page.screenshot({ path: join(folder, name + '.png'), animations: 'disabled' });
}
test('load an empty index and recover an unchecked audio reference', async ({ page }) => {
  const state = await fixture(page);
  state.token = '';
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await expect(page.getByText('Refresh the library first')).toBeVisible();
  expect(state.calls).not.toContain('auditor_check');
  expect(state.calls).not.toContain('beatmap_refresh');
  await click(page, 'Refresh library');
  await page.getByRole('dialog').getByRole('button', { name: 'Refresh library' }).click();
  await expect(page.getByText('Check indexed files', { exact: true })).toBeVisible();
  const map = state.rows[0]!;
  state.rows = [
    {
      ...map,
      id: 'audio-unchecked-0',
      kind: 'unchecked',
      asset: 'Unresolved audio',
      copyTotal: 1,
      copies: [
        {
          ...map.copies[0]!,
          status: 'unchecked',
          affected: 'Glass Harbor · Expert · ' + map.revision,
          reason: 'The indexed audio reference could not be resolved or accessed safely.',
        },
      ],
    },
  ];
  await click(page, 'Check files');
  await page
    .getByRole('button', { name: /Inspect Glass Harbor .*Unresolved audio.*Unchecked/ })
    .click();
  await expect(page.getByText(/could not be resolved or accessed safely/)).toBeVisible();
  await click(page, 'Retry unchecked');
  await expect(page.getByText('No issues found in checked files')).toBeVisible();
});
for (const [source, asset] of [
  ['stable 1', 'harbor.ogg'],
  ['lazer 1', 'Store object ab1234567890…'],
] as const) {
  test(
    source + ' • load grouped audio, inspect every difficulty and recheck the asset',
    async ({ page }) => {
      const state = await fixture(page);
      const copies: Copy[] = Array.from({ length: 17 }, (_, i) => ({
        id: String(i + 21),
        source,
        status: 'audio',
        checked: observed,
        reason: 'The referenced audio was absent from its accessible folder.',
        affected: 'Glass Harbor · Level ' + (i + 1) + ' · ' + String(i + 1).padStart(32, 'a'),
      }));
      state.rows.push({
        ...state.rows[0]!,
        id: 'audio-21',
        asset,
        source,
        kind: 'audio',
        copies,
        copyTotal: 17,
      });
      await click(page, 'Check files');
      await page.getByLabel('Finding', { exact: true }).selectOption('audio');
      const search = page.getByRole('searchbox', { name: 'Search beatmaps' });
      await search.fill('Level 17');
      const trigger = page.getByRole('button', {
        name: /Inspect Glass Harbor .*17 difficulties.*Missing audio/,
      });
      await trigger.press('Enter');
      await expect(page.getByText(/Glass Harbor · Level 1 ·/)).toBeVisible();
      await expect(page.getByRole('button', { name: 'Recheck audio' })).toHaveCount(1);
      await shot(page, source + '-audio-list');
      await click(page, 'Next page');
      await expect(page.getByText(/Glass Harbor · Level 17 ·/)).toBeVisible();
      await click(page, 'Cards');
      await expect(page.getByText(/Glass Harbor · Level 17 ·/)).toBeVisible();
      await shot(page, source + '-audio-cards');
      await page.setViewportSize({ width: 540, height: 820 });
      await trigger.click();
      await expect(page.getByRole('dialog')).toBeVisible();
      await shot(page, source + '-audio-dialog');
      await click(page, 'Recheck audio');
      await expect(page.getByRole('dialog')).toHaveCount(0);
      await expect(page.getByText('No matching findings')).toBeVisible();
      await expect(search).toBeFocused();
      await expect(search).toHaveValue('Level 17');
      await expect(page.getByLabel('Finding', { exact: true })).toHaveValue('audio');
    },
  );
}
test('Japanese titles preserve selected audit evidence and flag ambiguous language', async ({
  page,
}) => {
  const state = await fixture(page);
  Object.assign(state.rows[0]!, {
    title: '中国',
    titleReading: 'chuugoku',
    titleRomanized: 'Zhongguo',
  });
  Object.assign(state.rows[1]!, {
    title: '東京 Москва',
    titleReading: 'partial',
    titleRomanized: 'ABC Москва',
  });
  await click(page, 'Check files');
  await page.getByRole('button', { name: /^Inspect 中国 ·/ }).click();
  const change = (newValue: string) =>
    page.evaluate(
      (newValue) =>
        window.dispatchEvent(
          new StorageEvent('storage', { key: 'osu-toolbox.japanese-song-titles', newValue }),
        ),
      newValue,
    );
  await change('supplied');
  await expect(page.getByRole('button', { name: /^Inspect Zhongguo ·/ })).toHaveAttribute(
    'aria-expanded',
    'true',
  );
  await change('estimated');
  await expect(page.getByRole('button', { name: /^Inspect chuugoku \(中国\) ·/ })).toHaveAttribute(
    'aria-expanded',
    'true',
  );
  await expect(page.getByRole('button', { name: /^Inspect 東京 Москва ·/ })).toBeVisible();
  await change('original');
  await expect(page.getByRole('button', { name: /^Inspect 中国 ·/ })).toHaveAttribute(
    'aria-expanded',
    'true',
  );
  expect(state.calls.filter((c) => c === 'auditor_check')).toHaveLength(1);
});

test('expandable findings, card view, keyboard, persistence and return', async ({ page }) => {
  const state = await fixture(page);
  expect(state.calls).not.toContain('auditor_check');
  const back = page.getByRole('link', { name: 'Back to Toolbox' });
  await expect(back).toHaveCount(1);
  const list = page.getByRole('button', { name: 'List', exact: true });
  const cards = page.getByRole('button', { name: 'Cards', exact: true });
  await expect(list).toHaveAttribute('aria-pressed', 'true');
  await click(page, 'Check files');
  const glass = page.getByRole('button', { name: /^Inspect Glass Harbor ·/ });
  await glass.press('Enter');
  await expect(page.getByText('The indexed revision was readable here.')).toBeVisible();
  await shot(page, 'toolbox-list');
  await cards.click();
  await expect(glass).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByText('File evidence')).toBeVisible();
  await shot(page, 'toolbox-cards');
  await list.click();
  await expect(glass).toHaveAttribute('aria-expanded', 'true');
  await glass.press('Escape');
  await expect(glass).toHaveAttribute('aria-expanded', 'false');
  await page.keyboard.press('/');
  const input = page.getByRole('searchbox', { name: 'Search beatmaps' });
  await expect(input).toBeFocused();
  await input.fill('Harbor');
  await page.getByLabel('Finding', { exact: true }).selectOption('missing');
  await page.getByLabel('Source', { exact: true }).selectOption('stable 1');
  const other = page.getByRole('button', { name: /^Inspect Glass Harbor 7 / });
  await other.click();
  await cards.click();
  await expect(other).toHaveAttribute('aria-pressed', 'true');
  await expect(input).toHaveValue('Harbor');
  await back.click();
  await page.getByRole('link', { name: 'Open Beatmap Auditor' }).click();
  await expect(other).toHaveAttribute('aria-pressed', 'true');
  await expect(other).toBeFocused();
  await click(page, 'Global Settings');
  await expect(page.getByRole('heading', { name: 'Global Settings', exact: true })).toBeVisible();
  await page.goBack();
  await expect(other).toBeFocused();
  await list.click();
  await expect(other).toHaveAttribute('aria-expanded', 'true');
  await click(page, 'Clear filters');
  await page.getByRole('button', { name: '2', exact: true }).click();
  await other.click();
  await cards.click();
  await expect(other).toBeInViewport();
  await expect(other).toHaveAttribute('aria-pressed', 'true');
  expect(state.calls.filter((c) => c === 'auditor_check')).toHaveLength(1);
  await page.reload();
  await expect(cards).toHaveAttribute('aria-pressed', 'true');
  await list.click();
  await page.reload();
  await expect(list).toHaveAttribute('aria-pressed', 'true');
  await page.setViewportSize({ width: 540, height: 820 });
  await glass.click();
  await shot(page, 'toolbox-compact-list');
  await page.evaluate(() => window.scrollTo(0, 0));
  await shot(page, 'toolbox-compact-header');
  await cards.click();
  await glass.click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await shot(page, 'toolbox-compact-cards');
  await page.keyboard.press('Escape');
  await expect(glass).toBeFocused();
  expect(state.calls).not.toContain('score_scan');
});
test('cancel, retry, recheck, publication and grant changes', async ({ page }) => {
  const state = await fixture(page);
  await click(page, 'Check files');
  await expect(page.getByText('Partial check')).toBeVisible();
  state.hold = true;
  await click(page, 'Check files');
  await click(page, 'Cancel');
  await expect(page.getByText(/Operation stopped/)).toBeVisible();
  state.fail = true;
  await click(page, 'Check files');
  await expect(page.getByRole('button', { name: 'Retry', exact: true })).toBeVisible();
  state.fail = false;
  await click(page, 'Retry');
  await click(page, 'Retry unchecked');
  await expect(page.getByText('Check complete', { exact: true })).toBeVisible();
  const glass = page.getByRole('button', { name: /^Inspect Glass Harbor ·/ });
  await glass.click();
  await page
    .getByRole('button', { name: /Recheck copy stable 1/ })
    .first()
    .click();
  await expect(glass).toHaveCount(0);
  await click(page, 'Refresh library');
  await page.getByRole('dialog').getByRole('button', { name: 'Refresh library' }).click();
  await expect(page.getByText(/Previous findings/)).toBeVisible();
  state.sources = [];
  state.token = '';
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await expect(page.getByText('Add a game folder')).toBeVisible();
});

test('compact resolution closes evidence, search limits recover, failed scope expires', async ({
  page,
}) => {
  const state = await fixture(page);
  await page.setViewportSize({ width: 800, height: 800 });
  await click(page, 'Check files');
  const input = page.getByRole('searchbox', { name: 'Search beatmaps' });
  await input.fill('word '.repeat(33));
  await expect(page.getByText(/Shorten the search/)).toBeVisible();
  await input.fill('');
  await page.getByLabel('Finding', { exact: true }).selectOption('missing');
  await click(page, 'Cards');
  const second = page.getByRole('button', { name: /^Inspect Echoes/ });
  await second.click();
  await page
    .getByRole('dialog')
    .getByRole('button', { name: /Recheck copy stable/ })
    .click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(second).toHaveCount(0);
  await expect(page.getByText(/previous finding is no longer/i)).toBeVisible();
  await expect(page.getByRole('button', { name: /^Inspect Glass Harbor 7 / })).toBeFocused();
  state.fail = true;
  await page.getByLabel('Check scope').selectOption('stable 1');
  await click(page, 'Check files');
  await expect(page.getByRole('button', { name: 'Retry', exact: true })).toBeVisible();
  state.report = null;
  state.token = 'index-2';
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await expect(page.getByText('Check indexed files', { exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Retry', exact: true })).toHaveCount(0);
});

test('invalid or blocked view storage keeps an operable session', async ({ page }) => {
  await fixture(page);
  await page.evaluate(() => localStorage.setItem('beatmap-auditor.view.v1', 'unknown'));
  await page.reload();
  await expect(page.getByRole('button', { name: 'List', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await page.evaluate(() => {
    Storage.prototype.setItem = () => {
      throw new Error('blocked');
    };
  });
  await click(page, 'Cards');
  await expect(page.getByText(/View preference unavailable/)).toBeVisible();
  await expect(page.getByRole('button', { name: 'Cards', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
});
