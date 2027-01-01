import { recording } from './replay-recording';
import { test, expect, type Page } from '@playwright/test';
const toolbox = process.env.STUDIO_TOOLBOX_URL ?? 'http://127.0.0.1:4420/';
const studioUrl = toolbox + '#skin-studio';
const groupUrl = (process.env.STUDIO_GROUP_TOOLBOX_URL ?? toolbox) + '#skin-studio';
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const picker = (page: Page, name: string) => page.getByRole('combobox', { name, exact: true });
async function windowSkin(page: Page, name: string) {
  await button(page, 'Window skin').click();
  const list = page.getByRole('dialog', { name: 'Window skin' });
  await list.getByRole('searchbox').fill(name);
  await list.getByRole('button', { name: name, exact: false }).click();
}
async function capture(page: Page, view: string) {
  if (!process.env.STUDIO_CAPTURE) return;
  await page.screenshot({ path: process.env.STUDIO_CAPTURE + '/' + view + '.png' });
}
async function setup(page: Page, colorScheme: 'light' | 'dark' = 'dark') {
  await page.emulateMedia({ colorScheme });
  await page.setViewportSize({ width: 1600, height: 1000 });
  await page.addInitScript((play) => {
    const callbacks: ((e: unknown) => void)[] = [];
    const skin = { name: 'Sky', author: 'Nori', source: 'lazer', id: 'original' };
    const files = {
      'skin.ini': btoa('[General]\nName: Sky\nVersion: latest'),
      'cursor.png':
        'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=',
    };
    let fullscreen = false;
    let token = 0;
    Object.assign(window, {
      isTauri: true,
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
      __TAURI_INTERNALS__: {
        transformCallback: (cb: (e: unknown) => void) => callbacks.push(cb) - 1,
        unregisterCallback() {},
        async invoke(
          command: string,
          args: {
            action?: string;
            scoreId?: string;
            studio?: boolean;
            filters?: { player?: string };
            id?: string;
            session?: string;
            names?: string[];
            event?: string;
            handler?: number;
            name?: string;
            files?: Record<string, string>;
          },
        ) {
          switch (command) {
            case 'window_fullscreen':
              if (args.action === 'toggle') fullscreen = !fullscreen;
              if (args.action === 'exit') fullscreen = false;
              return fullscreen;
            case 'plugin:event|listen':
              if (args.event === 'studio-drop')
                Object.assign(window, {
                  emitDrop: () =>
                    callbacks[args.handler!]!({
                      payload: { kind: 'assets', token: ++token, names: ['decor.png'] },
                    }),
                });
              return args.handler;
            case 'viewer_installed_skins': {
              const id = localStorage.getItem('id') ?? 'original';
              const extra = Number(localStorage.getItem('extraSkins') ?? 0);
              return {
                skins: [
                  ...Array.from({ length: extra }, (_, i) => ({
                    ...skin,
                    name: 'Pearl ' + i,
                    id: 'pearl' + i,
                  })),
                  { ...skin, id: 'other', source: 'stable' },
                  ...(id ? [{ ...skin, id }] : []),
                ],
                unavailable: 0,
              };
            }
            case 'studio_catalog':
              return ['original', 'other'].map((id) => ({
                id,
                fps: 24,
                files: [
                  'menu-back-0.png',
                  'menu-back-1.png',
                  'menu-back-0@2x.png',
                  'menu-back-1@2x.png',
                  'menu-back-click.wav',
                ].map((name) => ({ name, bytes: 68 })),
              }));
            case 'studio_members':
              return Object.fromEntries((args.names ?? []).map((n) => [n, files['cursor.png']]));
            case 'open_preview_window':
              window.open(
                '#preview-' + args.id + '-' + args.session,
                'preview-' + args.id + '-' + args.session,
              );
              return;
            case 'viewer_player_flag':
              return localStorage.getItem('groupFixture') === 'first' ? { cached: 'JP' } : null;
            case 'viewer_open':
              if (args.scoreId === 'studio-recording' && !args.studio)
                throw Error('Expected Studio playback');
              if (localStorage.getItem('groupFixture') === 'second')
                return {
                  beatmap: { ...play.beatmap, title: 'Daybreak', version: 'Normal', od: 5 },
                  replay: { ...play.replay, player: 'Rin', hash: 'b'.repeat(32) },
                };
              if (localStorage.getItem('groupFixture'))
                return { ...play, replay: { ...play.replay, stars: 5.6 } };
              return play;
            case 'viewer_search':
              if (!localStorage.getItem('studioSearch'))
                return { rows: [], next: null, unavailable: false };
              return {
                rows: [
                  {
                    ...play.replay,
                    id: 'studio-recording',
                    title: play.beatmap.title,
                    artist: play.beatmap.artist,
                    difficulty: play.beatmap.version,
                    source: 'stable',
                    modsDisplay: 'HD',
                    rawScore: 123456,
                    n300: 300,
                    n100: 12,
                    n50: 2,
                    nGeki: 0,
                    nKatu: 0,
                    pp: 256.5,
                    stars: 5.6,
                  },
                ],
                players: args.filters?.player ? ['Nori'] : ['NORI', 'Nori'],
                selectedPlayer: args.filters?.player ? 'Nori' : undefined,
                next: null,
                unavailable: false,
              };
            case 'viewer_attempts':
            case 'score_sources':
            case 'music_collections':
              return [];
            case 'studio_open_image': {
              if (!(args instanceof Uint8Array)) throw Error('Expected raw raster');
              const frames = JSON.parse(sessionStorage.getItem('previews') ?? '[]');
              frames.push(Array.from(args));
              sessionStorage.setItem('previews', JSON.stringify(frames));
              if (sessionStorage.getItem('holdViewer')) {
                await new Promise<void>((resolve) =>
                  Object.assign(window, { releaseViewer: resolve }),
                );
                throw 'Viewer closed after navigation.';
              }
              if (sessionStorage.getItem('noViewer'))
                throw 'Check your default PNG viewer and retry.';
              return;
            }
            case 'studio_import':
              if (sessionStorage.getItem('cursorFixture'))
                return {
                  'skin.ini': btoa('[General]\nName: Sky\nVersion: latest\nCursorCentre: 0'),
                  'Cursor@2x.PNG': files['cursor.png'],
                  'Backups/cursor.png': files['cursor.png'],
                };
              if (localStorage.getItem('delayImport'))
                await new Promise<void>((resolve) => {
                  Object.assign(window, { completeImport: resolve });
                });
              if (localStorage.getItem('folderDonor') === 'viewer') {
                const image = document.createElement('canvas');
                image.width = 2;
                image.height = 1;
                const ctx = image.getContext('2d')!;
                ctx.fillStyle = '#c011ec';
                ctx.fillRect(0, 0, 1, 1);
                return {
                  ...files,
                  'Art/Star.png': image.toDataURL().split(',')[1],
                  'Art/Other.png': files['cursor.png'],
                  'Art/Broken.png': btoa('Not an image'),
                };
              }
              if (localStorage.getItem('folderDonor'))
                return {
                  ...files,
                  'Illustrations/Star.png': files['cursor.png'],
                  'Illustrations/Sky.png': files['cursor.png'],
                };
              if (localStorage.getItem('geometry'))
                return {
                  ...files,
                  'MainHUDComponents.json': btoa(localStorage.getItem('geometry')!),
                  'sample.png': localStorage.getItem('geometrySprite')!,
                };
              return files;
            case 'viewer_installed_skin':
              return files;
            case 'studio_drop':
              return { 'decor.png': files['cursor.png'] };
            case 'studio_export':
              localStorage.setItem('exported', JSON.stringify(args.files));
              return true;
            default:
              return null;
          }
        },
      },
    });
  }, recording());
}
async function create(page: Page, client: string, name: string) {
  await button(page, 'New skin').click();
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('Game client').selectOption(client);
  await dialog.getByLabel('Skin name').fill(name);
  await button(page, 'Create skin').click();
  await expect(page.getByRole('heading', { name, exact: true })).toBeVisible();
  await expect(page.getByText(/Working copy saved/)).toBeVisible();
}

