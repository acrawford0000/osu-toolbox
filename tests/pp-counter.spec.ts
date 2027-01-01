import { expect, test, type Page } from '@playwright/test';
import { project, designs } from '../modules/pp-counter/src/counter.js';

const root = 'http://127.0.0.1:4420/';
const route = root + '#pp-counter';
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const packet = {
  client: 'lazer',
  state: { number: 2 },
  game: { paused: false },
  play: { pp: { current: 248 }, accuracy: 98.62, combo: { current: 742 } },
  profile: { name: 'private' },
  folders: { songs: 'private' },
};

test('v2 projection rejects malformed and private data', () => {
  expect(project(JSON.stringify(packet))).toEqual({
    client: 'lazer',
    values: { pp: 248, accuracy: 98.62, combo: 742 },
  });
  expect(project(JSON.stringify({ ...packet, client: 'stable', state: { number: 0 } }))).toEqual({
    client: 'stable',
    values: null,
  });
  expect(project(JSON.stringify({ ...packet, game: { paused: true } }))?.values).toBeNull();
  expect(
    project(
      JSON.stringify({
        ...packet,
        play: { accuracy: 101, combo: { current: -1 }, pp: { current: 'bad' } },
      }),
    )?.values,
  ).toEqual({ pp: null, accuracy: null, combo: null });
  for (const text of ['', 'null', '{', 'x'.repeat(1048577), '{"client":"unknown"}'])
    expect(project(text)).toBeNull();
});

