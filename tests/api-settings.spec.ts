import { expect, test, type BrowserContext, type Page } from '@playwright/test';

const toolbox = 'http://127.0.0.1:4420/';
const explorer = toolbox + '#score-explorer';
const fixtureSecret = 'synthetic-client-secret';

// Both windows see one fake credential. The native access token belongs to one host.
async function installBridge(context: BrowserContext) {
  const sessions = new Set<Page>();
  const calls: string[] = [];
  const mock = { calls, locked: false };
  let clientId = '';
  let enabled = false;
  await context.exposeBinding(
    'testApi',
    ({ page }, command: string, args?: { clientId: string; clientSecret: string }) => {
      calls.push(command);
      switch (command) {
        case 'osu_api_status':
          if (mock.locked) return { error: 'Unlock secure storage and retry.' };
          break;
        case 'osu_api_register':
          return {};
        case 'osu_api_connect':
          if (
            !args ||
            !(
              args.clientSecret === fixtureSecret ||
              (!args.clientSecret && args.clientId === clientId && clientId)
            )
          ) {
            return {
              error: 'osu! rejected the client ID or secret. Check the details and try again.',
            };
          }
          clientId = args.clientId;
          enabled = true;
          sessions.clear();
          sessions.add(page);
          break;
        case 'osu_api_restore':
          if (enabled) sessions.add(page);
          break;
        case 'osu_api_disconnect':
        case 'osu_api_forget':
          sessions.clear();
          enabled = false;
          if (command === 'osu_api_forget') clientId = '';
          break;
        default:
          throw new Error('Unexpected API command ' + command);
      }
      return { saved: !!clientId, clientId, enabled, connected: sessions.has(page), message: '' };
    },
  );
  await context.addInitScript(() => {
    const bridge = window as unknown as {
      testApi(command: string, args: unknown): Promise<{ error?: string }>;
    };
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        async invoke(command: string, args: unknown) {
          if (command === 'window_fullscreen' && (args as { action?: string })?.action === 'read')
            return false;
          if (command === 'update_startup')
            return {
              enabled: true,
              installed: false,
              version: '0.1.0',
              mode: 'manual',
              configured: true,
            };
          if (command === 'update_preferences')
            return { mode: 'manual', always: false, configured: true };
          if (command === 'default_username') return '';
          if (command === 'performance_preferences') return null;
          if (command === 'score_update') return null;
          if (command === 'music_revision') return null;
          if (command === 'counter_catalog') return { status: '', items: [] };
          if (command === 'score_storage') return { ready: false, choices: [] };
          if (command === 'score_sources') return [];
          if (command === 'score_progress') {
            return { scan: { phase: 'idle' }, calculation: { running: false, updates: [] } };
          }
          const result = await bridge.testApi(command, args);
          if (result.error) throw result.error;
          return result;
        },
      },
    });
  });
  return mock;
}

async function settings(page: Page) {
  await page.goto(toolbox);
  await page.getByRole('link', { name: 'Global Settings' }).click();
  await expect(page.getByRole('heading', { name: 'osu! API connection' })).toBeVisible();
}

function button(page: Page, name: string) {
  return page.getByRole('button', { name, exact: true });
}

async function focus(page: Page) {
  // Headless contexts do not reliably emit OS focus when switching between pages.
  await page.bringToFront();
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
}

test('browser settings explain desktop availability without requesting credentials', async ({
  page,
}) => {
  await settings(page);
  await expect(page.getByText('Open the desktop app to manage this connection.')).toBeVisible();
  await expect(page.getByLabel('Client secret')).toHaveCount(0);
});

test('settings recover from locked storage and rejected credentials', async ({ page, context }) => {
  const bridge = await installBridge(context);
  bridge.locked = true;
  await settings(page);
  await expect(page.getByRole('alert')).toContainText('Unlock secure storage');
  bridge.locked = false;
  await button(page, 'Try again').click();
  await button(page, 'Register app').click();
  await expect.poll(() => bridge.calls.includes('osu_api_register')).toBe(true);

  const id = page.getByLabel('Client ID', { exact: true });
  const secret = page.getByLabel('Client secret');
  await expect(secret).toHaveAttribute('type', 'password');
  await expect(secret).toHaveAttribute('autocomplete', 'off');
  await id.fill('0');
  await button(page, 'Connect').click();
  await expect(id).toBeFocused();
  await expect(id).toHaveAttribute('aria-invalid', 'true');
  expect(bridge.calls).not.toContain('osu_api_connect');

  await id.fill('724');
  await secret.fill('rejected-fixture');
  await secret.press('Enter');
  await expect(page.getByRole('alert')).toContainText('Check the details');
  await expect(secret).toHaveValue('');
  await expect(page.getByRole('alert')).not.toContainText('rejected-fixture');
  await expect(secret).toBeFocused();
  await expect(button(page, 'Connect')).toBeEnabled();
});