for (const colorScheme of ['dark', 'light'] as const) {
  test(
    'toolbox-' + colorScheme + ' fits transformed targets and keeps fullscreen edits reversible',
    async ({ page }) => {
      await setup(page, colorScheme);
      await page.goto(groupUrl);
      await page.evaluate(() =>
        localStorage.setItem(
          'geometry',
          JSON.stringify({
            Version: 1,
            DrawableInfo: {
              global: [
                {
                  Type: 'BoxElement',
                  Width: 200,
                  Height: 12,
                  Rotation: 30,
                  Scale: { X: -1.5, Y: 0.75 },
                  Anchor: 18,
                  Origin: 18,
                  Settings: { accent_colour: '#00ff00', corner_radius: 0 },
                },
                {
                  Type: 'DefaultHealthDisplay',
                  Width: 0.6,
                  Anchor: 17,
                  Origin: 17,
                  Settings: { bar_height: 8 },
                },
                { Type: 'DefaultScoreCounter', Anchor: 17, Origin: 17, Position: { X: 0, Y: 36 } },
                {
                  Type: 'SkinnableSprite',
                  Anchor: 20,
                  Origin: 20,
                  Position: { X: 0, Y: -20 },
                  Settings: { sprite_name: 'sample.png' },
                },
              ],
              osu: [],
            },
          }),
        ),
      );
      await page.evaluate(() => {
        const image = document.createElement('canvas');
        image.width = 100;
        image.height = 80;
        image.getContext('2d')!.fillRect(10, 20, 60, 24);
        localStorage.setItem('geometrySprite', image.toDataURL().split(',')[1]!);
      });
      await page.getByRole('button', { name: /^Sky · Nori · osu!lazer/ }).click();
      const box = button(page, 'Position Box Element');
      const canvas = page.locator('canvas[aria-label="Gameplay preview"]');
      const exit = button(page, 'Exit fullscreen');
      const x = page.getByLabel('X', { exact: true });
      await expect(box).toBeVisible();
      await button(page, 'Fullscreen').press('Enter');
      await expect(exit).toBeInViewport();
      await expect(page.locator('html[data-window-fullscreen]')).toHaveCount(1);
      async function selectRatio(ratio: string) {
        await picker(page, 'Aspect ratio').selectOption(ratio);
        // The previous frame can still pass every relative geometry check.
        // Wait for both CSS layout and the ResizeObserver's rounded raster.
        const [width, height] = ratio.split(':');
        const aspect = Number(width) / Number(height);
        await expect
          .poll(() =>
            canvas.evaluate((element: HTMLCanvasElement) => {
              const rect = element.getBoundingClientRect();
              return [rect.width / rect.height, element.width / element.height];
            }),
          )
          .toEqual([expect.closeTo(aspect, 2), expect.closeTo(aspect, 2)]);
        await canvas.scrollIntoViewIfNeeded();
      }
      for (const ratio of ['4:3', '21:9', '9:16']) {
        await selectRatio(ratio);
        await expect
          .poll(async () => {
            const c = (await canvas.boundingBox())!;
            const b = (await box.boundingBox())!;
            const bar = (await button(page, 'Position Health Display').boundingBox())!;
            const sprite = (await button(page, 'Position Skinnable Sprite').boundingBox())!;
            const score = (await button(page, 'Position Score Counter').boundingBox())!;
            const unit = c.height / 768;
            return Math.max(
              Math.abs(b.width - (300 * Math.cos(Math.PI / 6) + 4.5) * unit),
              Math.abs(b.height - (150 + 9 * Math.cos(Math.PI / 6)) * unit),
              Math.abs(b.x + b.width / 2 - c.x - c.width / 2),
              Math.abs(sprite.width - 60 * unit),
              Math.abs(sprite.height - 24 * unit),
              Math.abs(sprite.x - (c.x + c.width / 2 - 40 * unit)),
              Math.abs(score.x + score.width / 2 - c.x - c.width / 2),
              Math.abs(bar.height - 8 * unit),
              Math.abs(bar.width - c.width * 0.6),
            );
          })
          .toBeLessThan(1.5);
        const c = (await canvas.boundingBox())!;
        // Compare the DOM box with the painted green pixels, independently
        // of the editor's transform math and the backing store resolution.
        const paint = await canvas.evaluate((element: HTMLCanvasElement) => {
          const { width, height } = element;
          const pixels = element.getContext('2d')!.getImageData(0, 0, width, height).data;
          let left = width,
            right = 0,
            top = height,
            bottom = 0;
          for (let i = 0; i < pixels.length; i += 4) {
            if (pixels[i]! > 32 || pixels[i + 1]! < 220 || pixels[i + 2]! > 32) continue;
            const x = (i / 4) % width,
              y = Math.floor(i / 4 / width);
            left = Math.min(left, x);
            right = Math.max(right, x + 1);
            top = Math.min(top, y);
            bottom = y + 1;
          }
          return {
            left: left / width,
            top: top / height,
            width: (right - left) / width,
            height: (bottom - top) / height,
          };
        });
        const target = (await box.boundingBox())!;
        expect(Math.abs(target.x - c.x - c.width * paint.left)).toBeLessThan(3);
        expect(Math.abs(target.y - c.y - c.height * paint.top)).toBeLessThan(3);
        expect(Math.abs(target.width - c.width * paint.width)).toBeLessThan(4);
        expect(Math.abs(target.height - c.height * paint.height)).toBeLessThan(4);
        await page.mouse.move(c.x + c.width / 2, c.y + c.height / 2);
        await expect.poll(() => box.evaluate((b) => b.matches(':hover'))).toBe(true);
        await page.mouse.move(c.x + c.width / 2, c.y + c.height / 2 + 25);
        await expect.poll(() => box.evaluate((b) => b.matches(':hover'))).toBe(false);
      }
      await selectRatio('16:9');
      const beforeZoom = (await canvas.boundingBox())!;
      await picker(page, 'Preview zoom').selectOption('1.5');
      await expect
        .poll(async () => (await canvas.boundingBox())!.width / beforeZoom.width)
        .toBeCloseTo(1.5, 1);
      await box.scrollIntoViewIfNeeded();
      await box.click();
      const b = (await box.boundingBox())!;
      await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
      await page.mouse.down();
      await page.mouse.move(b.x + b.width / 2 + 34, b.y + b.height / 2 + 16);
      await expect.poll(async () => (await box.boundingBox())!.x - b.x).toBeCloseTo(34, 0);
      await page.mouse.up();
      await expect(x).not.toHaveValue('0');
      const moved = await x.inputValue();
      await page.keyboard.press('Control+z');
      await expect(x).toHaveValue('0');
      await page.keyboard.press('Control+y');
      await expect(x).toHaveValue(moved);
      await box.press('Shift+F10');
      await page.keyboard.press('Escape');
      await expect(box).toBeFocused();
      await expect(exit).toBeInViewport();
      await picker(page, 'Preview zoom').selectOption('1');
      await capture(page, 'toolbox-' + colorScheme + '-precision');
      await picker(page, 'Preview zoom').selectOption('1.5');
      await page.setViewportSize({ width: 820, height: 670 });
      await page.mouse.wheel(0, 1200);
      await expect(exit).toBeInViewport();
      await exit.click();
      await expect(button(page, 'Fullscreen')).toBeFocused();
      await page.keyboard.press('Alt+Enter');
      await expect(exit).toBeVisible();
      await page.keyboard.press('Escape');
      await expect(exit).toHaveCount(0);
      await expect(x).toHaveValue(moved);
      await expect(picker(page, 'Preview zoom')).toHaveValue('1.5');
    },
  );
}

test('toolbox restores browser fullscreen after external exit', async ({ page }) => {
  await page.goto(groupUrl);
  await create(page, 'lazer', 'Window');
  await button(page, 'Fullscreen').click();
  await expect(button(page, 'Exit fullscreen')).toBeInViewport();
  await expect
    .poll(() => page.evaluate(() => document.fullscreenElement === document.documentElement))
    .toBe(true);
  await page.evaluate(() => document.exitFullscreen());
  await expect(button(page, 'Fullscreen')).toBeVisible();
});
test('toolbox keeps layer commands out of fixed stable layouts', async ({ page }) => {
  await setup(page);
  await page.goto(groupUrl);
  await create(page, 'stable', 'Fixed');
  await expect(button(page, 'Actions')).toHaveCount(0);
  await button(page, 'Health bar').press('Shift+F10');
  await expect(page.getByRole('dialog', { name: 'Layer actions' })).toHaveCount(0);
  await button(page, 'Help').click();
  await expect(page.getByText('Stable uses fixed positions')).toBeVisible();
});
for (const colorScheme of ['dark', 'light'] as const) {
  test(
    'toolbox-' + colorScheme + ' opens layer commands and protects linked layers',
    async ({ page }) => {
      await setup(page, colorScheme);
      await page.goto(groupUrl);
      await create(page, 'lazer', 'Broadcast');
      const player = button(page, 'Position Player Info');
      const row = button(page, 'Player Info global');
      const map = button(page, 'Current Map Info global');
      const menu = page.getByRole('dialog', { name: 'Layer actions' });
      const action = (name: string) => menu.getByRole('button', { name, exact: true });
      await button(page, 'Add Player Info').click();
      await button(page, 'Add Current Map Info').click();
      await row.click({ button: 'right' });
      await expect(menu).toBeVisible();
      await expect(row).toHaveAttribute('aria-pressed', 'true');
      await capture(page, 'toolbox-' + colorScheme + '-actions');
      await page.keyboard.press('Escape');
      await expect(row).toBeFocused();
      await player.press('Shift+F10');
      await action('Center').press('Enter');
      await expect(player).toBeFocused();
      const x = page.getByLabel('X', { exact: true });
      await expect(x).toHaveValue('0');
      await page.keyboard.press('Control+z');
      await expect(x).toHaveValue('24');
      await page.keyboard.press('Control+y');
      await expect(x).toHaveValue('0');
      const nested = button(page, 'Player Name global · Nested');
      await nested.press('Shift+F10');
      await expect(menu.getByText('Align to parent')).toBeVisible();
      await action('Lock layer').click();
      await row.press('Shift+F10');
      await expect(action('Remove')).toBeDisabled();
      await expect(action('Edit properties')).toBeDisabled();
      await page.keyboard.press('Escape');
      await player.press('ArrowRight');
      await button(page, 'Player Name · Locked global · Nested').press('Shift+F10');
      await action('Unlock layer').click();
      await row.click();
      await expect(x).toHaveValue('0');
      await map.press('ContextMenu');
      await expect(action('Move down')).toBeDisabled();
      await action('Lock layer').click();
      const locked = button(page, 'Current Map Info · Locked global');
      await expect(locked).toBeFocused();
      await expect(button(page, 'delete layer')).toBeDisabled();
      await row.press('Shift+F10');
      await expect(action('Move down')).toBeDisabled();
      await action('Duplicate').press('Enter');
      await expect(row).toHaveCount(2);
      await expect(row.nth(1)).toBeFocused();
      await expect(locked).toBeVisible();
      await button(page, 'Undo').click();
      await expect(row).toHaveCount(1);
      await expect(locked).toBeVisible();
      await button(page, 'Redo').click();
      await expect(locked).toBeVisible();
      await row.nth(1).press('Shift+F10');
      await action('Remove').click();
      await expect(locked).toBeFocused();
      await locked.press('Shift+F10');
      await action('Unlock layer').click();
      await button(page, 'Actions').click();
      await action('Move up').click();
      await expect(map).toBeFocused();
      await button(page, 'Collapse properties').click();
      await map.press('Shift+F10');
      await action('Edit properties').press('Enter');
      await expect(button(page, 'Collapse properties')).toBeFocused();
      await page.setViewportSize({ width: 560, height: 640 });
      await row.press('Shift+F10');
      await action('Remove').focus();
      await expect(action('Remove')).toBeInViewport();
      await capture(page, 'toolbox-' + colorScheme + '-narrow');
      await page.keyboard.press('Escape');
      await expect(row).toBeFocused();
      await button(page, 'Help').press('Enter');
      await expect(page.getByText(/With either focused/)).toBeVisible();
      await capture(page, 'toolbox-' + colorScheme + '-help');
      await page.keyboard.press('Escape');
      await expect(button(page, 'Help')).toBeFocused();
    },
  );
}

