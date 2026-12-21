import { expect, test, type Page } from '@playwright/test';
import { recording } from './replay-recording';
import type { DropOffer } from '../modules/replay-viewer/src/model';

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const toolbox = 'http://127.0.0.1:4420/';
const studio = 'http://127.0.0.1:4426/';
const viewer = 'http://127.0.0.1:4425/';

async function setup(page: Page) {
  await page.setViewportSize({ width: 1540, height: 980 });
  await page.addInitScript((play) => {
    const callbacks: ((event: unknown) => void)[] = [];
    const listeners = new Map<number, string>();
    const calls: string[] = [];
    let active = '';
    Object.assign(window, {
      isTauri: true,
      activeDrops: () => active,
      dropCalls: calls,
      offer: (payload: unknown) => {
        for (const [id, event] of listeners) {
          if (event === active + '-drop') callbacks[id]!({ payload });
        }
      },
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
      __TAURI_INTERNALS__: {
        transformCallback: (callback: (event: unknown) => void) => callbacks.push(callback) - 1,
        unregisterCallback() {},
        async invoke(
          command: string,
          args: {
            handler?: number;
            event?: string;
            eventId?: number;
            target?: { label: string };
            token?: number;
            studio?: boolean;
            active?: boolean;
          } = {},
        ) {
          switch (command) {
            case 'plugin:event|listen':
              if (args.target?.label === 'main') listeners.set(args.handler!, args.event!);
              return args.handler;
            case 'plugin:event|unlisten':
              listeners.delete(args.eventId!);
              return;
            case 'viewer_drop_active': {
              const app = args.studio ? 'studio' : 'viewer';
              if (args.active) active = app;
              else if (active === app) active = '';
              return;
            }
            case 'viewer_discard':
              calls.push('discard:' + args.token);
              return;
            case 'viewer_drop':
              if (args.studio !== (active === 'studio')) throw Error('Wrong replay session.');
              calls.push('replay:' + args.token);
              if (args.token === 99)
                throw Error('This drop expired. Drop the file again to continue.');
              return play;
            case 'studio_drop':
              calls.push('studio:' + args.token);
              return args.token === 8
                ? { 'sample.wav': btoa('RIFF') }
                : {
                    'skin.ini': btoa('[General]\nName: Archive skin'),
                    'extra.txt': btoa('preserved'),
                  };
            case 'viewer_installed_skins':
              return { skins: [], unavailable: 0 };
            case 'viewer_search':
              return { rows: [], next: null, unavailable: false };
            case 'viewer_attempts':
            case 'music_collections':
            case 'score_sources':
              return [];
            default:
              return null;
          }
        },
      },
    });
  }, recording());
}

const calls = (page: Page) => page.evaluate(() => Reflect.get(window, 'dropCalls') as string[]);
async function drop(page: Page, app: string, item: DropOffer) {
  await expect.poll(() => page.evaluate(() => Reflect.get(window, 'activeDrops')())).toBe(app);
  await page.evaluate((offer) => Reflect.get(window, 'offer')(offer), item);
}
const replay = (token: number): DropOffer => ({
  kind: 'replay',
  token,
  name: 'take-' + token + '.osr',
});

