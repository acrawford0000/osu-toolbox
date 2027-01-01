import { expect, test, type BrowserContext, type Page } from '@playwright/test';
import { sample } from '../modules/score-explorer/src/sample';
const toolbox = 'http://127.0.0.1:4420/';
const explorer = toolbox + '#score-explorer';
const chart = toolbox + '#chart';
const button = (p: Page, name: string) => p.getByRole('button', { name, exact: true });

function deferredMirrorRequest() {
  let resolve!: () => void;
  const promise = new Promise<void>((done) => (resolve = done));
  return { promise, resolve };
}

const catalog = [
  { id: 'nekoha', label: 'Nekoha', limit: null },
  { id: 'osuDirect', label: 'osu.direct', limit: '120 req/min, 8 GiB/day' },
  { id: 'nerinyan', label: 'Nerinyan', limit: null },
  { id: 'sayobot', label: 'Sayobot', limit: null },
  { id: 'beatconnect', label: 'Beatconnect', limit: null },
  { id: 'osudl', label: 'osu!dl', limit: null },
  { id: 'catboy', label: 'catboy.best', limit: '60 downloads/min', testable: true },
  { id: 'hinamizawa', label: 'Hinamizawa', limit: null },
];
async function desktop(context: BrowserContext, installed = false) {
  const model = {
    mirrors: { fallback: true, providers: catalog.map(({ id }) => ({ id, enabled: true })) },
    mirrorWait: undefined as Promise<void> | undefined,
    probeError: '',
    username: '',
    failRead: false,
    failSave: false,
    peerBusy: false,
    interrupted: false,
    failScan: false,
    saved: false,
    extraInstallations: 0,
    ready: false,
    choices: false,
    changed: false,
    version: 1,
    savedPlay: false,
    japanese: false,
    installed,
    prefs: { mode: installed ? 'automatic' : 'manual', always: false, configured: false },
    calls: [] as { name: string; args: Record<string, unknown> }[],
  };
  await context.exposeFunction(
    'desktopTest',
    async (name: string, args: Record<string, unknown>) => {
      model.calls.push({ name, args });
      const stable = {
        id: 'stable1',
        kind: 'stable',
        path: 'T:/Games/osu!',
        available: true,
        customSongs: false,
        songsPath: null,
      };
      switch (name) {
        case 'test_beatmap_mirror':
          await model.mirrorWait;
          if (model.probeError) throw model.probeError;
          return;
        case 'beatmap_mirrors': {
          const change = args.change as {
            previous: typeof model.mirrors;
            next: typeof model.mirrors;
          } | null;
          const settings = model.mirrors;
          await model.mirrorWait;
          if (change) {
            if (JSON.stringify(change.previous) !== JSON.stringify(model.mirrors))
              throw 'Beatmap mirrors changed in another window. Close and reopen to review them.';
            if (model.failSave) throw Error('Cannot save now');
            model.mirrors = change.next;
          } else if (model.failRead) throw Error('Cannot read now');
          return { catalog, settings: change?.next ?? settings };
        }
        case 'plugin:event|listen':
          return 11;
        case 'plugin:event|unlisten':
          return;
        case 'performance_preferences':
          return null;
        case 'save_performance_preferences':
          return;
        case 'performance_sample':
          return { hostBytes: 128 * 1048576, hostCpu: 4.2 };
        case 'default_username':
          if (model.failRead) throw Error('Unavailable');
          return model.username;
        case 'save_default_username':
          if (model.failSave) throw Error('Busy');
          if (args.expected !== model.username) return model.username;
          model.username = String(args.username);
          return null;
        case 'osu_api_status':
          return { connected: false, enabled: false, saved: false, clientId: '', message: '' };
        case 'score_storage':
          return {
            ready: model.ready,
            choices: model.choices
              ? [
                  { source: 0, token: 'first', plays: 23 },
                  { source: 1, token: 'second', plays: 41 },
                ]
              : [],
          };
        case 'score_adopt':
          model.ready = true;
          model.choices = false;
          return;
        case 'score_update':
          if (!model.saved || model.choices || model.interrupted || model.peerBusy) return null;
          if (!model.ready && !model.savedPlay) return null;
          if (!args.maintenance && model.savedPlay) {
            model.ready = true;
            model.savedPlay = false;
            model.version++;
            return { skipped: false, newScores: 1, errors: [] };
          }
          return { skipped: true, newScores: 0, errors: [] };
        case 'music_revision':
          return null;
        case 'score_scan':
          if (model.failScan) {
            model.failScan = false;
            throw Error('Writer busy');
          }
          model.interrupted = false;
          model.version++;
          return {
            cancelled: false,
            completed: 1,
            skippedFolders: 0,
            newScores: 1,
            errors: [],
            elapsedMs: 24,
            unchanged: 12,
            calculated: 1,
          };
        case 'score_progress':
          return {
            peerBusy: model.peerBusy,
            scan: { phase: model.interrupted ? 'interrupted' : 'idle' },
            calculation: { running: false, updates: [] },
            changed: model.changed,
          };
        case 'score_snapshot':
          model.changed = false;
          if (model.japanese)
            return {
              scores: [
                {
                  ...sample()[4]!,
                  title: '千本桜',
                  titleRomanized: '千本桜',
                  mapHash: 'a'.repeat(32),
                  hasArtwork: false,
                },
              ],
              titleReadings: { 千本桜: 'senbonzakura' },
            };
          return [
            {
              ...sample()[4]!,
              title: 'Imported play ' + model.version,
              mapHash: 'a'.repeat(32),
              hasArtwork: false,
            },
          ];
        case 'score_prioritize':
          return;
        case 'score_replays':
          return { available: [], warning: false };
        case 'score_sources':
          return model.saved
            ? [
                stable,
                ...Array.from({ length: model.extraInstallations }, (_, i) => ({
                  ...stable,
                  id: 'lazer' + i,
                  kind: 'lazer',
                  path: 'T:/Games/lazer ' + (i + 1),
                })),
              ]
            : [];
        case 'score_detect_sources':
          return [{ ...stable, added: model.saved }];
        case 'score_add_detected':
          model.saved = true;
          return true;
        case 'score_remove_source':
          model.saved = false;
          return;
        case 'update_startup':
          return {
            ...model.prefs,
            installed: model.installed,
            enabled: true,
            version: '0.1.0',
            release: null,
            warning: null,
          };
        case 'update_preferences':
          return model.prefs;
        case 'save_update_preferences':
          model.prefs = { mode: String(args.mode), always: !!args.always, configured: true };
          return;
        case 'check_update':
          return { version: '0.2.0', ready: false, notes: 'A verified release.' };
        case 'download_update':
          return args.automatic
            ? null
            : { version: '0.2.0', ready: true, notes: 'A verified release.' };
        case 'schedule_update':
        case 'discard_update':
        case 'restart_and_update':
          return;
        case 'chart_players':
          return [];
        default:
          throw Error('Unexpected desktop command ' + name);
      }
    },
  );
  await context.addInitScript(() => {
    const api = window as unknown as {
      desktopTest: (cmd: string, args: unknown) => Promise<unknown>;
      notify: (e: unknown) => void;
    };
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        transformCallback: (callback: (e: unknown) => void) => {
          api.notify = callback;
          return 4;
        },
        async invoke(cmd: string, args: unknown) {
          const result = await api.desktopTest(cmd, args ?? {});
          return cmd === 'score_snapshot'
            ? new TextEncoder().encode(
                JSON.stringify(Array.isArray(result) ? { scores: result } : result),
              ).buffer
            : result;
        },
      },
    });
  });
  return model;
}