test('toolbox adds linked HUD groups as single edits and restores saved groups', async ({
  page,
}) => {
  await setup(page);
  await page.addInitScript(() => {
    localStorage.setItem('studioSearch', '1');
    localStorage.setItem('groupFixture', 'first');
    const paint = CanvasRenderingContext2D.prototype.fillText;
    CanvasRenderingContext2D.prototype.fillText = function (text, ...args) {
      if (this.canvas.getAttribute?.('aria-label') === 'Gameplay preview') {
        const recent = JSON.parse(this.canvas.dataset.painted ?? '[]') as string[];
        this.canvas.dataset.painted = JSON.stringify([...recent.slice(-40), text]);
      }
      paint.call(this, text, ...args);
    };
  });
  await page.goto(groupUrl);
  await create(page, 'lazer', 'Broadcast');
  const player = button(page, 'Position Player Info');
  const map = button(page, 'Position Current Map Info');
  const x = page.getByLabel('X', { exact: true });
  await button(page, 'Add Player Info').press('Enter');
  await expect(player).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByRole('button', { name: 'Player Info global', exact: true })).toBeFocused();
  await player.press('Shift+ArrowRight');
  await expect(x).toHaveValue('34');
  await button(page, 'Undo').click();
  await expect(x).toHaveValue('24');
  await button(page, 'Redo').click();
  await expect(x).toHaveValue('34');
  await button(page, 'Add Current Map Info').click();
  await expect(map).toHaveAttribute('aria-pressed', 'true');
  await button(page, 'Undo').click();
  await expect(map).toHaveCount(0);
  await expect(player).toBeVisible();
  await button(page, 'Redo').click();
  await expect(map).toBeVisible();
  await button(page, 'Save edits').click();
  await button(page, 'Save in Studio').click();
  await expect(page.getByText('Saved “Broadcast” in Skin Studio.')).toBeVisible();
  await button(page, 'Undo').click();
  await button(page, 'Switch skin').click();
  await button(page, 'Restore saved edits').click();
  await button(page, 'Restore saved version').click();
  await expect(map).toBeVisible();
  await player.click();
  await expect(x).toHaveValue('34');
  const watch = async () => {
    await button(page, 'Change map or replay').click();
    await page.getByRole('button', { name: /^Watch .*Afterglow/ }).click();
  };
  await watch();
  const canvas = page.locator('canvas[aria-label="Gameplay preview"]');
  const painted = () => canvas.getAttribute('data-painted').then((s) => JSON.parse(s ?? '[]'));
  await expect
    .poll(painted)
    .toEqual(expect.arrayContaining(['Nori', 'Afterglow', 'Beyond', '★ 5.60', '2:58', 'OD 7.0']));
  await button(page, 'Player flag').click();
  await expect(picker(page, 'Flag country').locator('option:checked')).toContainText('Japan');
  await page.keyboard.press('Escape');
  await map.click();
  await expect(
    page.getByRole('button', { name: 'Current Map Info global', exact: true }),
  ).toBeInViewport();
  await page.mouse.move(0, 0);
  await expect(page.getByRole('button', { name: 'Add Current Map Info' })).toBeVisible();
  await capture(page, 'toolbox-editor');
  await button(page, 'Preview').click();
  await capture(page, 'toolbox-preview');
  await page.evaluate(() => localStorage.setItem('groupFixture', 'second'));
  await watch();
  await expect
    .poll(painted)
    .toEqual(expect.arrayContaining(['Rin', 'Daybreak', 'Normal', '★ —', 'OD 5.0']));
  await button(page, 'Player flag').click();
  await expect(picker(page, 'Flag country').locator('option:checked')).toContainText(
    'No saved country',
  );
  await page.keyboard.press('Escape');
  await capture(page, 'toolbox-unavailable');
  await button(page, 'Export skin').click();
  await button(page, 'Export .osk').click();
  await expect(page.getByText('Skin archive exported.')).toBeVisible();
  const raw = await page.evaluate(() =>
    atob(JSON.parse(localStorage.getItem('exported')!)['MainHUDComponents.json']),
  );
  expect(raw).toContain('PlayerTeamFlag');
  expect(raw).toContain('{DifficultyName}');
  expect(raw).not.toMatch(/Studio[.]|Nori|Afterglow|Daybreak/);
});
test('toolbox opens the full replay cards in Studio and watches without changing the draft', async ({
  page,
}) => {
  await setup(page);
  await page.addInitScript(() => localStorage.setItem('studioSearch', '1'));
  await page.goto(studioUrl);
  await create(page, 'lazer', 'My draft');
  await button(page, 'Change map or replay').click();
  const search = page.getByRole('searchbox', { name: 'Search replays', exact: true });
  await expect(search).toBeFocused();
  await search.fill('Afterglow');
  await expect(page.getByText('256.5 pp', { exact: true })).toBeVisible();
  await expect(page.getByText('98.42%', { exact: true })).toBeVisible();
  await expect(picker(page, 'Sort by')).toBeVisible();
  await button(page, 'Player').click();
  await expect(page.getByRole('button', { name: /^nori$/i })).toHaveCount(1);
  await button(page, 'NORI').click();
  await expect(button(page, 'Player')).toHaveText('Nori');
  await page.getByRole('button', { name: /^Watch .*Afterglow/ }).click();
  await expect(page.getByRole('heading', { name: 'My draft', exact: true })).toBeVisible();
  await button(page, 'Change map or replay').click();
  await expect(search).toBeFocused();
  await expect(search).toHaveValue('Afterglow');
  await expect(button(page, 'Player')).toHaveText('Nori');
  await expect(button(page, 'Back to workspace')).toBeVisible();
});
test('toolbox edits, recovers and compares skins at the same ratio', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await setup(page);
  await page.goto(toolbox);
  await page.getByRole('link', { name: 'Open Skin Studio' }).click();
  await create(page, 'lazer', 'Afterglow');
  await expect(page.getByLabel('X', { exact: true })).toBeVisible();
  const x = page.getByLabel('X', { exact: true });
  await x.fill('64');
  await x.press('Enter');
  await x.blur();
  await expect(x).toHaveValue('64');
  await button(page, 'Save checkpoint').click();
  await expect(page.getByText(/Preview checkpoint saved/)).toBeVisible();
  await page.mouse.move(0, 0);
  await capture(page, 'toolbox-A');
  await button(page, 'Preview').click();
  await expect(x).toHaveCount(0);
  await capture(page, 'toolbox-B');
  await picker(page, 'Aspect ratio').selectOption('4:3');
  const canvas = page.locator('canvas[aria-label="Gameplay preview"]');
  await expect
    .poll(async () => {
      const box = await canvas.boundingBox();
      return box!.width / box!.height;
    })
    .toBeCloseTo(4 / 3, 2);
  await button(page, 'Edit').click();
  await page.evaluate(() => Reflect.get(window, 'emitDrop')());
  await button(page, 'Add images to HUD').click();
  await expect(page.getByText(/decor.png/).first()).toBeVisible();
  await button(page, 'skin.ini').click();
  await page.goBack();
  await expect(canvas).toBeVisible();
  await button(page, 'skin.ini').click();
  const ini = page.getByLabel('skin.ini source');
  await ini.fill('[General]\nName: Afterglow\nAuthor: Nori');
  await expect(page.getByText(/Working copy saved/)).toBeVisible();

  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Open Skin Studio' }).click();
  await expect(ini).toHaveValue(/Nori/);

  await page.reload();
  await button(page, 'skin.ini').click();
  await expect(ini).toHaveValue(/Nori/);
  await button(page, 'Switch skin').click();
  await create(page, 'stable', 'Sunset');
  await picker(page, 'Scene').selectOption('song-select');
  await button(page, 'Open song').click();
  await button(page, 'Mods').click();
  await button(page, 'Close menu').click();
  await picker(page, 'Scene').selectOption('hud');
  await expect(page.getByText(/Stable fixes/)).toBeVisible();
  await button(page, 'Element library').click();
  await button(page, 'Choose donor for bulk copy').click();
  await page.getByRole('button', { name: /^Afterglow · Working copy/ }).click();
  await expect(button(page, 'Copy 1 to draft')).toBeVisible();
  await button(page, 'Copy 1 to draft').click();
  await button(page, 'Workspace').click();
  await button(page, 'Compare').click();
  await expect(page.locator('canvas[aria-label="Comparison preview"]')).toBeVisible();
  await capture(page, 'toolbox-C');
  await button(page, 'Split wipe').click();
  const split = page.getByRole('slider', { name: 'Comparison split' });
  await split.press('ArrowRight');
  await expect(split).toHaveValue('0.505');
  const amount = page.getByLabel('Comparison split percentage');
  await expect(amount).toHaveValue('50.5');
  await amount.fill('67.5');
  await amount.press('Enter');
  await expect(split).toHaveValue('0.675');
  await button(page, 'Export skin').click();
  await button(page, 'Export .osk').click();
  await expect
    .poll(() => page.evaluate(() => localStorage.getItem('exported')))
    .toContain('decor.png');
  expect(errors).toEqual([]);
});

test('Viewer edits the right client, and favorites survive removal, movement and a restart', async ({
  page,
}) => {
  await setup(page);
  await page.goto(toolbox + '#replay-viewer');
  await button(page, 'Skins').click();
  const row = page.getByRole('button', { name: /^Sky.*Nori.*osu!lazer/ });
  await row.click({ button: 'right' });
  await capture(page, 'viewer-edit');
  await button(page, 'Edit in Skin Studio').click();
  await expect(page.getByText(/osu!lazer.*Working copy saved/)).toBeVisible();
  await button(page, 'Favorite skin').click();
  await button(page, 'Element library').click();
  await button(page, 'Favorite element').click();
  await page.evaluate(() => localStorage.setItem('id', ''));
  await button(page, 'Favorites').click();
  await expect(page.getByText(/Source unavailable/)).toHaveCount(2);
  await page.reload();
  await page.evaluate(() => localStorage.setItem('id', 'new-location'));
  await button(page, 'Favorites').click();
  await expect(page.getByText(/osu!lazer · Installed/)).toHaveCount(2);
  await expect(page.getByText('cursor.png', { exact: true })).toBeVisible();
  await expect(page.getByText(/Source unavailable/)).toHaveCount(0);
});

test('a stale library list resumes the newest revision, then protects both editors', async ({
  page,
  context,
}) => {
  await page.goto(studioUrl);
  await create(page, 'lazer', 'Two windows');
  const second = await context.newPage();
  await second.goto(studioUrl);
  await button(second, 'Switch skin').click();
  await expect(second.getByRole('button', { name: /^Two windows · Working copy/ })).toBeVisible();
  async function coordinate(tab: Page, value: string) {
    const x = tab.getByRole('spinbutton', { name: 'X', exact: true });
    await x.fill(value);
    await x.blur();
    await expect(x).toHaveValue(value);
  }
  await coordinate(page, '213');
  await expect(page.getByText(/Working copy saved/)).toBeVisible();
  await second.getByRole('button', { name: /^Two windows · Working copy/ }).click();
  await expect(second.getByRole('spinbutton', { name: 'X', exact: true })).toHaveValue('213');
  await coordinate(second, '341');
  await expect(second.getByText(/Working copy saved/)).toBeVisible();
  await coordinate(page, '291');
  await expect(page.getByText(/changed in another window/)).toBeVisible();
  await picker(page, 'Manage skin').selectOption('copy');
  await button(page, 'Duplicate').click();
  await expect(page.getByText(/Working copy saved/)).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Two windows copy' })).toBeVisible();
  await button(page, 'Switch skin').click();
  await expect(page.getByRole('button', { name: /^Two windows.*Working copy/ })).toHaveCount(2);
});

test('toolbox · HUD library renders the selection and thumbnails without changing the replay', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.setViewportSize({ width: 1640, height: 960 });
  await page.goto(studioUrl);
  await create(page, 'lazer', 'Element preview');
  await picker(page, 'Preview mode').selectOption('1');
  await expect(picker(page, 'Preview mode')).toHaveValue('1');
  const playhead = page.getByRole('slider', { name: /^\d+:\d+/ });
  const time = await playhead.inputValue();
  await button(page, 'Element library').click();
  const search = page.getByRole('searchbox', { name: 'Search elements' });
  await search.fill('progr');
  const choice = button(page, 'Default Song Progress Lazer component');
  await choice.click();
  await expect(choice.locator('canvas')).toBeVisible();
  const preview = page.getByLabel('Default Song Progress preview', { exact: true });
  await expect(preview).toBeVisible();
  const pixels = () => preview.evaluate((n: HTMLCanvasElement) => n.toDataURL());
  const before = await pixels();
  await capture(page, 'hud-progress');
  await page.getByRole('slider', { name: 'Sample position' }).press('Home');
  await expect.poll(pixels).not.toEqual(before);
  await page.getByRole('button', { name: /^Legacy Song Progress/ }).click();
  await expect(page.getByLabel('Legacy Song Progress preview', { exact: true })).toBeVisible();
  await page
    .getByRole('button', { name: /^LegacyHealthDisplay/ })
    .first()
    .click();
  await expect(page.getByLabel('LegacyHealthDisplay preview', { exact: true })).toBeVisible();
  await expect(button(page, 'Edit on map')).toBeVisible();
  await search.fill('BigBlackBox');
  await expect(page.getByText(/Visual preview unavailable/)).toBeVisible();
  await expect(button(page, 'Add to HUD')).toHaveCount(0);
  await button(page, 'Workspace').click();
  await expect(playhead).toHaveValue(time);
  await button(page, 'Element library').click();
  await search.fill('DefaultSongProgress');
  await expect(preview).toBeVisible();
  await button(page, 'Add to HUD').click();
  await expect(page.getByRole('button', { name: 'Position Song Progress' }).last()).toBeVisible();
  await button(page, 'Undo').click();
});