for (const [host, url] of Object.entries({
  toolbox: toolbox + '#skin-studio',
  standalone: studio,
})) {
  test(
    host +
      ' · Studio confirms a replay before any working copy exists and keeps it across skin drops',
    async ({ page }) => {
      await setup(page);
      await page.goto(url);
      await button(page, 'New skin').waitFor();
      await drop(page, 'studio', replay(1));
      const dialog = page.getByRole('dialog');
      await expect(dialog).toHaveAccessibleName('Load replay?');
      await expect(dialog).toContainText('take-1.osr');
      expect(await calls(page)).toEqual([]);
      await page.keyboard.press('Escape');
      await expect.poll(() => calls(page)).toContain('discard:1');
      await drop(page, 'studio', replay(2));
      await drop(page, 'studio', replay(3));
      await expect(dialog).toContainText('take-3.osr');
      await button(page, 'Load replay').click();
      await expect(page.getByText(/Replay loaded. Open or create a skin/)).toBeVisible();
      expect(await calls(page)).toEqual(['discard:1', 'discard:2', 'replay:3']);
      await drop(page, 'studio', { kind: 'assets', token: 8, names: ['sample.wav'] });
      await expect(button(page, 'Import files only')).toHaveCount(0);
      await button(page, 'Save to Toolbox uploads').click();
      await expect(page.getByText(/Saved to Toolbox uploads/)).toBeVisible();
      await drop(page, 'studio', { kind: 'skin', token: 4, name: 'Archive.osk' });
      await expect(dialog).toContainText('Archive.osk');
      expect(await calls(page)).not.toContain('studio:4');
      await button(page, 'Open skin').click();
      await expect(page.getByRole('heading', { name: 'Archive skin' })).toBeVisible();
      const preview = page.getByText(/Afterglow.*Nori/);
      await expect(preview).toBeVisible();
      await drop(page, 'studio', replay(99));
      await button(page, 'Load replay').click();
      await expect(page.getByText(/This drop expired/)).toBeVisible();
      await expect(preview).toBeVisible();
      await button(page, 'skin.ini').click();
      const ini = page.getByLabel('skin.ini source');
      await ini.fill('[General]\nName: Archive skin\nAuthor: Edited in Studio');
      await drop(page, 'studio', replay(5));
      await button(page, 'Cancel').click();
      await expect(ini).toHaveValue(/Edited in Studio/);
      expect(await calls(page)).not.toContain('replay:5');
      await drop(page, 'studio', replay(6));
      await button(page, 'Load replay').click();
      await expect(preview).toBeVisible();
      await expect(page.getByRole('heading', { name: 'Archive skin' })).toBeVisible();
      await button(page, 'skin.ini').click();
      await expect(ini).toHaveValue(/Edited in Studio/);
      await button(page, 'Undo').click();
      await expect(ini).not.toHaveValue(/Edited in Studio/);
    },
  );
}

for (const [app, url] of Object.entries({ viewer, studio })) {
  test(
    app + ' · unsupported and mixed file drops replace stale offers without loading',
    async ({ page }) => {
      await setup(page);
      await page.goto(url);
      await drop(page, app, replay(1));
      await drop(page, app, { kind: 'unsupported' });
      await expect(page.getByRole('dialog')).toHaveAccessibleName('Unsupported drop');
      await expect(button(page, 'Load replay')).toHaveCount(0);
      await button(page, 'Dismiss').click();
      expect(await calls(page)).toEqual(['discard:1']);
      const prevented = await page.evaluate(() => {
        const dataTransfer = new DataTransfer();
        dataTransfer.items.add(new File(['text'], 'unknown.txt'));
        return !window.dispatchEvent(new DragEvent('drop', { dataTransfer, cancelable: true }));
      });
      expect(prevented).toBe(true);
      await expect(page).toHaveURL(url);
    },
  );
}

test('Toolbox revokes offers on exit and only the visible app handles a drop', async ({ page }) => {
  await setup(page);
  await page.goto(toolbox + '#replay-viewer');
  await drop(page, 'viewer', replay(10));
  await expect(page.getByRole('dialog')).toHaveAccessibleName('Load replay?');
  await page.evaluate(() => (location.hash = '#tools'));
  await expect.poll(() => calls(page)).toContain('discard:10');
  await expect.poll(() => page.evaluate(() => Reflect.get(window, 'activeDrops')())).toBe('');
  await page.getByRole('link', { name: 'Open Skin Studio' }).click();
  await drop(page, 'studio', replay(11));
  await expect(page.getByRole('dialog')).toContainText('Open or create a skin');
  await page.evaluate(() => (location.hash = '#replay-viewer'));
  await drop(page, 'viewer', replay(12));
  await button(page, 'Load replay').click();
  await expect(page.getByText(/Played by Nori/)).toBeVisible();
  expect(await calls(page)).toEqual(['discard:10', 'discard:11', 'replay:12']);
});
