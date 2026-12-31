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
    let owned = false;
    let theme = false;
    let checked = false;
    let current: { id: string; pinned: boolean } | null = null;
    const calls: string[] = [];
    Object.assign(window, {
      isTauri: true,
      ppCalls: calls,
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        unregisterCallback() {},
        async invoke(
          cmd: string,
          {
            action,
            link,
          }: { action?: { kind: string; id?: string; value?: boolean }; link?: string } = {},
        ) {
          if (cmd.startsWith('pp_')) calls.push(cmd + ':' + (action?.kind ?? link ?? ''));
          if (cmd === 'pp_ready') return !Reflect.get(window, 'ppConflict');
          if (cmd === 'pp_status')
            return {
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
            if (action?.kind === 'publish') return null;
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
  await button(page, 'Copy to tosu').click();
  await expect(page.getByText(/Copied to the selected/)).toHaveCount(0);
  await button(page, 'Show Orbit').click();
  const pin = page.getByRole('checkbox', { name: 'Always on top' });
  await pin.click();
  await expect(pin).toBeChecked();
  await button(page, 'Preview Needle, not installed').click();
  await button(page, 'Install Needle').click();
  await button(page, 'Show Needle').click();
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
test('Output discards stale values and never mounts the launcher', async ({ page }) => {
  await mockDesktop(page);
  await page.routeWebSocket('ws://127.0.0.1:24050/websocket/v2', (ws) =>
    ws.send(JSON.stringify(packet)),
  );
  await page.goto(root + '#pp-output-orbit');
  await expect(page.locator('canvas')).toHaveAttribute('aria-label', '248 pp');
  await expect(page.locator('canvas')).toHaveAttribute('aria-label', 'Waiting for live PP');
  await expect(page.getByRole('main')).toHaveCount(0);
  expect(await page.evaluate(() => JSON.stringify(localStorage))).not.toContain('private');
});

test('An unrelated listener cannot feed the native overlay', async ({ page }) => {
  await mockDesktop(page);
  await page.addInitScript(() => {
    Reflect.set(window, 'ppConflict', true);
  });
  let connections = 0;
  await page.routeWebSocket('ws://127.0.0.1:24050/websocket/v2', (ws) => {
    connections++;
    ws.send(JSON.stringify(packet));
  });
  await page.goto(root + '#pp-output-ribbon');
  await expect(page.locator('canvas')).toHaveAttribute('aria-label', 'Waiting for live PP');
  await expect
    .poll(() => page.evaluate(() => Reflect.get(window, 'ppCalls')))
    .toContain('pp_ready:');
  expect(connections).toBe(0);
  await page.evaluate(() => Reflect.set(window, 'ppConflict', false));
  await expect(page.locator('canvas')).toHaveAttribute('aria-label', '248 pp', { timeout: 8000 });
});