test('lazer layer anchors support dragging, starring, and copying from a saved donor', async ({
  page,
}) => {
  await page.goto(studioUrl);
  await create(page, 'lazer', 'North');
  const anchor = page.getByRole('button', { name: 'Position Score Counter' }).first();
  const box = await anchor.boundingBox();
  if (!box) throw Error('Missing anchor');
  const x = page.getByRole('spinbutton', { name: 'X', exact: true });
  const before = Number(await x.inputValue());
  await page.mouse.move(box.x + 10, box.y + 10);
  await page.mouse.down();
  await page.mouse.move(box.x - 45, box.y + 60, { steps: 6 });
  await page.mouse.up();
  await expect.poll(async () => Number(await x.inputValue())).toBeLessThan(before);
  await button(page, 'Favorite HUD layer').click();
  await button(page, 'Switch skin').click();
  await create(page, 'lazer', 'South');
  await button(page, 'Favorites').click();
  await button(page, 'Use as Skin 2').click();
  await expect(button(page, 'Copy HUD layer')).toBeVisible();
  await expect(page.getByLabel(/ScoreCounter preview/)).toBeVisible();
  await button(page, 'Compare on map').click();
  await button(page, 'Comparison assets').click();
  await button(page, 'Copy HUD layer').click();
  await expect(page.getByText(/and its linked artwork/)).toBeVisible();
  await button(page, 'Undo').click();
  await button(page, 'Workspace').click();
  await button(page, 'Edit').click();
  await expect(x).toHaveValue(String(before));
});
test('manage, rename and deliberately replace a draft, restore prior version and preview each mode', async ({
  page,
}) => {
  await page.goto(studioUrl);
  await create(page, 'stable', 'First');
  await picker(page, 'Manage skin').selectOption('rename');
  await page.getByLabel('Skin name', { exact: true }).fill('Renamed');
  await button(page, 'Rename').click();
  await expect(page.getByRole('heading', { name: 'Renamed' })).toBeVisible();
  await picker(page, 'Manage skin').selectOption('copy');
  await button(page, 'Duplicate').click();
  await expect(page.getByRole('heading', { name: 'Renamed copy' })).toBeVisible();
  for (const mode of ['1', '2', '3']) {
    await picker(page, 'Preview mode').selectOption(mode);
    await expect(picker(page, 'Preview mode')).toHaveValue(mode);
    await button(page, 'Save checkpoint').click();
  }
  const hit = page.getByRole('spinbutton', { name: 'HitPosition' });
  await hit.fill('410');
  await hit.blur();
  await picker(page, 'Manage skin').selectOption('overwrite');
  await button(page, 'Confirm overwrite').click();
  await button(page, 'skin.ini').click();
  await expect(page.getByLabel('skin.ini source')).toHaveValue(/HitPosition: 410/);
  await button(page, 'Switch skin').click();
  await button(page, 'Restore previous revision').first().click();
  await button(page, 'skin.ini').click();
  await expect(page.getByLabel('skin.ini source')).not.toHaveValue(/HitPosition/);
});

test('favorite follows the original widget, including after moving a duplicate above it', async ({
  page,
}) => {
  await page.goto(studioUrl);
  await create(page, 'lazer', 'Layers');
  const x = page.getByRole('spinbutton', { name: 'X', exact: true });
  await x.fill('-123');
  await x.blur();
  await button(page, 'Favorite HUD layer').click();
  await button(page, 'duplicate layer').click();
  const counters = page.getByRole('button', { name: /^Score Counter/ });
  await counters.nth(1).click();
  await x.fill('-456');
  await x.blur();
  await button(page, 'up layer').click();
  await expect(x).toHaveValue('-456');
  await expect(button(page, 'Favorite HUD layer')).toBeVisible();
  await expect(page.getByText(/Working copy saved/)).toBeVisible();
  await page.reload();
  await counters.first().click();
  await expect(x).toHaveValue('-456');
  await expect(button(page, 'Favorite HUD layer')).toBeVisible();
  await counters.nth(1).click();
  await expect(x).toHaveValue('-123');
  await expect(button(page, 'Unfavorite HUD layer')).toBeVisible();
  await button(page, 'Favorites').click();
  await button(page, 'Open').click();
  await button(page, 'Edit on map').click();
  await expect(x).toHaveValue('-123');
});

test('static SVG imports select the exact PNG and preserve the complete slot until Apply', async ({
  page,
}) => {
  await setup(page);
  await page.goto(studioUrl);
  await create(page, 'stable', 'Garden');
  await button(page, 'Element library').click();
  await page.getByRole('searchbox', { name: 'Search elements' }).fill('menu-back');
  await button(page, 'Apply replacement').click();
  await expect(page.getByText(/Replace 4 files in menu-back with 4/)).toBeVisible();
  const filter = page.getByRole('searchbox', { name: 'Search sources' });
  await filter.fill('different');
  const select = (content: string) =>
    page
      .locator('input[accept=".svg"]')
      .setInputFiles({ name: 'ring.svg', mimeType: 'image/svg+xml', buffer: Buffer.from(content) });
  const root = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">';
  await select(root + '<image href="https://invalid.example/no"/><script/></svg>');
  await expect(page.getByText(/Use a static SVG/)).toBeVisible();
  await expect(filter).toHaveValue('different');
  await select(root.replace('24 24', '9000 9000') + '<circle r="1"/></svg>');
  await expect(page.getByText(/4096 pixels/)).toBeVisible();
  await select(root + '<rect/></svg>');
  await expect(page.getByText(/rendered no visible pixels/)).toBeVisible();
  for (const invalid of [
    'fill="rgb(var(--x),0,0)"',
    'stroke="url(#x)"',
    'fill="rgba(0,0,255,2)"',
    'transform="translate(1 2) url(#x)"',
    'transform="matrix(1 2 3)"',
    'transform="rotate(1e999)"',
  ]) {
    await select(root + '<rect width="24" height="24"/><circle r="1" ' + invalid + '/></svg>');
    await expect(page.getByText(/Use a static SVG/)).toBeVisible();
    await expect(filter).toHaveValue('different');
  }
  await select(root + '<g transform="scale(128)"><circle transform="scale(128)" r="1"/></g></svg>');
  await expect(page.getByText(/Simplify extreme or collapsed transforms/)).toBeVisible();
  await select(
    root.replace('24 24"', '100000 100000" width="1" height="1"') +
      '<rect width="100000" height="100000" fill="rgb(255, 0, 0)"/></svg>',
  );
  await expect(page.getByText(/Saved ring.png · 1 × 1/)).toBeVisible();
  await expect(filter).toHaveValue('');
  await expect(page.getByText(/Replace 4 files in menu-back with 1 · ring/)).toBeVisible();
  const active = page
    .getByRole('button', { name: /^ring Toolbox upload/, pressed: true })
    .locator('img');
  const pixel = (point = 12) =>
    active.evaluate(async (img: HTMLImageElement, coordinate) => {
      await img.decode();
      const canvas = document.createElement('canvas');
      const ctx = canvas.getContext('2d')!;
      ctx.drawImage(img, 0, 0);
      return [...ctx.getImageData(coordinate, coordinate, 1, 1).data];
    }, point);
  await expect.poll(() => pixel(0)).toEqual([255, 0, 0, 255]);
  await select(
    root +
      '<g transform="translate(8 11) rotate(90,4,4)" fill="rgba(0,0,255,0.5)">' +
      '<g transform="matrix(1 0 0 1 -3 0)"><circle transform="scale(2)" cx="2" cy="2" r="1.25"/></g></g></svg>',
  );
  await expect(page.getByText(/Saved ring.png · 24 × 24/)).toBeVisible();
  await expect.poll(() => pixel()).toEqual([0, 0, 255, 128]);
  expect(await pixel(2)).toEqual([0, 0, 0, 0]);
  await button(page, 'Apply replacement').click();
  await expect(page.getByText(/Replace 1 files in menu-back with 1/)).toBeVisible();
  await button(page, 'Undo').click();
  await expect(page.getByText(/Replace 4 files in menu-back with 1/)).toBeVisible();
  await page.reload();
  await button(page, 'Element library').click();
  await page.getByRole('searchbox', { name: 'Search elements' }).fill('menu-back');
  await picker(page, 'Sources').selectOption('upload');
  await expect(page.getByRole('button', { name: /^ring Toolbox upload/ })).toHaveCount(2);
});

test('toolbox mixer groups variants, restores disabled originals and honors undo', async ({
  page,
}) => {
  await setup(page);
  await page.goto(studioUrl);
  await create(page, 'stable', 'Afterglow');
  await button(page, 'Element library').click();
  const search = page.getByRole('searchbox').first();
  await search.fill('menu-back');
  await expect(button(page, 'Apply replacement')).toBeVisible();
  await expect(page.getByText(/Replace 0 files in menu-back with 4/)).toBeVisible();
  await capture(page, 'toolbox-mixer');
  await button(page, 'Apply replacement').click();
  await expect(page.getByText(/Replace 4 files in menu-back with 4/)).toBeVisible();
  await button(page, 'Resize & edit frames').click();
  await picker(page, 'Frame').selectOption('1');
  await button(page, 'Make static').click();
  await expect(page.getByText(/Replace 2 files in menu-back with 4/)).toBeVisible();
  await expect(page.getByText(/Working copy saved/)).toBeVisible();
  await page.reload();
  await button(page, 'Element library').click();
  await button(page, 'Resize & edit frames').click();
  await button(page, 'Restore animation').click();
  await expect(page.getByText(/Replace 4 files in menu-back with 4/)).toBeVisible();
  await button(page, 'Undo').click();
  await expect(page.getByText(/Replace 2 files in menu-back with 4/)).toBeVisible();
  await button(page, 'Redo').click();
  await expect(page.getByText(/Replace 4 files in menu-back with 4/)).toBeVisible();
  await expect(button(page, 'Close image tools')).toBeVisible();
  await button(page, 'Preview animation').click();
  await button(page, 'Apply animation').click();
  await expect(page.getByText(/Replace 8 files in menu-back with 4/)).toBeVisible();
  await button(page, 'Add to order').click();
  await button(page, 'Save order (1)').click();
  await page.evaluate(() => Reflect.get(window, 'emitDrop')());
  await button(page, 'Save to Toolbox uploads').click();
  await picker(page, 'Sources').selectOption('upload');
  await expect(page.getByText('Toolbox upload', { exact: true })).toBeVisible();
  await button(page, 'Apply replacement').click();
  await expect(page.getByText(/Replace 1 files in menu-back with 1/)).toBeVisible();
});