test('Gallery → preview → install → show → Home and back', async ({ page }) => {
  await page.goto(root);
  await page.locator('[data-home-app="pp-counter"]').click();
  await expect(page).toHaveURL(route);
  await expect(page.getByRole('button', { name: /^Preview / })).toHaveCount(designs.length);
  await page.keyboard.press('/');
  const query = page.getByRole('searchbox', { name: 'Search overlays' });
  await expect(query).toBeFocused();
  await query.fill('missing');
  await expect(page.getByText('No matching overlays')).toBeVisible();
  await button(page, 'Reset filters').click();
  await page.getByLabel('Status', { exact: true }).selectOption('missing');
  await query.fill('needle');
  await button(page, 'Install Needle').click();
  await expect(page.locator('#overlay-inspector')).toBeFocused();
  await expect(page.getByText('Needle installed in Toolbox.', { exact: false })).toBeVisible();
  const popup = page.waitForEvent('popup');
  await button(page, 'Show Needle').click();
  const child = await popup;
  await expect(child.locator('canvas')).toBeVisible();
  await expect(child.getByRole('main')).toHaveCount(0);
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.locator('[data-home-app="pp-counter"]').click();
  await expect(query).toHaveValue('needle');
  await expect(button(page, 'Reset position')).toBeVisible();
  await query.fill('orbit');
  await button(page, 'Install Orbit').click();
  await button(page, 'Show Orbit').click();
  await button(page, 'Cancel').click();
  await expect(page.locator('[data-dialog-close]')).toHaveCount(0);
  expect(child.isClosed()).toBe(false);
  await button(page, 'Close').click();
  await expect.poll(() => child.isClosed()).toBe(true);
  await page.reload();
  await expect(button(page, 'Show Orbit')).toBeVisible();
  await button(page, 'Remove').click();
  await expect(button(page, 'Install Orbit')).toBeVisible();
});
test('Narrow navigation, filter recovery and discovery', async ({ page }) => {
  await page.setViewportSize({ width: 480, height: 800 });
  await page.goto(route);
  await page.getByLabel('Layout', { exact: true }).selectOption('pp');
  await button(page, 'Jump to overlays').click();
  const choice = button(page, 'Preview Mono, not installed');
  await expect(choice).toBeFocused();
  await choice.press('Enter');
  await expect(page.locator('#overlay-inspector')).toBeFocused();
  await expect(button(page, 'Install Mono')).toBeVisible();
  await button(page, 'Discover more').click();
  await expect(button(page, 'StreamCompanion gallery')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(button(page, 'Discover more')).toBeFocused();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(480);
});

async function mockDesktop(page: Page) {
  await page.addInitScript(() => {
    const installs: Record<string, string> = {
      'stream-pp-counter': 'bundled',
      'stream-template': 'conflict',
    };
    let pending: (() => void) | undefined;
    const starters: string[] = JSON.parse(sessionStorage.getItem('nativeInstalls') ?? '[]');
    let customStatic = false;
    let retry = false;
    let owned = false;
    let theme = false;
    let checked = false;
    let current: { id: string; pinned: boolean } | null = null;
    const calls: string[] = [];
    Object.assign(window, {
      isTauri: true,
      ppCalls: calls,
      catalogCalls: [] as string[],
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        unregisterCallback() {},
        async invoke(
          cmd: string,
          {
            action,
            link,
            provider,
            id = '',
          }: {
            provider?: string;
            id?: string;
            action?: { kind: string; id?: string; value?: boolean };
            link?: string;
          } = {},
        ) {
          if (cmd.startsWith('pp_')) calls.push(cmd + ':' + (action?.kind ?? link ?? ''));
          if (cmd === 'counter_catalog') {
            Reflect.get(window, 'catalogCalls').push(action);
            const style = { color: '#124567', text: '#abcdef' };
            return {
              status: 'Library up to date.',
              items:
                String(action) === 'local'
                  ? [{ ...style, id: 'custom-tosu-lake', name: 'Lake', style: 'sakura' }]
                  : [
                      { ...style, id: 'aurora', name: 'Aurora', style: 'triangles' },
                      { ...style, id: 'sea', name: 'Sea', style: 'jkps' },
                    ],
            };
          }
          if (cmd === 'pp_preview') throw 'Offline';
          if (cmd === 'pp_library') {
            switch (String(action)) {
              case 'download':
                if (!retry) {
                  retry = true;
                  return new Promise<null>((resolve) => {
                    pending = () => resolve(null);
                  });
                }
                installs[id] = 'downloaded';
                break;
              case 'cancel':
                pending?.();
                return null;
              case 'archive':
                delete installs[id];
                break;
            }
            return {
              chosen: true,
              statuses: Object.fromEntries(
                Object.entries(installs).filter(([k]) => k.startsWith(provider + '-')),
              ),
            };
          }
          if (cmd === 'pp_status')
            return {
              installed: [...starters],
              customStatic,
              tosu: { external: true, installed: true },
              jkps: { installed: true, owned },
              themes: theme ? [{ name: 'Local theme 1', color: '#203040', text: '#fffaaa' }] : [],
              activeTheme: owned ? 1 : null,
              windows: true,
              dashboard: { ready: true, version: '4.25.0', offered: '4.27.0' },
            };
          if (cmd === 'pp_latest') {
            if (!checked) {
              checked = true;
              throw 'Release check offline';
            }
            return '4.27.0';
          }
          if (cmd === 'pp_open') return;
          if (cmd === 'pp_window') {
            if (action?.kind === 'show' && Reflect.get(window, 'ppConflict'))
              throw 'tosu is not serving this counter.';
            if (action?.kind === 'show') current = { id: action.id!, pinned: false };
            if (action?.kind === 'close') current = null;
            if (action?.kind === 'pin' && current) current.pinned = !!action.value;
            return current ? { ...current } : null;
          }
          if (cmd === 'pp_companion_action') {
            if (action?.kind === 'theme') {
              theme = true;
              return 1;
            }
            if (action?.kind === 'launch') owned = true;
            if (action?.kind === 'closeJkps') owned = false;
            if (action?.kind === 'publish') {
              starters.push(action.id!);
              sessionStorage.setItem('nativeInstalls', JSON.stringify(starters));
            }
            if (action?.kind === 'staticFolder') customStatic = true;
            if (action?.kind === 'defaultStatic') customStatic = false;
            if (action?.kind === 'show') calls.push('browser:' + action.id);
            return 0;
          }
          if (cmd === 'window_fullscreen') return false;
          if (cmd === 'plugin:event|listen') return 1;
          throw Error('Unsupported fixture operation');
        },
      },
    });
  });
}
test('Existing companion, deferred update, pin, replacement and JKPS ownership', async ({
  page,
}) => {
  await mockDesktop(page);
  await page.routeWebSocket('ws://127.0.0.1:24050/websocket/v2', (ws) =>
    ws.send(JSON.stringify(packet)),
  );
  await page.goto(root);
  await expect(page.getByRole('main')).toBeVisible();
  expect(await page.evaluate(() => Reflect.get(window, 'ppCalls'))).toEqual([]);
  await page.locator('[data-home-app="pp-counter"]').click();
  await expect(page.getByText('Running externally')).toBeVisible();
  await expect(page.getByText('Receiving data')).toBeVisible();
  await button(page, 'Open dashboard').click();
  await button(page, 'Check releases').click();
  await expect(page.getByText('Release check offline')).toBeVisible();
  await button(page, 'Check releases').click();
  await expect(page.getByText(/Latest stable release/)).toBeVisible();
  await button(page, 'Install Orbit').click();
  await expect(button(page, 'Copy to tosu')).toHaveCount(0);
  await button(page, 'Show Orbit').click();
  await expect(button(page, 'Desktop window')).toBeVisible();
  await button(page, 'Desktop window').click();
  const pin = page.getByRole('checkbox', { name: 'Always on top' });
  await pin.click();
  await expect(pin).toBeChecked();
  await button(page, 'Preview Needle, not installed').click();
  await button(page, 'Install Needle').click();
  await button(page, 'Desktop window').click();
  await button(page, 'Replace Orbit').click();
  await expect(page.locator('[data-dialog-close]')).toHaveCount(0);
  await expect(button(page, 'Preview Needle, visible')).toBeVisible();
  await button(page, 'Reset position').click();
  await button(page, 'Close').click();
  await button(page, 'tosu').click();
  await expect(button(page, 'Start tosu')).toHaveCount(0);
  await button(page, 'JKPS').click();
  await button(page, 'Add local theme').click();
  await expect(page.getByText('Local theme 1 · Sample')).toBeVisible();
  await button(page, 'Launch JKPS').click();
  await button(page, 'Close JKPS').click();
  await expect(button(page, 'Launch JKPS')).toBeEnabled();
  const calls: string[] = await page.evaluate(() => Reflect.get(window, 'ppCalls'));
  expect(calls.filter((call) => call.endsWith(':launch'))).toHaveLength(1);
  expect(calls).toContain('pp_open:dashboard');
});
test('Prism installs in tosu and opens in the browser', async ({ page }) => {
  await mockDesktop(page);
  await page.routeWebSocket('ws://127.0.0.1:24050/websocket/v2', () => {});
  await page.goto(route);
  await button(page, 'tosu').click();
  await button(page, 'Static folder somewhere else?').click();
  await button(page, 'Use default folder').click();
  await expect(button(page, 'Static folder somewhere else?')).toBeVisible();
  await button(page, 'Overlays').click();
  await button(page, 'Preview Lazer Prism, not installed').click();
  await button(page, 'Install Lazer Prism').click();
  await button(page, 'Show Lazer Prism').click();
  await expect(page.getByText(/Opened in your browser/)).toBeVisible();
  const calls: string[] = await page.evaluate(() => Reflect.get(window, 'ppCalls'));
  expect(calls).toContain('pp_companion_action:publish');
  expect(calls).toContain('browser:prism');
  expect(calls).not.toContain('pp_window:show');
});
test('Browser-only sample window never opens a live connection or mounts the launcher', async ({
  page,
}) => {
  let connections = 0;
  await page.routeWebSocket('ws://127.0.0.1:24050/websocket/v2', () => {
    connections++;
  });
  await page.goto(root + '#pp-output-orbit');
  await expect(page.locator('canvas')).toBeVisible();
  await expect(page.getByRole('main')).toHaveCount(0);
  expect(connections).toBe(0);
});
test('Desktop window retries the installed counter without a browser or sample fallback', async ({
  page,
}) => {
  await mockDesktop(page);
  await page.routeWebSocket('ws://127.0.0.1:24050/websocket/v2', () => {});
  await page.goto(route);
  await button(page, 'Preview Lazer Prism, not installed').click();
  await button(page, 'Install Lazer Prism').click();
  await page.evaluate(() => Reflect.set(window, 'ppConflict', true));
  await button(page, 'Desktop window').click();
  await expect(page.getByText('tosu is not serving this counter.')).toBeVisible();
  await expect(button(page, 'Reset position')).toHaveCount(0);
  await page.evaluate(() => Reflect.set(window, 'ppConflict', false));
  await button(page, 'Desktop window').click();
  await expect(page.getByText('Live tosu window')).toBeVisible();
  const calls: string[] = await page.evaluate(() => Reflect.get(window, 'ppCalls'));
  expect(calls.filter((c) => c === 'pp_window:show')).toHaveLength(2);
  expect(calls).not.toContain('browser:prism');
  expect(page.context().pages()).toHaveLength(1);
});
test('Discover, filter and keep community stars across sources and sessions', async ({ page }) => {
  await page.setViewportSize({ width: 480, height: 800 });
  await page.goto(route);
  await button(page, 'Discover more').click();
  await button(page, 'Browse tosu overlays').click();
  const source = page.getByLabel('Source', { exact: true });
  await expect(source).toHaveValue('tosu');
  const cards = page.getByRole('button', { name: /^Inspect / });
  await expect(cards).toHaveCount(12);
  await page.keyboard.press('/');
  const query = page.getByRole('searchbox', { name: 'Search overlays' });
  await expect(query).toBeFocused();
  await query.fill('jassper0 simplistic');
  await expect(cards).toHaveCount(1);
  await cards.click();
  await expect(page.locator('#community-inspector')).toBeFocused();
  await button(page, 'Star').click();
  await expect(button(page, 'Download')).toHaveCount(0);
  await source.selectOption('stream');
  await expect(cards).toHaveCount(10);
  await page.getByRole('button', { name: /^Inspect PP Counter,/ }).click();
  await button(page, 'Star').click();
  await source.selectOption('tosu');
  await expect(query).toHaveValue('jassper0 simplistic');
  await page.reload();
  for (const provider of ['tosu', 'stream']) {
    await source.selectOption(provider);
    await page.getByLabel('Status', { exact: true }).selectOption('starred');
    await expect(cards).toHaveCount(1);
    await button(page, 'Unstar').click();
    await expect(page.getByText('No matching overlays')).toBeVisible();
    await button(page, 'Reset filters').click();
    await expect(query).toBeFocused();
  }
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(480);
});