test('compact Toolbox keeps theme and settings accessible across resize', async ({
  page,
  context,
}) => {
  const bridge = await installBridge(context);
  await page.setViewportSize({ width: 480, height: 420 });
  await page.goto(toolbox);
  await page.getByRole('link', { name: 'Open Score Explorer' }).click();
  const menu = button(page, 'Open navigation');
  await menu.click();
  const drawer = page.getByRole('dialog', { name: 'Navigation' });
  await drawer.getByRole('button', { name: /^Change theme,/ }).click();
  await button(page, 'Bento').click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'bento');
  await drawer.getByRole('button', { name: 'Library & settings' }).click();
  await expect(drawer).toBeHidden();
  const id = page.getByLabel('Client ID', { exact: true });
  await id.fill('724');

  await menu.click();
  await expect(drawer).toBeVisible();
  await page.setViewportSize({ width: 1200, height: 760 });
  await expect(menu).toHaveCount(0);
  await expect(button(page, 'Change theme, Bento')).toBeVisible();
  await page.setViewportSize({ width: 480, height: 420 });
  await expect(menu).toBeVisible();
  await expect(drawer).toBeHidden();
  await expect(id).toHaveValue('724');
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(480);
  expect(bridge.calls.every((call) => call === 'osu_api_status')).toBe(true);
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await menu.click();
  await expect(page.getByRole('link', { name: 'Global Settings' })).toBeVisible();
});

test('Toolbox windows share one connection, disconnect and forget', async ({ page, context }) => {
  const bridge = await installBridge(context);
  await settings(page);
  const secret = page.getByLabel('Client secret');
  await page.getByLabel('Client ID', { exact: true }).fill('724');
  await secret.fill(fixtureSecret);
  await button(page, 'Connect').click();
  await expect(secret).toHaveValue('');
  await expect(button(page, 'Disconnect')).toBeVisible();
  expect(await page.evaluate(() => JSON.stringify([localStorage, sessionStorage]))).not.toContain(
    fixtureSecret,
  );

  const second = await context.newPage();
  await second.setViewportSize({ width: 480, height: 420 });
  await second.goto(explorer);
  const menu = button(second, 'Open navigation');
  await menu.press('Enter');
  const drawer = second.getByRole('dialog', { name: 'Navigation' });
  await expect(drawer).toBeVisible();
  await second.keyboard.press('Escape');
  await expect(menu).toBeFocused();
  await menu.press('Enter');
  await drawer.getByRole('button', { name: 'Library & settings' }).click();
  await expect(drawer).toBeHidden();
  const savedId = second.getByLabel('Client ID', { exact: true });
  await expect(savedId).toHaveValue('724');
  await expect(second.getByLabel('Client secret')).toHaveValue('');
  await expect(button(second, 'Reconnect')).toBeVisible();
  expect(bridge.calls).not.toContain('osu_api_restore');
  await button(second, 'Reconnect').click();
  await expect(button(second, 'Check connection')).toBeVisible();
  expect(bridge.calls).toContain('osu_api_restore');

  await button(second, 'Disconnect').click();
  await expect(button(second, 'Disconnect')).toHaveCount(0);
  await focus(page);
  await button(page, 'Reconnect').click();
  await expect(button(page, 'Check connection')).toBeVisible();
  expect(bridge.calls.filter((call) => call === 'osu_api_connect')).toHaveLength(2);

  await button(page, 'Forget connection').click();
  const dialog = page.getByRole('dialog', { name: 'Forget the shared osu! connection?' });
  await expect(dialog).toContainText('all Toolbox programs');
  await page.keyboard.press('Escape');
  expect(bridge.calls).not.toContain('osu_api_forget');
  await button(page, 'Forget connection').click();
  await dialog.getByRole('button', { name: 'Forget for all' }).click();
  await expect(page.getByLabel('Client ID', { exact: true })).toHaveValue('');
  await focus(second);
  await expect(savedId).toHaveValue('');
  await expect(button(second, 'Connect')).toBeVisible();
  await expect(button(second, 'Forget connection')).toHaveCount(0);
});