test('structured skin controls synchronize to raw source, scroll direction and undo', async ({
  page,
}) => {
  await setup(page);
  await page.goto(studioUrl);
  await create(page, 'lazer', 'Sync');
  await button(page, 'skin.ini').click();
  await button(page, 'Add combo color').click();
  const source = page.getByLabel('skin.ini source');
  await expect(source).toHaveValue(/Combo1: 255,119,170/);
  await page.getByRole('checkbox', { name: 'Cursor spin' }).click();
  await expect(source).toHaveValue(/CursorRotate: 0/);
  await button(page, 'Mania lanes').click();
  await picker(page, 'Scroll direction').selectOption('1');
  const lane = page.getByLabel('Lane 1 width');
  await lane.fill('45');
  await lane.blur();
  await expect(source).toHaveValue(/ColumnWidth: 44,30,30,30/);
  await expect(source).toHaveValue(/UpsideDown: 1/);
  await button(page, 'Undo').click();
  await expect(source).not.toHaveValue(/ColumnWidth/);
  await source.fill('[Mania]\nKeys: 4\nColumnWidth: 64,64,64,64\nUpsideDown: 0');
  await expect(lane).toHaveValue('64');
  await expect(picker(page, 'Scroll direction')).toHaveValue('0');
  await button(page, 'Examples').click();
  await expect(page.getByText('Replay player', { exact: true })).toBeVisible();
});
test('Studio retains separate skin, asset and replay searches and compares without leaving the draft', async ({
  page,
}) => {
  await setup(page);
  await page.addInitScript(() => localStorage.setItem('extraSkins', '105'));
  await page.goto(studioUrl);
  const search = page.getByRole('searchbox', { name: 'Search skins' });
  const client = picker(page, 'Game client');
  const size = picker(page, 'Skins per page');
  await expect(size).toHaveValue('36');
  await client.selectOption('lazer');
  await search.fill('Pearl');
  await size.selectOption('100');
  const skins = page.getByRole('button', { name: /^Pearl \d+ · Nori · osu!lazer/ });
  await expect(skins).toHaveCount(100);
  await skins.first().press('Enter');
  await button(page, 'Element library').click();
  const query = page.getByRole('searchbox', { name: 'Search elements' });
  await query.fill('cursor');
  await button(page, 'Sounds').click();
  await expect(query).toHaveValue('');
  await query.fill('drum');
  await button(page, 'Workspace').click();
  await button(page, 'Change map or replay').click();
  await picker(page, 'Game client').selectOption('stable');
  await button(page, 'Back to workspace').click();
  await button(page, 'Change map or replay').click();
  await expect(client).toHaveValue('stable');
  await button(page, 'Back to workspace').click();
  await button(page, 'Split wipe').click();
  await button(page, 'Choose Skin 2').click();
  await expect(search).toHaveValue('Pearl');
  await expect(client).toHaveValue('lazer');
  await expect(size).toHaveValue('100');
  await expect(button(page, 'Skin 2')).toHaveCount(0);
  await skins.last().click();
  await expect(page.getByRole('slider', { name: 'Comparison split' })).toBeVisible();
  const slider = page.getByRole('slider', { name: 'Skin 2 volume' });
  await slider.fill('0.32');
  for (const name of ['Skin 2', 'Both skins', 'Mute both', 'Current skin']) {
    await button(page, name).click();
    await expect(button(page, name)).toHaveAttribute('aria-pressed', 'true');
    await expect(slider).toHaveValue('0.32');
  }
  const surfaces = page.locator('canvas[aria-label]');
  const measure = () =>
    surfaces.evaluateAll((list) =>
      list.map((el) => [el.clientWidth, (el as HTMLCanvasElement).width]),
    );
  await expect.poll(async () => (await measure()).filter(([w]) => !!w).length).toBe(2);
  await button(page, 'Viewer options').click();
  await picker(page, 'Render quality').selectOption('0.5');
  await page.keyboard.press('Escape');
  await expect
    .poll(async () => (await measure()).every(([w, pixels]) => Math.abs(w! - pixels! * 2) <= 1))
    .toBe(true);
  await button(page, 'Element library').click();
  await expect(query).toHaveValue('cursor');
  await button(page, 'Sounds').click();
  await expect(query).toHaveValue('drum');
  await button(page, 'Skin library').click();
  await expect(search).toHaveValue('Pearl');
  await expect(size).toHaveValue('100');
});
test('cancel a pending comparison without redirecting to the element library', async ({ page }) => {
  await setup(page);
  await page.goto(studioUrl);
  await create(page, 'lazer', 'Original');
  await button(page, 'Compare').click();
  await button(page, 'Choose Skin 2').click();
  await page.evaluate(() => localStorage.setItem('delayImport', 'true'));
  await page.getByRole('button', { name: /^Sky · Nori · osu!lazer/ }).click();
  await page.waitForFunction(() => 'completeImport' in window);
  await button(page, 'Cancel comparison selection').click();
  await page.evaluate(() => (window as unknown as { completeImport: () => void }).completeImport());
  await expect(button(page, 'Save edits')).toBeEnabled();
  await expect(button(page, 'Choose Skin 2')).toBeVisible();
});
test('annotated examples support pointer and keyboard selection, adding one real layer and undo', async ({
  page,
}) => {
  await page.goto(studioUrl);
  await create(page, 'lazer', 'Recording');
  await button(page, 'Examples').click();
  const preview = button(page, 'Interact with preview');
  const bounds = (await preview.boundingBox())!;
  await preview.click({
    position: { x: (bounds.width * 1023) / 1280, y: (bounds.height * 167) / 720 },
  });
  await expect(button(page, '3 · Drum inputs')).toHaveAttribute('aria-pressed', 'true');
  await button(page, '5 · Tempo').press('Enter');
  await button(page, 'Add to Recording').click();
  await expect(picker(page, 'Preview mode')).toHaveValue('1');
  await expect(button(page, 'Undo')).toBeEnabled();
  await button(page, 'Undo').click();
  await button(page, 'Examples').click();
  await expect(button(page, '5 · Tempo')).toHaveAttribute('aria-pressed', 'true');
  await button(page, '2 · Country flag').click();
  await button(page, 'Add to Recording').click();
  await expect(button(page, 'Undo')).toBeEnabled();
  await button(page, 'Player flag').click();
  await expect(page.getByLabel('Flag country')).toBeVisible();
  await page.keyboard.press('Escape');
  await button(page, 'Undo').click();
  await button(page, 'Examples').click();
  await button(page, 'Song select reading list').click();
  await button(page, '3 · Caption').click();
  await button(page, 'Add to Recording').click();
  await expect(picker(page, 'Scene')).toHaveValue('song-select');
  await button(page, 'Examples').click();
  await button(page, 'Personal artwork').click();
  await expect(button(page, 'Open workspace')).toBeVisible();
});
test('linked preview has one transport across Toolbox navigation', async ({ page }) => {
  await setup(page);
  await page.goto(studioUrl);
  await create(page, 'lazer', 'Linked');
  await button(page, 'Linked windows (0)').click();
  const opened = page.waitForEvent('popup');
  await button(page, 'Pop out replay').click();
  const child = await opened;
  await expect(child.locator('canvas[aria-label="Linked replay"]')).toBeVisible();
  await child.getByRole('slider', { name: /Window hitsounds/ }).press('End');
  await expect(page.getByRole('slider', { name: /Window 1 hitsounds/ })).toHaveValue('1');
  await button(page, 'Main only').click();
  await expect(child.getByRole('slider', { name: /Window hitsounds/ })).toHaveValue('0');
  await button(child, 'Play').click();
  await expect(button(page, 'Pause preview')).toBeVisible();
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await expect(button(child, 'Pause')).toBeVisible();
  await button(child, 'Pause').click();
  await page.getByRole('link', { name: 'Open Skin Studio' }).click();
  await expect(button(page, 'Linked windows (1)')).toBeVisible();
  await button(page, 'Linked windows (1)').click();
  await button(page, 'Close window 1').click();
  await expect(button(page, 'Linked windows (0)')).toBeVisible();
  const again = page.waitForEvent('popup');
  await button(page, 'Pop out replay').click();
  const reopened = await again;
  await expect(reopened.locator('canvas[aria-label="Linked replay"]')).toBeVisible();
  await reopened.close();
  await expect(button(page, 'Linked windows (0)')).toBeVisible();
});

test('lazer saved layouts carry a custom position to another skin after restart with preview and undo', async ({
  page,
}) => {
  await setup(page);
  await page.goto(studioUrl);
  await create(page, 'lazer', 'Recording');
  const x = page.getByRole('spinbutton', { name: 'X', exact: true });
  const prior = await x.inputValue();
  await x.fill('143');
  await x.blur();
  await expect(x).toHaveValue('143');
  await button(page, 'Saved layouts').click();
  await page.getByLabel('Layout name', { exact: true }).fill('My HUD');
  await button(page, 'Save layout').click();
  await expect(page.getByText(/Saved layout “My HUD”/)).toBeVisible();
  await button(page, 'Saved layouts').click();
  await page.getByLabel('Layout name', { exact: true }).fill('My HUD');
  await button(page, 'Save layout').click();
  await expect(button(page, 'Confirm overwrite')).toBeVisible();
  await button(page, 'Cancel').click();
  await page.keyboard.press('Escape');
  await button(page, 'Switch skin').click();
  await create(page, 'lazer', 'Second');
  await page.reload();
  await expect(x).toHaveValue(prior);
  await button(page, 'Linked windows (0)').click();
  const w = await detach(page);
  await button(page, 'Saved layouts').click();
  await button(page, 'Preview layout').click();
  await expect(w.getByText(/Preview only · My HUD/)).toBeVisible();
  await expect(button(page, 'Undo')).toBeDisabled();
  await button(page, 'Cancel preview').click();
  await expect(x).toHaveValue(prior);
  await button(page, 'Saved layouts').click();
  await button(page, 'Preview layout').click();
  await button(page, 'Apply layout').click();
  await expect(x).toHaveValue('143');
  await expect(page.getByRole('heading', { name: 'Second', exact: true })).toBeVisible();
  await expect(w.getByText(/Working preview/)).toBeVisible();
  await button(page, 'Undo').click();
  await expect(x).toHaveValue(prior);
  await button(page, 'Saved layouts').click();
  await button(page, 'Delete layout').click();
  await button(page, 'Confirm delete').click();
  await expect(page.getByText(/No saved layouts/)).toBeVisible();
});
test('ten concurrent previews across Toolbox, mixed clients, and one capacity freed on close', async ({
  page,
}) => {
  test.setTimeout(60000);
  await setup(page);
  await page.goto(studioUrl);
  await create(page, 'lazer', 'Separate');
  await button(page, 'Linked windows (0)').click();
  const children: Page[] = [];
  for (let i = 0; i < 6; i++) children.push(await detach(page));
  const stable = children[0]!;
  await windowSkin(stable, 'Sky · osu!stable');
  await expect(stable.getByText(/Working preview · osu!stable/)).toBeVisible();
  await picker(stable, 'Preview stage').selectOption('mods');
  await expect(button(stable, 'Done')).toBeVisible();
  await expect(picker(children[1]!, 'Preview stage')).toHaveValue('song-select');
  await button(stable, 'Play').click();
  await expect(button(stable, 'Pause')).toBeVisible();
  await button(stable, 'Pause').click();
  await stable.getByRole('slider', { name: /Seek/ }).press('End');
  await picker(stable, 'Preview stage').selectOption('hud');
  const end = await stable.getByRole('slider', { name: 'Seek' }).getAttribute('max');
  await expect(children[1]!.getByRole('slider', { name: 'Seek' })).toHaveValue(end!);
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Open Replay Viewer' }).click();
  await button(page, 'Open replay').click();
  await button(page, 'Linked windows (0)').click();
  for (let i = 0; i < 4; i++) children.push(await detach(page));
  await expect(button(page, 'Pop out replay')).toBeDisabled();
  await expect(page.getByText(/All 10 previews are open/)).toBeVisible();
  await stable.close();
  await expect(button(page, 'Pop out replay')).toBeEnabled();
  children.push(await detach(page));
  await expect(button(page, 'Pop out replay')).toBeDisabled();
  for (const child of children) if (!child.isClosed()) await child.close();
  await expect(button(page, 'Linked windows (0)')).toBeVisible();
});