test('Provider folders, cancellation, retry, archive, conflicts and bundled copies', async ({
  page,
}) => {
  await mockDesktop(page);
  await page.routeWebSocket('ws://127.0.0.1:24050/websocket/v2', () => {});
  await page.goto(route);
  const source = page.getByLabel('Source', { exact: true });
  const filter = page.getByLabel('Status', { exact: true });
  await source.selectOption('tosu');
  await page.getByRole('searchbox', { name: 'Search overlays' }).fill('Simplistic');
  await expect(page.getByText(/Preview unavailable/)).toBeVisible();
  await button(page, 'Change folder').click();
  await filter.selectOption('available');
  await button(page, 'Download').click();
  await expect(source).toBeDisabled();
  await button(page, 'Cancel download').click();
  await expect(page.getByText(/Cancelled. No overlay/)).toBeVisible();
  await button(page, 'Download').click();
  await expect(filter).toHaveValue('downloaded');
  await button(page, 'Open folder').click();
  await button(page, 'Archive').click();
  await expect(page.getByText(/Archived with your edits/)).toBeVisible();
  await expect(page.getByText('No matching overlays')).toBeVisible();
  await source.selectOption('stream');
  await button(page, 'Choose folder').click();
  await filter.selectOption('conflict');
  await expect(page.getByText(/A folder with this name/)).toBeVisible();
  await expect(button(page, 'Download')).toHaveCount(0);
  await filter.selectOption('bundled');
  await expect(page.getByText(/Download adds a separate copy/)).toBeVisible();
  await button(page, 'Download').click();
  await expect(page.getByText(/Downloaded. Open the overlay in StreamCompanion/)).toBeVisible();
  await expect(button(page, 'Archive')).toBeVisible();
  await button(page, 'Refresh').click();
  await expect(
    page.getByRole('button', { name: /^Inspect PP Counter, .*Downloaded/ }),
  ).toBeVisible();
  await source.selectOption('starters');
  await expect(button(page, 'Install Orbit')).toBeVisible();
});