test('Toolbox keeps mirror edits local until saved and restores keyboard focus', async ({
  context,
  page,
}, info) => {
  const model = await desktop(context);
  await page.goto(toolbox + '#api');
  const trigger = button(page, 'Beatmap mirrors');
  const calls = () => model.calls.filter((c) => c.name === 'beatmap_mirrors');
  const dialog = page.getByRole('dialog', { name: 'Beatmap mirrors' });
  const source = (name: string) => dialog.getByRole('checkbox', { name, exact: true });
  const fallback = source('Try other enabled mirrors in order');
  const original = structuredClone(model.mirrors);
  await trigger.press('Enter');
  await expect(dialog.getByText(/First choice · Nekoha/)).toBeVisible();
  await expect(dialog.getByText('120 req/min, 8 GiB/day')).toBeVisible();
  await expect(button(page, 'Save mirrors')).toBeDisabled();
  await button(page, 'Move osu.direct up').press('Enter');
  await expect(button(page, 'Move osu.direct down')).toBeFocused();
  await expect(dialog.getByText(/First choice · osu.direct/)).toBeVisible();
  await fallback.press('Space');
  await expect(dialog.getByText(/Only source · osu.direct/)).toBeVisible();
  await source('Nekoha').press('Space');
  await page.screenshot({ path: info.outputPath('mirror-order.png'), animations: 'disabled' });
  await page.keyboard.press('Escape');
  await expect(trigger).toBeFocused();
  expect(calls()).toHaveLength(1);
  await page.setViewportSize({ width: 320, height: 720 });
  await trigger.press('Enter');
  await expect(fallback).toBeChecked();
  await expect(source('Nekoha')).toBeChecked();
  await button(page, 'Move Nerinyan up').press('Enter');
  await expect(button(page, 'Move Nerinyan up')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(button(page, 'Move Nerinyan down')).toBeFocused();
  for (const { label } of catalog) await source(label).press('Space');
  await button(page, 'Save mirrors').focus();
  await expect(dialog.getByText(/All mirrors are off/)).toBeInViewport({ ratio: 1 });
  expect(await dialog.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  await page.screenshot({ path: info.outputPath('mirror-off.png'), animations: 'disabled' });
  await source('Nerinyan').press('Space');
  await fallback.press('Space');
  const save = button(page, 'Save mirrors');
  model.failSave = true;
  await save.press('Enter');
  await expect(dialog.getByRole('alert')).toContainText(/save/i);
  await expect(dialog.getByRole('alert')).toBeInViewport({ ratio: 1 });
  await expect(save).toBeInViewport({ ratio: 1 });
  await expect(source('Nekoha')).not.toBeChecked();
  expect(model.mirrors).toEqual(original);
  model.failSave = false;
  const pending = deferredMirrorRequest();
  model.mirrorWait = pending.promise;
  await save.press('Enter');
  await expect(button(page, 'Saving…')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(dialog).toBeVisible();
  pending.resolve();
  await expect(trigger).toBeFocused();
  expect(calls().at(-1)?.args).toEqual({ change: { previous: original, next: model.mirrors } });
  expect(model.mirrors).toEqual({
    fallback: false,
    providers: [
      { id: 'nerinyan', enabled: true },
      { id: 'nekoha', enabled: false },
      { id: 'osuDirect', enabled: false },
      ...catalog.slice(3).map(({ id }) => ({ id, enabled: false })),
    ],
  });
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Global Settings' }).click();
  await trigger.click();
  await expect(dialog.getByText(/Only source · Nerinyan/)).toBeVisible();
  await button(page, 'Cancel').click();
  await expect(trigger).toBeFocused();
});

test('Toolbox checks one supported mirror only on request without saving changes', async ({
  context,
  page,
}) => {
  const model = await desktop(context);
  const checks = () => model.calls.filter((c) => c.name === 'test_beatmap_mirror');
  await page.goto(toolbox + '#api');
  await button(page, 'Beatmap mirrors').click();
  const check = button(page, 'Test connection to catboy.best');
  await expect(page.getByRole('button', { name: /^Test connection to / })).toHaveCount(1);
  const enabled = page.getByRole('checkbox', { name: 'catboy.best' });
  await enabled.press('Space');
  await expect(check).toBeDisabled();
  await enabled.press('Space');
  expect(checks()).toHaveLength(0);
  model.probeError = 'Mirror rate limit reached. Try again later.';
  await check.press('Enter');
  await expect(page.getByText(/Mirror rate limit reached/)).toBeVisible();
  await expect(check).toBeFocused();
  model.probeError = '';
  const pending = deferredMirrorRequest();
  model.mirrorWait = pending.promise;
  await check.press('Enter');
  await expect(page.getByText('Checking catboy.best…')).toBeVisible();
  await page.keyboard.press('Enter');
  pending.resolve();
  await expect(page.getByText(/catboy.best is reachable/)).toBeVisible();
  await expect(button(page, 'Save mirrors')).toBeDisabled();
  expect(checks().map((c) => c.args)).toEqual([
    { probe: { id: 'catboy' } },
    { probe: { id: 'catboy' } },
  ]);
});

test('Toolbox retries mirror reads and ignores a late result after closing', async ({
  context,
  page,
}) => {
  const model = await desktop(context);
  await page.goto(toolbox + '#api');
  const trigger = button(page, 'Beatmap mirrors');
  const pending = deferredMirrorRequest();
  model.mirrorWait = pending.promise;
  await trigger.click();
  await expect.poll(() => model.calls.some((c) => c.name === 'beatmap_mirrors')).toBe(true);
  await page.keyboard.press('Escape');
  await expect(trigger).toBeFocused();
  model.mirrorWait = undefined;
  model.failRead = true;
  await trigger.click();
  await expect(button(page, 'Retry')).toBeVisible();
  model.failRead = false;
  model.mirrors = { ...model.mirrors, fallback: false };
  await button(page, 'Retry').click();
  const latest = page.getByText(/Only source · Nekoha/);
  await expect(latest).toBeVisible();
  pending.resolve();
  await button(page, 'Move osu.direct up').click();
  await expect(page.getByText(/Only source · osu.direct/)).toBeVisible();
  model.mirrors = { ...model.mirrors, fallback: true };
  await button(page, 'Save mirrors').click();
  await expect(page.getByRole('dialog').getByRole('alert')).toContainText('another window');
  await expect(page.getByText(/Only source · osu.direct/)).toBeVisible();
  await button(page, 'Cancel').click();
  await trigger.click();
  await expect(page.getByText(/First choice · Nekoha/)).toBeVisible();
});

for (const [host, url, entry] of [
  ['Toolbox', toolbox + '#api', ''],
  ['Chart', chart, 'Settings'],
  ['Score Explorer', explorer, 'Library & settings'],
] as const) {
  test(
    host + ' groups settings in four cards and stacks them in reading order',
    async ({ context, page }, info) => {
      const model = await desktop(context);
      model.saved = true;
      model.extraInstallations = 3;
      await page.setViewportSize({ width: 1920, height: 1040 });
      await page.goto(url);
      if (entry) await button(page, entry).click();
      await expect(button(page, 'Remove installation 4')).toBeVisible();
      await expect(page.getByLabel('Default osu! username', { exact: true })).toBeEnabled();
      await expect(page.getByLabel('Client secret')).toBeEnabled();
      const overlay = page.getByRole('checkbox', { name: 'Show performance overlay' });
      await expect(overlay).toBeInViewport({ ratio: 1 });
      await expect(button(page, 'Start recording')).toBeInViewport({ ratio: 1 });
      expect(await page.evaluate(() => window.scrollY)).toBe(0);
      const headings = [
        'Game installations',
        'Default player',
        'osu! API connection',
        'App updates',
        'Performance',
      ].map((name) => page.getByRole('heading', { name, exact: true }));
      const positions = () =>
        Promise.all(
          headings.map((h) =>
            h.evaluate((el) => {
              const { x, y, right, bottom } = el.getBoundingClientRect();
              return { x, y, right, bottom };
            }),
          ),
        );
      const [folders, player, api, updates, performance] = await positions();
      expect(folders!.right).toBeLessThan(player!.x);
      expect(player!.x).toBe(api!.x);
      expect(player!.bottom).toBeLessThan(api!.y);
      expect(api!.bottom).toBeLessThan(performance!.y);
      expect(folders!.x).toBe(updates!.x);
      expect(player!.x).toBe(performance!.x);
      expect(Math.abs(folders!.y - player!.y)).toBeLessThan(8);
      expect(Math.abs(updates!.y - performance!.y)).toBeLessThan(8);
      if (!entry) {
        const home = await page.getByLabel('Home layout').boundingBox();
        expect(home!.y + home!.height).toBeLessThan(folders!.y);
      }
      await page.screenshot({ path: info.outputPath('four-installations.png') });

      await page.setViewportSize({ width: 320, height: 720 });
      const stacked = await positions();
      for (const [i, section] of stacked.entries()) {
        expect(section.x).toBe(stacked[0]!.x);
        if (i) expect(section.y).toBeGreaterThan(stacked[i - 1]!.bottom);
      }
      await button(page, 'Customize overlay').click();
      await expect(page.getByText('Visible metrics')).toBeVisible();
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
        320,
      );
      await page.screenshot({ path: info.outputPath('stacked.png'), fullPage: true });
    },
  );

  test(
    host + ' shows Performance before scrolling with a configured installation',
    async ({ context, page }) => {
      const model = await desktop(context);
      model.saved = true;
      for (const [width, height] of [
        [1280, 720],
        [1200, 860],
        [1920, 1080],
      ] as const) {
        await page.setViewportSize({ width, height });
        await page.goto(url);
        if (entry) await button(page, entry).click();
        await expect(button(page, 'Remove installation 1')).toBeVisible();
        await expect(page.getByLabel('Default osu! username', { exact: true })).toBeEnabled();
        const overlay = page.getByRole('checkbox', { name: 'Show performance overlay' });
        await expect(
          page.getByRole('heading', { name: 'Performance', exact: true }),
        ).toBeInViewport({
          ratio: 1,
        });
        await expect(overlay).toBeInViewport({ ratio: 1 });
        await expect(page.getByText('Show performance overlay', { exact: true })).toBeInViewport({
          ratio: 1,
        });
        await overlay.press('Space');
        await expect(overlay).toBeChecked();
        await expect(overlay).toBeFocused();
        await page.keyboard.press('Space');
        await expect(overlay).not.toBeChecked();
        await page.keyboard.press('Tab');
        await expect(button(page, 'Customize overlay')).toBeFocused();
      }
    },
  );
}

test('player and API forms keep independent drafts and submit actions', async ({
  context,
  page,
}) => {
  const model = await desktop(context);
  await page.goto(toolbox + '#api');
  const player = page.getByLabel('Default osu! username', { exact: true });
  const client = page.getByLabel('Client ID', { exact: true });
  await player.fill('PlayerOne');
  await client.fill('invalid');
  await client.press('Enter');
  await expect(client).toHaveAttribute('aria-invalid', 'true');
  await expect(player).toHaveValue('PlayerOne');
  expect(model.username).toBe('');
  await player.press('Enter');
  await expect(page.getByText('Username saved.')).toBeVisible();
  expect(model.username).toBe('PlayerOne');
  await expect(client).toHaveValue('invalid');
  await expect(client).toHaveAttribute('aria-invalid', 'true');
  expect(model.calls.some((call) => call.name === 'osu_api_connect')).toBe(false);
});

test('one installation editor works from Global Settings, Chart and Explorer without loading scores', async ({
  context,
  page,
}) => {
  const model = await desktop(context);
  await page.goto(toolbox + '#api');
  await expect(page.getByRole('heading', { name: 'Global Settings' })).toBeVisible();
  await button(page, 'Detect installations').click();
  await button(page, 'Add osu!stable installation 1').click();
  await expect(button(page, 'Remove installation 1')).toBeVisible();
  const explorerWindow = await context.newPage();
  await explorerWindow.goto(explorer);
  await button(explorerWindow, 'Library & settings').click();
  await expect(explorerWindow.getByText('T:/Games/osu!')).toBeVisible();
  await expect(button(explorerWindow, 'Scan scores')).toBeVisible();
  const other = await context.newPage();
  await other.goto(chart);
  await button(other, 'Settings').click();
  await expect(other.getByText('T:/Games/osu!')).toBeVisible();
  await expect(button(other, 'Scan scores')).toHaveCount(0);
  await button(explorerWindow, 'Remove installation 1').click();
  await explorerWindow
    .getByRole('dialog')
    .getByRole('button', { name: 'Remove', exact: true })
    .click();
  await expect(explorerWindow.getByText('No installations selected.')).toBeVisible();
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await expect(button(page, 'Remove installation 1')).toHaveCount(0);
  expect(
    model.calls.filter((c) =>
      ['score_snapshot', 'score_scan', 'score_import_file'].includes(c.name),
    ),
  ).toEqual([]);
});

test('Japanese titles update an open Score Explorer without a new snapshot or scan', async ({
  page,
  context,
}) => {
  const model = await desktop(context);
  model.saved = model.ready = model.japanese = true;
  await page.goto(explorer);
  await expect(page.getByText('千本桜', { exact: true }).first()).toBeVisible();
  const settings = await context.newPage();
  await settings.goto(toolbox + '#api');
  const titleMode = settings.getByRole('combobox', { name: 'Japanese song titles' });
  await titleMode.selectOption('supplied');
  await expect(page.getByText('千本桜', { exact: true }).first()).toBeVisible();
  await titleMode.selectOption('estimated');
  await expect(page.getByText('senbonzakura (千本桜)', { exact: true }).first()).toBeVisible();
  await titleMode.selectOption('original');
  await expect(page.getByText('千本桜', { exact: true }).first()).toBeVisible();
  expect(model.calls.filter((call) => call.name === 'score_snapshot')).toHaveLength(1);
  expect(model.calls.some((call) => call.name === 'score_scan')).toBe(false);
});

test('a second Toolbox window opens copied scores and follows a same-count change', async ({
  context,
  page,
}) => {
  const model = await desktop(context);
  model.choices = true;
  await page.goto(explorer);
  await expect(page.getByText(/Standalone Score Explorer · 41\s+plays/)).toBeVisible();
  expect(model.calls.some((c) => c.name === 'score_snapshot')).toBe(false);
  await button(page, 'Copy Score Explorer history').click();
  await expect(page.getByText('Imported play 1').first()).toBeVisible();
  const second = await context.newPage();
  await second.goto(explorer);
  await expect(second.getByText('Imported play 1').first()).toBeVisible();
  await page.close();
  model.version = 2;
  model.changed = true;
  await second.evaluate(() => window.dispatchEvent(new Event('focus')));
  await expect(second.getByText('Imported play 2').first()).toBeVisible();
  expect(model.calls.filter((c) => c.name === 'score_adopt').map((c) => c.args)).toEqual([
    { token: 'second' },
  ]);
  expect(model.calls.some((c) => c.name === 'score_scan')).toBe(false);
});

test('portable defaults to manual and shares Notify with a newly opened second window', async ({
  context,
  page,
}) => {
  const model = await desktop(context);
  await page.goto(toolbox + '#api');
  await expect(page.getByLabel('Update mode')).toHaveValue('manual');
  expect(model.calls.some((c) => c.name === 'check_update')).toBe(false);
  await page.getByLabel('Update mode').selectOption('notify');
  await expect(button(page, 'Get portable archive')).toBeVisible();
  const other = await context.newPage();
  await other.goto(explorer);
  await expect(button(other, 'Get portable archive')).toBeVisible();
  await button(other, 'Later').click();
  await button(other, 'Library & settings').click();
  await expect(other.getByLabel('Update mode')).toHaveValue('notify');
  await other.getByLabel('Update mode').selectOption('manual');
  await expect.poll(() => model.prefs.mode).toBe('manual');
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await expect(page.getByLabel('Update mode')).toHaveValue('manual');
  expect(model.calls.some((c) => c.name === 'download_update')).toBe(false);
});

test('installed first-run, metered download, explicit close choice, blocked restart and dismissal', async ({
  context,
  page,
}) => {
  const model = await desktop(context, true);
  await page.goto(toolbox);
  await expect(button(page, 'Got it')).toBeVisible();
  expect(model.calls.some((c) => c.name === 'check_update')).toBe(false);
  await button(page, 'Got it').click();
  await expect(page.getByText(/connection is metered/)).toBeVisible();
  await button(page, 'Download update').click();
  await page.getByText('Remember my choice').click();
  await button(page, 'Update when I close').click();
  await expect(button(page, 'Skip this close')).toBeVisible();
  expect(model.prefs.always).toBe(true);
  await button(page, 'Restart and update').click();
  await page.evaluate(() => Reflect.get(window, 'notify')({ payload: 'Finish the scan.' }));
  await expect(page.getByRole('alert')).toContainText('close now without updating');
  await button(page, 'Later').click();
  await expect(button(page, 'Restart and update')).toHaveCount(0);
  expect(
    model.calls.filter((c) => c.name === 'download_update').map((c) => c.args.automatic),
  ).toEqual([true, false]);
});

test('cold Score Explorer reopens cached scores and checks saved installs', async ({
  context,
  page,
}) => {
  const model = await desktop(context);
  model.saved = model.ready = true;
  await page.addInitScript(() => localStorage.setItem('osu-toolbox.explorer.v1.managed', 'no'));
  await page.goto(explorer);
  await expect(page.getByText('Imported play 1').first()).toBeVisible();
  await button(page, 'Library & settings').click();
  await button(page, 'Close library').click();
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await expect(page.getByText('Library closed')).toBeVisible();
  model.savedPlay = true;
  await page.reload();
  await expect(page.getByText('Imported play 2').first()).toBeVisible();
  await expect(button(page, 'Import scores')).toHaveCount(0);
  expect(
    model.calls.some((c) => c.name === 'score_scan' || c.name === 'score_detect_sources'),
  ).toBe(false);
});

test('entering Score Explorer checks existing folders even when Toolbox started earlier', async ({
  context,
  page,
}) => {
  const model = await desktop(context);
  model.saved = true;
  await page.goto(toolbox);
  await expect.poll(() => model.calls.some((c) => c.name === 'score_update')).toBe(true);
  model.savedPlay = true;
  await page.getByRole('link', { name: 'Open Score Explorer' }).click();
  await expect(page.getByText('No saved scores')).toBeVisible();
  await expect(page.getByText('Where is osu! installed?')).toHaveCount(0);
  await expect(page.getByText('Imported play 2').first()).toBeVisible();
  expect(model.calls.some((c) => c.name === 'score_scan')).toBe(false);
});

test('first launch asks for folders and imports after approval without a manual scan', async ({
  context,
  page,
}) => {
  const model = await desktop(context);
  await page.goto(explorer);
  await expect(page.getByText('Where is osu! installed?')).toBeVisible();
  await button(page, 'Import scores').click();
  await button(page, 'Detect installations').click();
  await expect.poll(() => model.calls.some((c) => c.name === 'score_update')).toBe(true);
  expect(model.ready).toBe(false);
  model.savedPlay = true;
  await button(page, 'Add osu!stable installation 1').click();
  await expect.poll(() => model.ready).toBe(true);
  await button(page, 'Back to scores').click();
  await expect(page.getByText('Imported play 2').first()).toBeVisible();
  expect(model.calls.some((c) => c.name === 'score_scan')).toBe(false);
});

test('Toolbox checks on startup and return, coalesces events and exposes repair', async ({
  context,
  page,
}) => {
  const model = await desktop(context);
  model.saved = model.ready = true;
  await page.goto(toolbox + '#api');
  const checks = () => model.calls.filter((c) => c.name === 'score_update' && !c.args.maintenance);
  await expect.poll(() => checks().length).toBe(1);
  await button(page, 'Scan scores').click();
  await expect(page.getByText(/12 unchanged/)).toBeVisible();
  await button(page, 'Force rescan').click();
  await expect
    .poll(() => model.calls.filter((c) => c.name === 'score_scan').map((c) => c.args.mode))
    .toEqual(['incremental', 'force']);
  model.savedPlay = true;
  const previous = model.version;
  await page.evaluate(() => {
    window.dispatchEvent(new Event('focus'));
    window.dispatchEvent(new Event('focus'));
    document.dispatchEvent(new Event('visibilitychange'));
  });
  await expect.poll(() => model.version).toBe(previous + 1);
  expect(checks()).toHaveLength(2);
});

test('a busy peer leaves results readable and retry keeps the interrupted scan mode', async ({
  context,
  page,
}) => {
  const model = await desktop(context);
  model.saved = model.ready = model.peerBusy = true;
  await page.goto(explorer);
  await expect(page.getByText(/Another Toolbox app is updating/)).toBeVisible();
  await expect(page.getByText('Imported play 1').first()).toBeVisible();
  model.peerBusy = false;
  model.interrupted = model.failScan = true;
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await button(page, 'Resume scan').click();
  await button(page, 'Try again').click();
  await expect(page.getByText('Imported play 2').first()).toBeVisible();
  expect(model.calls.filter((c) => c.name === 'score_scan').map((c) => c.args.mode)).toEqual([
    'resume',
    'resume',
  ]);
});

test('default username persists offline across Toolbox, Explorer and Chart without linking', async ({
  context,
  page,
}, info) => {
  const model = await desktop(context);
  model.ready = model.saved = true;
  const field = (host: Page) => host.getByLabel('Default osu! username', { exact: true });
  await page.goto(toolbox + '#api');
  await expect(field(page)).toBeEnabled();
  await expect(field(page)).toHaveValue('');
  for (const bad of ['   ', 'https://osu.ppy.sh/users/1', 'x'.repeat(65)]) {
    await field(page).fill(bad);
    await field(page).press('Enter');
    await expect(field(page)).toBeFocused();
    await expect(field(page)).toHaveAttribute('aria-invalid', 'true');
  }
  expect(model.calls.some((c) => c.name === 'save_default_username')).toBe(false);
  await field(page).fill('  [Test] Player  ');
  await field(page).press('Enter');
  await expect(page.getByText('Username saved.')).toBeVisible();
  await expect(field(page)).toHaveValue('[Test] Player');
  await page.screenshot({ path: info.outputPath('toolbox.png') });
  const explorerWindow = await context.newPage();
  await explorerWindow.emulateMedia({ colorScheme: 'dark' });
  await explorerWindow.goto(explorer);
  await button(explorerWindow, 'Library & settings').click();
  await expect(field(explorerWindow)).toHaveValue('[Test] Player');
  await field(explorerWindow).fill('Test_2');
  await button(explorerWindow, 'Save username').click();
  await expect(explorerWindow.getByText('Username saved.')).toBeVisible();
  await field(explorerWindow).evaluate((el) => el.scrollIntoView({ block: 'center' }));
  await explorerWindow.screenshot({ path: info.outputPath('explorer.png') });
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await expect(field(page)).toHaveValue('Test_2');
  await page.reload();
  await expect(field(page)).toHaveValue('Test_2');
  await button(page, 'Clear default osu! username').click();
  await expect(field(page)).toBeFocused();
  expect(model.username).toBe('Test_2');
  await button(page, 'Clear username').click();
  await expect(page.getByText('Default username cleared.')).toBeVisible();
  await page.reload();
  await expect(field(page)).toBeEnabled();
  await expect(field(page)).toHaveValue('');
  await explorerWindow.goto(chart);
  await button(explorerWindow, 'Settings').click();
  await expect(field(explorerWindow)).toBeEnabled();
  await expect(field(explorerWindow)).toHaveValue('');
  expect(
    model.calls.filter((c) => /^(osu_api_(?!status)|score_link|chart_add|score_scan)/.test(c.name)),
  ).toEqual([]);
});

test('default username keeps drafts through read, write and concurrent edit failures', async ({
  page,
  context,
}, info) => {
  const model = await desktop(context);
  model.username = 'Initial';
  model.failRead = true;
  await page.goto(toolbox + '#api');
  await expect(button(page, 'Retry loading username')).toBeVisible();
  model.failRead = false;
  await button(page, 'Retry loading username').click();
  const field = page.getByLabel('Default osu! username', { exact: true });
  await expect(field).toHaveValue('Initial');
  await field.fill('Draft');
  model.failSave = true;
  await field.press('Enter');
  await expect(page.getByText(/Could not save the username/)).toBeVisible();
  await expect(field).toHaveValue('Draft');
  model.failSave = false;
  model.username = 'Other';
  await field.press('Enter');
  await expect(page.getByText(/Another app saved/)).toBeVisible();
  expect(model.username).toBe('Other');
  await expect(field).toHaveValue('Draft');
  await button(page, 'Discard edit').click();
  await expect(field).toHaveValue('Other');
  await field.fill('');
  model.username = 'Newer'.padEnd(64, 'x');
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await expect(page.getByText(/Another app saved/)).toBeVisible();
  await expect(field).toHaveValue('');
  await page.setViewportSize({ width: 390, height: 760 });
  await page.emulateMedia({ colorScheme: 'light' });
  await field.scrollIntoViewIfNeeded();
  await page.screenshot({ path: info.outputPath('conflict.png') });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  await button(page, 'Clear saved name').click();
  await expect.poll(() => model.username).toBe('');
});

test('Toolbox keeps separate Settings scroll positions and rechecks an unsaved player', async ({
  context,
  page,
}) => {
  const model = await desktop(context);
  await page.setViewportSize({ width: 1200, height: 600 });
  await page.goto(toolbox + '#api');
  const field = page.getByLabel('Default osu! username', { exact: true });
  await field.fill('DraftPlayer');
  const top = () => page.evaluate(() => window.scrollY);
  const home = page.getByRole('link', { name: 'Back to Toolbox' });
  await page.evaluate(() => window.scrollTo(0, 240));
  await expect.poll(top).toBe(240);
  await home.click();
  await page.getByRole('link', { name: 'Global Settings' }).click();
  await expect(field).toHaveValue('DraftPlayer');
  await expect.poll(top).toBe(240);
  await page.evaluate(() => window.scrollTo(0, 80));
  await home.click();
  // The URL can change before the draft is saved on unmount.
  await expect(field).toHaveCount(0);
  model.username = 'AnotherPlayer';
  await page.goBack();
  await expect(field).toHaveValue('DraftPlayer');
  await expect(page.getByText(/Another app saved/)).toBeVisible();
  await expect.poll(top).toBe(80);
  await page.goBack();
  await expect(page).toHaveURL(/#tools$/);
  await expect(field).toHaveCount(0);
  await page.goBack();
  await expect(field).toHaveValue('DraftPlayer');
  await expect.poll(top).toBe(240);
  expect(await page.evaluate(() => JSON.stringify(history.state) + location.href)).not.toContain(
    'DraftPlayer',
  );
});