test('a stable popout reflects proposals, applied art and undo without leaving the song or Mods screen', async ({
  page,
}) => {
  await setup(page);
  await page.goto(studioUrl);
  await create(page, 'stable', 'Live');
  await button(page, 'Linked windows (0)').click();
  const pending = page.waitForEvent('popup');
  await button(page, 'Pop out replay').click();
  const child = await pending;
  const stage = picker(child, 'Preview stage');
  await stage.selectOption('song-select');
  const target = child.locator('canvas[aria-label="Linked song select"]');
  await expect(target).toBeVisible();
  const hit = button(child, 'Interact with preview');
  const box = await hit.boundingBox();
  if (!box) throw Error('Missing song select menu');
  await hit.click({ position: { x: box.height * (355 / 768), y: box.height * 0.93 } });
  await expect(stage).toHaveValue('mods');
  await button(child, 'Toggle mod').click();
  await button(child, 'Reset mods').click();
  await expect(child.getByText('No mods', { exact: true })).toBeVisible();
  await button(child, 'Done').click();
  await expect(stage).toHaveValue('song-select');
  const sampled = () =>
    target.evaluate((el: HTMLCanvasElement) => {
      const ctx = el.getContext('2d')!;
      return Array.from(
        ctx.getImageData(Math.round(el.width * 0.061), Math.round(el.height * 0.961), 1, 1).data,
      ).join(',');
    });
  await expect.poll(sampled).not.toBe('0,0,0,0');
  const before = await sampled();
  await button(page, 'Element library').click();
  await page.getByRole('searchbox').first().fill('menu-back');
  await button(page, 'Preview in linked windows').click();
  await expect(child.getByText(/Preview only · Sky/)).toBeVisible();
  await expect.poll(sampled).not.toBe(before);
  await expect(button(page, 'Undo')).toBeDisabled();
  await button(page, 'Show working copy').click();
  await expect.poll(sampled).toBe(before);
  await button(page, 'Apply replacement').click();
  await expect.poll(sampled).not.toBe(before);
  await button(page, 'Undo').click();
  await expect.poll(sampled).toBe(before);
  await stage.selectOption('results');
  const results = child.locator('canvas[aria-label="Linked score results"]');
  await expect(results).toBeVisible();
  const grade = () => results.evaluate((canvas: HTMLCanvasElement) => canvas.toDataURL());
  const initial = await grade();
  await picker(child, 'Result grade').selectOption('X');
  await expect.poll(grade).not.toBe(initial);
  await stage.selectOption('hud');
  await expect(child.locator('canvas[aria-label="Linked replay"]')).toBeVisible();
  await child.close();
});