test('startup merges local counters and remote designs once, before opening the gallery', async ({
  page,
}) => {
  await mockDesktop(page);
  await page.routeWebSocket('ws://127.0.0.1:24050/websocket/v2', () => {});
  await page.goto(root);
  const calls = () => page.evaluate(() => Reflect.get(window, 'catalogCalls'));
  await expect.poll(calls).toEqual(['local', 'update']);
  await page.locator('[data-home-app="pp-counter"]').click();
  await expect(button(page, 'Preview Lake, not installed')).toBeVisible();
  await button(page, 'Preview Aurora, not installed').click();
  await button(page, 'Install Aurora').click();
  await button(page, 'Show Aurora').click();
  await button(page, 'Desktop window').click();
  await expect(button(page, 'Reset position')).toBeVisible();
  await button(page, 'Close').click();
  await button(page, 'JKPS').click();
  const pick = page.getByLabel('Theme for next launch');
  await pick.selectOption('sea');
  await expect(button(page, 'Launch JKPS')).toBeDisabled();
  await expect(button(page, 'Save and select preset')).toBeVisible();
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.locator('[data-home-app="pp-counter"]').click();
  expect(await calls()).toEqual(['local', 'update']);
  await page.reload();
  await button(page, 'Preview Aurora, installed').click();
  await expect(button(page, 'Show Aurora')).toBeVisible();
  await button(page, 'Save to Studio Favorites').click();
  await expect(button(page, 'Add Aurora to skin')).toBeVisible();
});

test('bundled theme palettes agree with their repository folders', async () => {
  const { execFileSync } = await import('node:child_process');
  expect(
    execFileSync(process.execPath, ['assets/counters/reindex.mjs', '--check'], {
      encoding: 'utf8',
    }),
  ).toContain('counter and theme files');
});
test('Lazer Prism animates and freezes on reduced motion', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.goto(root + '#pp-output-prism');
  const frame = () =>
    page.locator('canvas').evaluate((el) => (el as HTMLCanvasElement).toDataURL());
  const before = await frame();
  await expect.poll(async () => (await frame()) !== before).toBe(true);
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.evaluate(
    () =>
      new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done()))),
  );
  const still = await frame();
  await page.evaluate(() => new Promise<void>((done) => setTimeout(done, 120)));
  expect((await frame()) === still).toBe(true);
});