async function detach(page: Page) {
  const pending = page.waitForEvent('popup');
  await button(page, 'Pop out replay').click();
  const child = await pending;
  await expect(child.locator('canvas[aria-label="Linked replay"]')).toBeVisible();
  return child;
}
test('detached Studio and Replay Viewer play, seek, mix and close independently in Toolbox', async ({
  page,
}) => {
  await setup(page);
  await page.goto(studioUrl);
  await create(page, 'stable', 'Independent');
  await page.getByRole('slider', { name: /^Music/ }).press('Home');
  await button(page, 'Linked windows (0)').click();
  const studio = await detach(page);
  await button(studio, 'Play').click();
  await expect(button(studio, 'Pause')).toBeVisible();
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Open Replay Viewer' }).click();
  await button(page, 'Open replay').click();
  await button(page, 'Linked windows (0)').click();
  const viewer = await detach(page);
  await expect(viewer.getByText(/Afterglow/)).toBeVisible();
  await expect(studio.getByText(/Prism/)).toBeVisible();
  await button(viewer, 'Play').click();
  await expect(button(viewer, 'Pause')).toBeVisible();
  const seek = (child: Page) => child.getByRole('slider', { name: /Seek/ });
  const t = Number(await seek(studio).inputValue());
  await expect.poll(async () => Number(await seek(studio).inputValue())).toBeGreaterThan(t);
  await button(viewer, 'Pause').click();
  await seek(viewer).press('End');
  await expect(seek(viewer)).toHaveValue('180000');
  await expect(button(studio, 'Pause')).toBeVisible();
  await button(studio, 'Pause').click();
  await seek(studio).press('Home');
  await expect(seek(studio)).toHaveValue('0');
  await expect(seek(viewer)).toHaveValue('180000');
  await windowSkin(studio, 'Sunset');
  await expect(studio.getByText(/Prism · Sunset/)).toBeVisible();
  await expect(viewer.getByText(/Afterglow · Toolbox Default/)).toBeVisible();
  await button(page, 'Close window 1').click();
  await expect.poll(() => viewer.isClosed()).toBe(true);
  await expect(studio.getByText(/Prism/)).toBeVisible();
  await button(page, 'Viewer options').click();
  const music = page.getByRole('slider', { name: /^Music/ });
  await expect(music).not.toHaveValue('0');
  await music.press('End');
  await page.keyboard.press('Escape');
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Open Skin Studio' }).click();
  await expect(page.getByRole('slider', { name: /^Music/ })).toHaveValue('0');
  await expect(button(page, 'Linked windows (1)')).toBeVisible();
});
test('fifth popout controls its own skin and gain with synchronized stages and playback', async ({
  page,
}) => {
  await setup(page);
  await page.goto(studioUrl);
  await create(page, 'stable', 'Five');
  await button(page, 'Linked windows (0)').click();
  const children: Page[] = [];
  for (let n = 0; n < 5; n++) children.push(await detach(page));
  const first = children[0]!,
    fifth = children[4]!;
  await windowSkin(fifth, 'Sky · osu!stable');
  await expect(fifth.getByText(/Prism · Sky/)).toBeVisible();
  await expect(button(page, 'Window 5 skin')).toContainText('Sky · osu!stable');
  await expect(button(first, 'Window skin')).toContainText('Follow current skin');
  await fifth.getByRole('slider', { name: /Window hitsounds/ }).press('End');
  await expect(page.getByRole('slider', { name: /Window 5 hitsounds/ })).toHaveValue('1');
  await expect(first.getByRole('slider', { name: /Window hitsounds/ })).toHaveValue('0');
  await picker(fifth, 'Preview stage').selectOption('mods');
  await expect(picker(page, 'Scene')).toHaveValue('mods');
  await button(fifth, 'Toggle mod').click();
  await expect(first.getByRole('status').filter({ hasText: 'Hidden' })).toBeVisible();
  await button(first, 'Done').click();
  await expect(picker(fifth, 'Preview stage')).toHaveValue('song-select');
  await picker(first, 'Preview stage').selectOption('results');
  await picker(fifth, 'Result grade').selectOption('SH');
  await expect(picker(page, 'Result grade')).toHaveValue('SH');
  await expect(picker(first, 'Result grade')).toHaveValue('SH');
  await picker(page, 'Scene').selectOption('hud');
  await expect(picker(fifth, 'Preview stage')).toHaveValue('hud');
  await fifth.getByRole('slider', { name: /Seek/ }).press('End');
  const duration = await fifth.getByRole('slider', { name: 'Seek' }).getAttribute('max');
  for (const child of children)
    await expect(child.getByRole('slider', { name: 'Seek' })).toHaveValue(duration!);
  await windowSkin(fifth, 'Sky · osu!lazer');
  await expect(fifth.getByText(/Working preview · osu!lazer/)).toBeVisible();
  await expect(picker(fifth, 'Preview stage').locator('option[value="mods"]')).toHaveCount(0);
  await expect(picker(fifth, 'Preview stage').locator('option[value="results"]')).toHaveCount(0);
  for (const child of children) await child.close();
  await expect(button(page, 'Linked windows (0)')).toBeVisible();
});
test('skin name edits directly and the middle Skin 2 action keeps the current draft', async ({
  page,
}) => {
  await setup(page);
  await page.goto(studioUrl);
  await create(page, 'stable', 'Current draft');
  await button(page, 'Switch skin').click();
  const row = page.getByRole('group', { name: 'Sky · Nori · osu!lazer', exact: true });
  const second = row.getByRole('button', { name: 'Skin 2', exact: true });
  const r = await row.boundingBox(),
    b = await second.boundingBox();
  expect(Math.abs(b!.x + b!.width / 2 - r!.x - r!.width / 2)).toBeLessThan(2);
  await second.click();
  await expect(page.getByRole('heading', { name: 'Current draft', exact: true })).toBeVisible();
  await expect(page.getByText(/Right · Skin 2 · Sky · osu!lazer/)).toBeVisible();
  await button(page, 'Switch skin').click();
  await row.getByRole('button', { name: 'Sky · Nori · osu!lazer', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Sky', exact: true })).toBeVisible();
});
test('Studio keeps its own display and audio choices and separate defaults for each mode', async ({
  page,
}) => {
  await setup(page);
  await page.addInitScript(() => {
    if (localStorage.getItem('fixtureStarted')) return;
    localStorage.setItem('fixtureStarted', 'true');
    localStorage.setItem(
      'studio.default',
      JSON.stringify({
        hash: 'demo:1',
        mode: 1,
        time: 6500,
        rate: '1',
        ratio: '4:3',
        mods: 0,
        title: 'Drums',
      }),
    );
    localStorage.setItem('replay.rate', '"0.75"');
    localStorage.setItem('replay.dim', '0.17');
    localStorage.setItem('replay.cursorSize', '1.8');
    localStorage.setItem('replay.trails', 'true');
    localStorage.setItem('replay.music', '0.44');
    localStorage.setItem('replay.acceleration', '"auto"');
  });
  await page.goto(studioUrl);
  await create(page, 'lazer', 'Settings');
  await picker(page, 'Playback speed').selectOption('1.5');
  const mode = picker(page, 'Preview mode');
  await expect(mode).toHaveValue('1');
  await expect(page.getByText(/taiko default · Drums/i)).toBeVisible();
  await mode.selectOption('0');
  await button(page, 'Set as default map').click();
  await button(page, 'Viewer options').click();
  const modal = page.getByRole('dialog', { name: 'Viewer options' });
  const dim = modal.getByRole('slider', { name: 'Background dim' });
  const size = modal.getByRole('slider', { name: 'Cursor size' });
  const trails = modal.getByRole('checkbox', { name: 'Cursor trails' });
  const music = modal.getByRole('slider', { name: 'Music' });
  await expect(modal.getByText(/compare|input layout|timeline order/i)).toHaveCount(0);
  const previewColor = modal.getByLabel('Preview cursor color');
  await previewColor.fill('#abcdef');
  await modal.getByLabel('Hidden visuals').check();
  await dim.fill('0.65');
  await size.fill('1.3');
  await trails.uncheck();
  await music.fill('0.2');
  await expect(picker(page, 'Renderer').locator('option:checked')).toHaveText(
    'Automatic · Recommended',
  );
  await picker(page, 'Renderer').selectOption('canvas');
  await expect(modal.getByText('Skips GPU effects.', { exact: false })).toBeVisible();
  await page.keyboard.press('Escape');
  await mode.selectOption('1');
  await expect(picker(page, 'Aspect ratio')).toHaveValue('4:3');
  await mode.selectOption('3');
  await picker(page, 'Aspect ratio').selectOption('16:10');
  await button(page, 'Set as default map').click();
  await expect(page.getByText(/mania default · Prism/i)).toBeVisible();
  await page.reload();
  await expect(picker(page, 'Playback speed')).toHaveValue('1.5');
  await expect(mode).toHaveValue('3');
  await expect(picker(page, 'Aspect ratio')).toHaveValue('16:10');
  await mode.selectOption('1');
  await expect(page.getByText(/taiko default · Drums/i)).toBeVisible();
  await mode.selectOption('0');
  await expect(picker(page, 'Aspect ratio')).toHaveValue('4:3');
  await button(page, 'Viewer options').click();
  await expect(previewColor).toHaveValue('#abcdef');
  await expect(modal.getByLabel('Hidden visuals')).toBeChecked();
  await expect(dim).toHaveValue('0.65');
  await expect(size).toHaveValue('1.3');
  await expect(trails).not.toBeChecked();
  await expect(music).toHaveValue('0.2');
  await expect(picker(page, 'Renderer')).toHaveValue('canvas');
  await page.keyboard.press('Escape');
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Open Replay Viewer' }).click();
  await button(page, 'Open replay').click();
  await expect(picker(page, 'Playback speed')).toHaveValue('0.75');
  await button(page, 'Viewer options').click();
  await expect(modal.getByLabel('Cursor A', { exact: true })).not.toHaveValue('#abcdef');
  await expect(dim).toHaveValue('0.17');
  await expect(size).toHaveValue('1.8');
  await expect(trails).toBeChecked();
  await expect(music).toHaveValue('0.44');
  await expect(picker(page, 'Renderer')).toHaveValue('auto');
});

test('folder changes are constrained to the working copy and protect names', async () => {
  const { proposal, entries, validPart } = await import('../modules/skin-studio/src/files');
  const source = { 'Art/one.png': 'AQ==', 'Art/two.png': 'Ag==' };
  const files = { 'images/one.png': 'Aw==' };
  const change = proposal(files, source, 'Art/', 'images/', 'copy');
  expect(change.overwritten).toBe(1);
  expect(change.count).toBe(2);
  expect(files['images/one.png']).toBe('Aw==');
  expect(entries(change.next, '')).toEqual(['images/']);
  expect(proposal(change.next, change.next, 'images/', 'old/', 'rename').next).toEqual({
    'old/one.png': 'AQ==',
    'old/two.png': 'Ag==',
  });
  expect(proposal(change.next, change.next, 'images/', '', 'delete').next).toEqual({});
  expect(() => proposal(files, source, 'Art/', '../', 'copy')).toThrow();
  for (const name of ['..', 'NUL', 'x/y', 'file.', 'a\\b', 'lpt¹.png'])
    expect(validPart(name)).toBe(false);
  const empty = ['Art/', 'Art/New/'];
  expect(proposal(files, files, 'Art/', 'art/', 'rename', empty).folders).toEqual([
    'art/',
    'art/New/',
  ]);
  expect(() => proposal(files, files, 'Art/', 'Images/', 'rename', empty)).toThrow(/in use/);
  expect(() => proposal(files, files, 'images/', 'art/', 'rename', empty)).toThrow(/in use/);
  expect(() => proposal(files, source, 'Art/one.png', 'art', 'copy', empty)).toThrow(/blocks/);
  expect(() =>
    proposal(files, { 'Art/a': 'AQ==', 'Art/A': 'Ag==' }, 'Art/', 'images/', 'copy'),
  ).toThrow(/same destination/);
  expect(proposal(files, files, 'Art/', '', 'delete', empty).folders).toEqual([]);
});
test('working skin opens help and browses folders', async ({ page }) => {
  await setup(page);
  await page.goto(studioUrl);
  await create(page, 'lazer', 'Garden');
  await button(page, 'Help').click();
  await button(page, 'Close help').click();
  await button(page, 'Folders').click();
  await button(page, 'New folder').click();
  const dialog = page.getByRole('dialog', { name: 'New folder' });
  await dialog.getByLabel('Name', { exact: true }).fill('Art');
  await dialog.getByRole('button', { name: 'Confirm' }).click();
  await button(page, 'Art/').click();
  await expect(page.getByText('This folder is empty.')).toBeVisible();
  await button(page, 'Up').click();
  await button(page, 'Rename Art/').click();
  await page.getByRole('dialog').getByLabel('Name', { exact: true }).fill('Stars');
  await button(page, 'Confirm').click();
  await button(page, 'Delete Stars/').click();
  await page.keyboard.press('Escape');
  await expect(button(page, 'Delete Stars/')).toBeFocused();
  await button(page, 'Delete Stars/').click();
  await button(page, 'Confirm').click();
  await expect(button(page, 'Stars/')).toHaveCount(0);
  await button(page, 'Rename skin.ini').click();
  await page.getByRole('dialog').getByLabel('Name', { exact: true }).fill('old.ini');
  await button(page, 'Confirm').click();
  await button(page, 'New folder').click();
  await dialog.getByLabel('Name', { exact: true }).fill('Skin.ini');
  await button(page, 'Confirm').click();
  await button(page, 'Skin.ini/').click();
  await button(page, 'Undo').click();
  await expect(button(page, 'Rename skin.ini')).toBeVisible();
  await expect(button(page, 'Skin.ini/')).toHaveCount(0);
});

test('cursor set previews six matching PNGs, protects folders and applies as one edit', async ({
  page,
}) => {
  await setup(page);
  await page.goto(studioUrl);
  await create(page, 'stable', 'Orbit');
  await button(page, 'Folders').click();
  await button(page, 'New folder').click();
  await page.getByRole('dialog').getByLabel('Name', { exact: true }).fill('CURSOR.PNG');
  await button(page, 'Confirm').click();
  const editor = page
    .getByRole('navigation', { name: 'Sections' })
    .getByRole('button', { name: 'skin.ini' });
  await editor.click();
  const preview = button(page, 'Preview cursor set');
  await preview.click();
  await expect(page.getByText('A file blocks this folder.')).toBeVisible();
  await button(page, 'Folders').click();
  await button(page, 'Rename CURSOR.PNG/').click();
  await page.getByRole('dialog').getByLabel('Name', { exact: true }).fill('Backup');
  await button(page, 'Confirm').click();
  await editor.click();
  await page.getByLabel('Cursor tint', { exact: true }).fill('#00ff00');
  await preview.press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Matching cursor set' });
  await expect(dialog.getByText(/^New · /)).toHaveCount(6);
  const tile = dialog.getByRole('button', { name: /^cursor\.png/ });
  const background = () =>
    tile.locator('img').evaluate((img) => getComputedStyle(img.parentElement!).backgroundColor);
  const original = await background();
  await tile.press('Space');
  await expect(tile).toHaveAttribute('aria-pressed', 'true');
  await expect.poll(background).not.toBe(original);
  await capture(page, 'cursor-set-dark');
  await page.keyboard.press('Escape');
  await expect(preview).toBeFocused();
  await expect(button(page, 'Tint cursor PNGs')).toHaveCount(0);
  await preview.click();
  await button(page, 'Apply cursor set').click();
  await expect(preview).toBeFocused();
  await expect(button(page, 'Tint cursor PNGs')).toBeVisible();
  await button(page, 'Export skin').click();
  await button(page, 'Export .osk').click();
  await expect(page.getByText('Skin archive exported.')).toBeVisible();
  const result = await page.evaluate(async () => {
    const files: Record<string, string> = JSON.parse(localStorage.getItem('exported')!);
    const images: Record<string, (number | boolean)[]> = {};
    for (const [name, data] of Object.entries(files)) {
      if (!name.endsWith('.png')) continue;
      const png = new Blob([Uint8Array.from(atob(data), (c) => c.charCodeAt(0))], {
        type: 'image/png',
      });
      const bitmap = await createImageBitmap(png);
      const { width, height } = bitmap;
      const ctx = new OffscreenCanvas(width, height).getContext('2d')!;
      ctx.drawImage(bitmap, 0, 0);
      bitmap.close();
      const rgba = ctx.getImageData(0, 0, width, height).data;
      const green = rgba.some(
        (v, i) =>
          i % 4 === 0 && v === 0 && rgba[i + 1] === 255 && rgba[i + 2] === 0 && rgba[i + 3]! > 100,
      );
      images[name] = [width, height, green, rgba[3] === 0];
    }
    return images;
  });
  expect(result).toEqual({
    'cursor.png': [40, 40, true, true],
    'cursor@2x.png': [80, 80, true, true],
    'cursormiddle.png': [12, 12, true, true],
    'cursormiddle@2x.png': [24, 24, true, true],
    'cursortrail.png': [24, 24, true, true],
    'cursortrail@2x.png': [48, 48, true, true],
  });
  await button(page, 'Undo').click();
  await button(page, 'Folders').click();
  await expect(button(page, 'Backup/')).toBeVisible();
  await expect(page.getByRole('button', { name: /^Rename cursor/ })).toHaveCount(0);
});

test('cursor set reviews mixed-case replacements and centering before one Undo', async ({
  page,
}) => {
  await setup(page, 'light');
  await page.goto(studioUrl);
  await page.evaluate(() => sessionStorage.setItem('cursorFixture', 'hd'));
  await page.getByRole('button', { name: /^Sky · Nori · osu!lazer/ }).click();
  await button(page, 'skin.ini').click();
  await page.setViewportSize({ width: 660, height: 730 });
  const preview = button(page, 'Preview cursor set');
  const ini = page.getByLabel('skin.ini source');
  await preview.click();
  const dialog = page.getByRole('dialog', { name: 'Matching cursor set' });
  await expect(dialog.getByRole('button', { name: /Cursor@2x.PNG Replace/ })).toBeVisible();
  await expect(dialog).toContainText('set CursorCentre to 1');
  await expect(dialog).toContainText('5 new PNGs · 1 replacement');
  await capture(page, 'cursor-set-light');
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(preview).toBeFocused();
  await expect(ini).toHaveValue(/CursorCentre: 0/);
  await preview.click();
  await button(page, 'Confirm replacements').click();
  await expect(ini).toHaveValue(/CursorCentre: 1/);
  await button(page, 'Undo').click();
  await expect(ini).toHaveValue(/CursorCentre: 0/);
  await button(page, 'Export skin').click();
  await button(page, 'Export .osk').click();
  await expect(page.getByText('Skin archive exported.')).toBeVisible();
  const files = await page.evaluate(() => JSON.parse(localStorage.getItem('exported')!));
  expect(
    Object.keys(files)
      .filter((name) => /cursor/i.test(name))
      .sort(),
  ).toEqual(['Backups/cursor.png', 'Cursor@2x.PNG']);
  expect(files['Cursor@2x.PNG']).toBe(files['Backups/cursor.png']);
});

test('folder images open matching pixels from both panes and recover from viewer failure', async ({
  page,
}) => {
  await setup(page);
  await page.goto(studioUrl);
  await create(page, 'lazer', 'Garden');
  await page.evaluate(() => localStorage.setItem('folderDonor', 'viewer'));
  await button(page, 'Folders').click();
  await button(page, 'Choose Skin 2').click();
  await page.getByRole('button', { name: /^Sky · Nori · osu!lazer/ }).click();
  await button(page, 'Art/').click();
  await button(page, 'Copy left · Other.png').click();
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('Name', { exact: true }).fill('Star.png');
  await button(page, 'Confirm').click();
  const stars = button(page, 'Star.png');
  await expect(stars).toHaveCount(2);
  const frames = () => page.evaluate(() => JSON.parse(sessionStorage.getItem('previews') ?? '[]'));
  const right = [2, 0, 0, 0, 1, 0, 0, 0, 192, 17, 236, 255, 0, 0, 0, 0];
  await stars.last().dblclick();
  await expect.poll(frames).toEqual([right]);
  await expect(dialog).toHaveCount(0);
  await stars.first().dblclick();
  const left = [1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 255];
  await expect.poll(frames).toEqual([right, left]);
  await stars.last().press('Enter');
  await expect(dialog).toContainText('Art/Star.png');
  await button(page, 'Open in system viewer').press('Enter');
  await expect.poll(frames).toEqual([right, left, right]);
  await page.keyboard.press('Escape');
  await expect(stars.last()).toBeFocused();
  await page.evaluate(() => sessionStorage.setItem('noViewer', 'yes'));
  await stars.first().dblclick();
  await expect(dialog).toContainText('Check your default PNG viewer and retry.');
  await page.evaluate(() => sessionStorage.removeItem('noViewer'));
  await button(page, 'Open in system viewer').click();
  await expect(dialog).not.toContainText('Check your default PNG viewer');
  await expect.poll(frames).toEqual([right, left, right, left, left]);
  await page.keyboard.press('Escape');
  await expect(stars.first()).toBeFocused();
  await button(page, 'Broken.png').dblclick();
  await expect(dialog).toContainText('Could not read this image');
  await expect.poll(frames).toEqual([right, left, right, left, left]);
  await page.keyboard.press('Escape');
  await page.clock.install();
  await stars.last().click();
  await button(page, 'Up').last().click();
  await page.clock.fastForward(750);
  await expect(button(page, 'Art/')).toBeVisible();
  await expect(dialog).toHaveCount(0);
  await expect.poll(frames).toEqual([right, left, right, left, left]);
  await page.evaluate(() => sessionStorage.setItem('holdViewer', 'yes'));
  await stars.first().dblclick();
  await expect(page.getByText(/Opening a temporary image/)).toBeVisible();
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.evaluate(() => (window as Window & { releaseViewer?: () => void }).releaseViewer?.());
  await page.getByRole('link', { name: 'Open Skin Studio' }).click();
  await expect(stars.first()).toBeVisible();
  await expect(dialog).toHaveCount(0);
  await expect.poll(frames).toEqual([right, left, right, left, left, left]);
  await button(page, 'Undo').click();
  await expect(stars).toHaveCount(0);
});

test('folder picker keeps the destination and confirms overwrites on the working skin', async ({
  page,
}) => {
  await setup(page);
  await page.goto(studioUrl);
  await create(page, 'lazer', 'Garden');
  await button(page, 'Folders').click();
  await picker(page, 'Thumbnails').selectOption('compact');
  await button(page, 'New folder').click();
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('Name', { exact: true }).fill('Art');
  await button(page, 'Confirm').click();
  await button(page, 'Art/').click();
  const second = button(page, 'Choose Skin 2');
  await second.click();
  await button(page, 'Cancel selection').click();
  await expect(second).toBeFocused();
  await expect(page.getByText('/Art/', { exact: true })).toBeVisible();
  await page.evaluate(() => localStorage.setItem('folderDonor', 'yes'));
  await second.click();
  await page.getByRole('button', { name: /^Sky · Nori · osu!lazer/ }).click();
  await expect(picker(page, 'Thumbnails')).toHaveValue('compact');
  await expect(page.getByText('/Art/', { exact: true })).toBeVisible();
  const copy = button(page, 'Copy left · Illustrations/');
  await copy.click();
  await expect(dialog).toContainText('Garden / Art/Illustrations/');
  await expect(dialog).toContainText('2 files');
  await button(page, 'Confirm').click();
  await expect(button(page, 'Rename Illustrations/')).toBeVisible();
  await copy.click();
  await expect(dialog).toContainText('2 will be overwritten');
  await page.keyboard.press('Escape');
  await expect(copy).toBeFocused();
  await copy.click();
  await button(page, 'Confirm overwrite').click();
  await button(page, 'Illustrations/').last().click();
  await expect(button(page, 'Star.png')).toHaveAttribute('title', /1 × 1 px · 68 bytes/);
  await button(page, 'Star.png').click();
  await expect(page.getByRole('dialog', { name: 'Image preview' })).toBeVisible();
  await page.keyboard.press('Escape');
  await button(page, 'Copy left · Star.png').click();
  await expect(dialog).toContainText('Garden / Art/Star.png');
  await button(page, 'Confirm').click();
  await expect(button(page, 'Rename Star.png')).toBeVisible();
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.getByRole('link', { name: 'Open Skin Studio' }).click();
  await expect(page.getByText('/Illustrations/', { exact: true })).toBeVisible();
  await expect(page.getByText('/Art/', { exact: true })).toBeVisible();
  await button(page, 'Undo').click();
  await expect(button(page, 'Rename Star.png')).toHaveCount(0);
  await expect(button(page, 'Copy left · Star.png')).toBeVisible();
  await expect(button(page, 'Rename Illustrations/')).toBeVisible();
});

test('lazer Results edits apply to the preview without replacing the gameplay HUD', async ({
  page,
}) => {
  await setup(page);
  await page.goto(studioUrl);
  await create(page, 'lazer', 'Garden');
  const scene = picker(page, 'Scene');
  const insert = async (name: string) => {
    await button(page, 'Element library').click();
    await page.getByRole('searchbox', { name: 'Search elements' }).fill(name);
    await button(page, 'Add to Results').press('Enter');
    await expect(scene).toHaveValue('results');
  };
  await insert('LegacyRankingGrade');
  const row = page.getByRole('button', { name: /^Ranking Grade global/ });
  await expect(row).toBeFocused();
  const canvas = page.locator('canvas[aria-label="Results preview"]');
  const pixels = () => canvas.evaluate((el: HTMLCanvasElement) => el.toDataURL());
  const first = await pixels();
  await picker(page, 'Result grade').selectOption('SH');
  await expect.poll(pixels).not.toBe(first);
  const x = page.getByRole('spinbutton', { name: 'X', exact: true });
  await x.fill('328');
  await x.blur();
  await insert('ArgonTotalScorePanel');
  await x.fill('-226');
  await x.blur();
  await expect(x).toHaveValue('-226');
  await capture(page, 'results-components');
  await button(page, 'Undo').click();
  await expect(x).toHaveValue('0');
  await button(page, 'Undo').click();
  await expect(x).toHaveValue('328');
  await button(page, 'Redo').click();
  await scene.selectOption('hud');
  await expect(row).toHaveCount(0);
  await scene.selectOption('results');
  await expect(row).toBeVisible();
  await insert('ArgonResultsFooter');
  await expect(page.getByText(/Lazer positions the footer/)).toBeVisible();
  await expect(x).toHaveCount(0);
  await page.reload();
  await scene.selectOption('results');
  await expect(row).toBeVisible();
  await expect(page.getByRole('button', { name: /^Total Score Panel global/ })).toBeVisible();
});

test('Copy right updates only the chosen working copy, preserves Undo and restores overwritten files', async ({
  page,
}) => {
  await setup(page);
  await page.goto(studioUrl);
  await create(page, 'lazer', 'Garden');
  await button(page, 'Save edits').click();
  await button(page, 'Save in Studio').click();
  await button(page, 'Switch skin').click();
  await create(page, 'lazer', 'Meadow');
  await button(page, 'Folders').click();
  await button(page, 'Rename skininfo.json').click();
  await page.getByRole('dialog').getByLabel('Name', { exact: true }).fill('notes.json');
  await button(page, 'Confirm').click();
  await button(page, 'Choose Skin 2').click();
  await page.getByRole('button', { name: /^Garden · Working copy/ }).click();
  await button(page, 'Copy right · notes.json').click();
  await button(page, 'Confirm').click();
  await expect(button(page, 'Copy left · notes.json')).toBeVisible();
  await capture(page, 'two-copies');
  const copy = button(page, 'Copy right · skin.ini');
  await copy.press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Copy right to Skin 2' });
  await expect(dialog).toContainText('Garden / skin.ini · osu!lazer');
  await expect(dialog).toContainText('1 will be overwritten');
  await expect(dialog).toContainText('Restore previous revision');
  await page.keyboard.press('Escape');
  await expect(copy).toBeFocused();
  await copy.click();
  await button(page, 'Confirm overwrite').click();
  await expect(dialog).toHaveCount(0);
  await copy.click();
  await button(page, 'Confirm overwrite').click();
  await expect(page.getByText(/already identical/)).toBeVisible();
  await button(page, 'Undo').click();
  await expect(button(page, 'Rename skininfo.json')).toBeVisible();
  await expect(button(page, 'Copy left · notes.json')).toBeVisible();
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Meadow', exact: true })).toBeVisible();
  await button(page, 'Switch skin').click();
  const garden = page.getByRole('group', { name: /^Garden · Working copy/ });
  await expect(garden.getByRole('button', { name: 'Restore saved edits' })).toBeVisible();
  await page.getByRole('button', { name: /^Garden · Working copy/ }).click();
  await button(page, 'skin.ini').click();
  await expect(page.getByLabel('skin.ini source')).toHaveValue(/Name: Meadow/);
  await button(page, 'Switch skin').click();
  await garden.getByRole('button', { name: 'Restore previous revision' }).click();
  await button(page, 'skin.ini').click();
  await expect(page.getByLabel('skin.ini source')).toHaveValue(/Name: Garden/);
  await button(page, 'Folders').click();
  await expect(button(page, 'Rename notes.json')).toBeVisible();
});

test('Copy right rejects stale revisions, the active skin and an installed original with a saved ID', async ({
  page,
  context,
}) => {
  await setup(page);
  await page.goto(studioUrl);
  const original = page.getByRole('button', { name: /^Sky · Nori · osu!lazer/ });
  const working = page.getByRole('button', { name: /^Sky · Working copy/ });
  await original.click();
  await button(page, 'Switch skin').click();
  await create(page, 'lazer', 'River');
  await button(page, 'Folders').click();
  const choose = button(page, 'Choose Skin 2');
  const copy = button(page, 'Copy right · skin.ini');
  await choose.click();
  await page.getByRole('button', { name: /^River · Working copy/ }).click();
  await expect(choose).toBeVisible();
  await expect(copy).toHaveCount(0);
  await choose.click();
  await working.click();
  await expect(copy).toBeVisible();
  await choose.click();
  await original.click();
  await expect(button(page, 'Copy left · cursor.png')).toBeVisible();
  await expect(copy).toHaveCount(0);
  await choose.click();
  await working.click();
  await copy.click();
  const second = await context.newPage();
  await setup(second);
  await second.goto(studioUrl);
  await button(second, 'Switch skin').click();
  await second.getByRole('button', { name: /^Sky · Working copy/ }).click();
  await button(second, 'skin.ini').click();
  await second.getByLabel('skin.ini source').fill('[General]\nName: Sky\nAuthor: Competing edit');
  await expect(second.getByText(/Working copy saved/)).toBeVisible();
  await button(page, 'Confirm overwrite').click();
  await expect(page.getByRole('dialog')).toContainText('changed in another window');
  await page.keyboard.press('Escape');
  await choose.click();
  await working.click();
  await expect(copy).toBeVisible();
  await second.reload();
  await button(second, 'skin.ini').click();
  await expect(second.getByLabel('skin.ini source')).toHaveValue(/Competing edit/);
});

test('bulk donor selection returns to Sounds and keeps the two element searches separate', async ({
  page,
}) => {
  await setup(page);
  await page.goto(studioUrl);
  await create(page, 'stable', 'Drums');
  const search = page.getByRole('searchbox', { name: 'Search elements' });
  await button(page, 'Element library').click();
  await search.fill('cursor');
  await button(page, 'Sounds').click();
  await search.fill('drum');
  await picker(page, 'Show').selectOption('present');
  await button(page, 'Choose donor for bulk copy').click();
  await button(page, 'Cancel selection').click();
  await expect(search).toHaveValue('drum');
  await button(page, 'Choose donor for bulk copy').click();
  await page.getByRole('button', { name: /^Sky · Nori · osu!lazer/ }).click();
  await expect(button(page, 'Donor · Sky')).toBeVisible();
  await expect(picker(page, 'Show')).toHaveValue('present');
  await expect(search).toHaveValue('drum');
  await button(page, 'Element library').click();
  await expect(search).toHaveValue('cursor');
  await expect(button(page, 'Copy 1 to draft')).toBeEnabled();
});
