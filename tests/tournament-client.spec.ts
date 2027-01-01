import { expect, test, type Page } from '@playwright/test';
import { json } from 'node:stream/consumers';
const toolbox = 'http://127.0.0.1:' + (process.env.TOURNAMENT_TOOLBOX_PORT ?? '4420') + '/';
const url = toolbox + '#tournament-client';
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const input = (page: Page, name: string) => page.getByRole('textbox', { name, exact: true });

test('Toolbox restores a match draft across Settings history', async ({ page }) => {
  await page.goto(url);
  const team = input(page, 'Left team');
  await team.fill('Northwind');
  await button(page, 'Settings').click();
  await page.goBack();
  await expect(team).toHaveValue('Northwind');
  await page.goForward();
  await expect(button(page, 'Settings')).toHaveAttribute('aria-current', 'page');
  await page.goBack();
  await expect(team).toHaveValue('Northwind');
});
test('Toolbox runs a local series and keeps the capture window in sync', async ({
  page,
  context,
}) => {
  await page.goto(url);
  const click = (name: string) => button(page, name).click();
  await expect(button(page, 'Start match')).toBeDisabled();
  await input(page, 'Left team').fill('Northwind');
  await input(page, 'Right team').fill('Orbit');
  await page.getByLabel('Series', { exact: true }).selectOption('3');
  await button(page, 'Start match').press('Enter');
  const left = input(page, 'Northwind total');
  const right = input(page, 'Orbit total');
  await expect(left).toBeFocused();
  const record = button(page, 'Record result');
  const download = page.getByRole('link', { name: 'Download results (JSON)' });
  await expect(download).toHaveCount(0);
  async function report() {
    const pending = page.waitForEvent('download');
    await download.click();
    const file = await pending;
    expect(file.suggestedFilename()).toBe('Match results.json');
    return json(await file.createReadStream());
  }
  await click('Edit teams');
  await page.keyboard.press('Escape');
  await expect(button(page, 'Edit teams')).toBeFocused();
  await right.fill('0');
  for (const invalid of ['-1', '1.2', '1000000000000', '']) {
    await left.fill(invalid);
    await expect(record).toBeDisabled();
  }
  await left.fill('820000');
  await record.press('Enter');
  await expect(left).toBeFocused();
  const opened = page.waitForEvent('popup');
  await click('Open scoreboard');
  const output = await opened;
  const board = output.getByRole('region', { name: 'Scoreboard' });
  await expect(board).toContainText('820,000');
  await expect(output.getByRole('button')).toHaveCount(0);
  await output.reload();
  await expect(board).toContainText('Map 2');
  await context.setOffline(true);
  await left.fill('710123');
  await right.fill('730999');
  await click('Swap sides');
  await expect(left).toHaveValue('710123');
  await expect(board).not.toContainText('710');
  await expect(board).toContainText(/Orbit.*Northwind/);
  await left.fill('730999');
  await record.click();
  await expect(board).toContainText('Replay map 2');
  await left.fill('600001');
  await right.fill('599999');
  await click('Pause');
  await expect(record).toBeDisabled();
  await expect(board).toContainText('Intermission');
  // Export while offline. Neither the next score draft nor private desk
  // settings are allowed in the file. Score columns follow the swapped sides.
  const tie = { map: 2, title: '', scores: [730999, 730999], winner: null };
  await expect(output.getByRole('link', { name: 'Download results (JSON)' })).toHaveCount(0);
  expect(await report()).toEqual({
    bestOf: 3,
    pointsToWin: 2,
    teams: [
      { name: 'Orbit', points: 0 },
      { name: 'Northwind', points: 1 },
    ],
    winner: null,
    results: [{ map: 1, title: '', scores: [0, 820000], winner: 'Northwind' }, tie],
  });
  await page.getByLabel('Layout', { exact: true }).selectOption('Score strip');
  await expect(board).not.toContainText('730,999');
  await page.getByRole('button', { name: /Change theme/ }).click();
  await click('Nord');
  await expect(output.locator('html')).toHaveAttribute('data-theme', 'nord');

  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await expect(page).toHaveURL(/#tools$/);
  await expect(board).toContainText('Intermission');
  await page.goBack();
  await expect(left).toHaveValue('600001');

  await context.setOffline(false);
  await page.reload();
  await expect(left).toHaveValue('600001');
  await expect(page.getByLabel('Layout', { exact: true })).toHaveValue('Score strip');
  await click('Resume');
  await record.click();
  await expect(board).toContainText('Northwind wins');
  await expect(record).toHaveCount(0);
  await click('Undo last');
  await expect(board).not.toContainText('Northwind wins');
  await right.fill('800000');
  await record.click();
  await click('Correct result 1, map 1');
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('Orbit total').fill('999999');
  await click('Save correction');
  await expect(board).toContainText('Orbit wins');
  expect(await report()).toEqual({
    bestOf: 3,
    pointsToWin: 2,
    teams: [
      { name: 'Orbit', points: 2 },
      { name: 'Northwind', points: 0 },
    ],
    winner: 'Orbit',
    results: [
      { map: 1, title: '', scores: [999999, 820000], winner: 'Orbit' },
      tie,
      { map: 2, title: '', scores: [800000, 600001], winner: 'Orbit' },
    ],
  });
  await click('New match');
  await page.keyboard.press('Escape');
  await expect(board).toContainText('Orbit wins');
  await click('New match');
  await click('Clear match');
  await expect(output.getByText('Waiting for a match')).toBeVisible();
  await expect(download).toHaveCount(0);
  await expect(input(page, 'Left team')).toHaveValue('');
  await expect(input(page, 'Left team')).toBeFocused();
});
test('Toolbox previews only confirmed post-game results and upgrades older scene books', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1600, height: 1020 });
  await page.goto(url);
  const click = (name: string) => button(page, name).click();
  const control = (name: string) => page.getByLabel(name, { exact: true });
  await input(page, 'Left team').fill('Northwind');
  await input(page, 'Right team').fill('Orbit');
  await control('Series').selectOption('1');
  await click('Start match');
  await click('Set up capture');
  await click('Save layout');
  await expect(page.getByText('Stream layout saved on this device.')).toBeVisible();
  // Simulate a profile written before the result scene was built in.
  await page.evaluate(
    () =>
      new Promise<void>((resolve, reject) => {
        const request = indexedDB.open('toolbox-tournament-client', 1);
        request.onerror = () => reject(request.error);
        request.onsuccess = () => {
          const db = request.result;
          const tx = db.transaction('layouts', 'readwrite');
          const store = tx.objectStore('layouts');
          const get = store.get('stream');
          get.onsuccess = () => {
            const saved = get.result;
            saved.book.screens = saved.book.screens.filter(
              (s: { id: string }) => s.id !== 'Post-game',
            );
            for (const group of Object.keys(saved.library)) {
              for (const count of Object.keys(saved.library[group]))
                delete saved.library[group][count]['Post-game'];
            }
            store.put(saved, 'stream');
          };
          tx.oncomplete = () => {
            db.close();
            resolve();
          };
          tx.onabort = () => {
            db.close();
            reject(tx.error);
          };
        };
      }),
  );
  await click('Load layout');
  await expect(page.getByText('Stream layout loaded in preview.')).toBeVisible();
  await control('Scene').selectOption('Post-game');
  const canvas = control('Gameplay preview');
  await canvas.evaluate((node) => {
    const ctx = (node as HTMLCanvasElement).getContext('2d')!;
    const draw = ctx.fillText.bind(ctx);
    const reset = ctx.setTransform.bind(ctx);
    const lines: string[] = [];
    ctx.setTransform = new Proxy(reset, {
      apply(target, self, args) {
        lines.length = 0;
        return Reflect.apply(target, self, args);
      },
    });
    ctx.fillText = (...args) => {
      lines.push(args[0]);
      draw(...args);
    };
    Object.assign(node, { lines });
  });
  const frame = () =>
    canvas.evaluate((node) => (node as HTMLCanvasElement & { lines: string[] }).lines);
  const waiting = page.getByText('Record a map result to prepare the post-game scene.');
  await expect(waiting).toBeVisible();
  await expect.poll(frame).toContain('Waiting for a recorded result');
  async function record(title: string, left: string, right: string) {
    await input(page, 'Beatmap (optional)').fill(title);
    await input(page, 'Northwind total').fill(left);
    await input(page, 'Orbit total').fill(right);
    await click('Record result');
  }
  await record('Opening map', '0', '0');
  await input(page, 'Beatmap (optional)').fill('Private next pick');
  await input(page, 'Northwind total').fill('765432');
  await expect.poll(frame).toContain('Tie · replay this map');
  expect(await frame()).toContain('Opening map');
  expect((await frame()).join(' ')).not.toMatch(/Private next pick|765,432/);
  await record('Second attempt', '999999999999', '650500');
  await click('Swap sides');
  await expect.poll(frame).toContain('Series   0  –  1     ·     Best of 1');
  const lines = await frame();
  expect(lines).toEqual(
    expect.arrayContaining([
      'Northwind won the map',
      'Second attempt',
      '999,999,999,999',
      '650,500',
    ]),
  );
  expect(lines.indexOf('650,500')).toBeLessThan(lines.indexOf('999,999,999,999'));
  if (process.env.TOURNEY_SHOTS) {
    await canvas.evaluate((node) => node.scrollIntoView({ block: 'center' }));
    await page.screenshot({ path: process.env.TOURNEY_SHOTS + '/toolbox-postgame.png' });
  }
  await click('Undo last');
  await expect.poll(frame).toContain('Tie · replay this map');
  await click('Undo last');
  await click('Undo result');
  await expect(waiting).toBeVisible();
  await expect.poll(frame).toContain('Waiting for a recorded result');
});

test('Toolbox stream fonts follow shared branding and scoped scenes across a device save', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  await page.goto(url);
  const click = (name: string) => button(page, name).click();
  const control = (name: string) => page.getByLabel(name, { exact: true });
  await input(page, 'Left team').fill('Blue');
  await input(page, 'Right team').fill('Red');
  await click('Start match');
  await click('Set up capture');
  await control('Controls').selectOption('Branding');
  const font = control('Stream font');
  await expect(font).toHaveValue('Segoe UI');
  await font.selectOption('Georgia');
  await control('Scene').selectOption('soon');
  await expect(font).toHaveValue('Georgia');
  await click('Customize this scene');
  await font.selectOption('Consolas');
  await control('Bolder text').check();
  const preview = control('Gameplay preview');
  await preview.evaluate((node) => {
    const ctx = (node as HTMLCanvasElement).getContext('2d')!;
    const draw = ctx.fillText.bind(ctx);
    ctx.fillText = (...args) => {
      if (args[0] === 'Starting soon') node.setAttribute('data-face', ctx.font);
      draw(...args);
    };
  });
  await expect(preview).toHaveAttribute('data-face', /900 .*Consolas/);
  await click('Save layout');
  await expect(page.getByText('Stream layout saved on this device.')).toBeVisible();
  await font.selectOption('Arial');
  await click('Load layout');
  await expect(page.getByText('Stream layout loaded in preview.')).toBeVisible();
  await expect(font).toHaveValue('Consolas');
  await expect(control('Bolder text')).toBeChecked();
  if (process.env.TOURNEY_SHOTS) {
    await preview.evaluate((node) => node.scrollIntoView({ block: 'center' }));
    await page.screenshot({ path: process.env.TOURNEY_SHOTS + '/toolbox-stream-fonts.png' });
  }
  await click('Use shared branding');
  await expect(font).toHaveValue('Georgia');
  await expect(control('Bolder text')).not.toBeChecked();
});

test('Toolbox shares a validated stream template without exporting private profile data', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1600, height: 1000 });
  await page.goto(url);
  const click = (name: string) => button(page, name).click();
  const control = (name: string) => page.getByLabel(name, { exact: true });
  await input(page, 'Left team').fill('Private North');
  await input(page, 'Right team').fill('Private South');
  await click('Start match');
  await input(page, 'Beatmap (optional)').fill('Private draft');
  await click('Set up capture');
  await control('Players per side').selectOption('3');
  await click('Manage scenes');
  await input(page, 'Scene name').fill('Private duplicate');
  await click('Duplicate scene');
  await control('Lobby chat').check();
  await control('Controls').selectOption('Branding');
  await click('Customize this scene');
  await control('Stream font').selectOption('Georgia');
  await input(page, 'Tournament name').fill('Private branding');
  await control('Controls').selectOption('Layout');
  await control('Layer').selectOption('header');
  await control('Lock position').check();
  await click('Save layout');
  await expect(page.getByText('Stream layout saved on this device.')).toBeVisible();
  await click('Layout files');
  const dialog = page.getByRole('dialog', { name: 'Layout files' });
  const pending = page.waitForEvent('download');
  await dialog.getByRole('link', { name: 'Download layout (JSON)' }).click();
  const download = await pending;
  const template = (await json(await download.createReadStream())) as {
    version: number;
    kind: string;
    counts: number[];
    style: { face: string; gradients: unknown[] };
    boxes: Record<string, { x: number; hidden: boolean; locked: boolean }>;
  };
  expect(JSON.stringify(template)).not.toContain('Private');
  expect(template.kind).toBe('Gameplay');
  expect(template.style.face).toBe('Georgia');
  expect(template.boxes.header?.locked).toBe(true);
  expect(template.boxes.chat?.hidden).toBe(false);
  expect(template.counts).toEqual([3, 3]);
  expect(template.boxes['slot-1-2']).toBeDefined();
  const upload = (data: unknown) =>
    dialog.locator('input[type=file]').setInputFiles({
      name: 'layout.json',
      mimeType: 'application/json',
      buffer: Buffer.from(typeof data === 'string' ? data : JSON.stringify(data)),
    });
  const apply = button(page, 'Add to preview');
  await upload(template);
  await expect(apply).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(button(page, 'Layout files')).toBeFocused();
  await expect(control('Scene')).toHaveValue(/^custom-/);
  await control('Scene').selectOption('Teams');
  await click('Layout files');
  for (const [data, reason] of [
    ['{', 'Could not read'],
    [' '.repeat(128 * 1024 + 1), 'non-empty layout'],
    [{ ...template, version: 2 }, 'Unsupported layout'],
    [
      { ...template, boxes: { ...template.boxes, header: { ...template.boxes.header, x: 1 } } },
      'Invalid stream',
    ],
    [{ ...template, style: { ...template.style, face: 'url(unsafe)' } }, 'Invalid stream'],
    [
      { ...template, boxes: { ...template.boxes, 'slot-1-3': template.boxes.header } },
      'Invalid stream',
    ],
    [{ ...template, boxes: {} }, 'Invalid stream'],
    [{ ...template, style: { ...template.style, gradients: [{}, {}] } }, 'Invalid stream'],
    [{ ...template, ['__proto__']: { danger: true } }, 'Invalid stream'],
    [{ ...template, roster: ['Private'] }, 'Invalid stream'],
    [{ ...template, counts: [4, 3] }, 'Match the player counts'],
  ] as const) {
    await upload(data);
    await expect(dialog.getByText(reason, { exact: false })).toBeVisible();
    await expect(apply).toHaveCount(0);
  }
  await upload(template);
  await expect(apply).toBeVisible();
  if (process.env.TOURNEY_SHOTS)
    await page.screenshot({ path: process.env.TOURNEY_SHOTS + '/toolbox-layout-file.png' });
  await apply.click();
  await expect(page.getByText(/Imported Gameplay added to private preview/)).toBeVisible();
  await expect(control('Lock position')).toBeChecked();
  await expect(button(page, 'Undo layout')).toBeDisabled();
  await control('Controls').selectOption('Scenes');
  await expect(control('Lobby chat')).not.toBeChecked();
  await control('Controls').selectOption('Branding');
  await expect(control('Stream font')).toHaveValue('Georgia');
  await expect(input(page, 'Tournament name')).toHaveValue('');
  await expect(input(page, 'Beatmap (optional)')).toHaveValue('Private draft');
  await expect(page.getByText('Scoreboard closed', { exact: true })).toBeVisible();
  await click('Settings');
  await page.goBack();
  await expect(control('Scene').locator('option:checked')).toHaveText('Imported Gameplay');
  await click('Load layout');
  await expect(page.getByText('Stream layout loaded in preview.')).toBeVisible();
  await expect(control('Scene').locator('option:checked')).toHaveText('Private duplicate');
  await expect(control('Scene').getByRole('option', { name: 'Imported Gameplay' })).toHaveCount(0);
});

test('Toolbox previews optional scene fades and respects reduced motion', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await page.goto(url);
  await input(page, 'Left team').fill('North');
  await input(page, 'Right team').fill('South');
  await button(page, 'Start match').click();
  await button(page, 'Set up capture').click();
  const transition = page.getByLabel('Scene transition', { exact: true });
  const scene = page.getByLabel('Scene', { exact: true });
  const preview = page.getByLabel('Gameplay preview', { exact: true });
  await expect(transition).toHaveValue('0');
  type Samples = { frames: number; overlays: number };
  await preview.evaluate((node) => {
    const canvas = node as HTMLCanvasElement;
    const ctx = canvas.getContext('2d')!;
    const samples: Samples = { frames: 0, overlays: 0 };
    const fill = ctx.fillRect.bind(ctx);
    ctx.fillRect = (x, y, w, h) => {
      if (x === 0 && y === 0 && w === canvas.width && h === canvas.height && ctx.globalAlpha < 1)
        samples.overlays++;
      if (x === 0 && y === 0 && w === 1280 && h === 720 && ctx.globalAlpha === 1) samples.frames++;
      fill(x, y, w, h);
    };
    Object.assign(node, { samples });
  });
  const samples = () =>
    preview.evaluate((node) => (node as HTMLCanvasElement & { samples: Samples }).samples);
  const change = async (to: string) => {
    const before = await samples();
    await scene.selectOption(to);
    await expect.poll(async () => (await samples()).frames).toBeGreaterThan(before.frames + 1);
    return (await samples()).overlays - before.overlays;
  };
  expect(await change('Mappool')).toBe(0);
  await transition.selectOption('500');
  expect(await change('Post-game')).toBeGreaterThan(0);
  await page.emulateMedia({ reducedMotion: 'reduce' });
  expect(await change('Gameplay')).toBe(0);
  await expect(page.getByText('Scoreboard closed', { exact: true })).toBeVisible();
});

test('Toolbox recovers unreadable storage and fits a narrow window', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 780 });
  await page.goto(url);
  await page.evaluate(() => localStorage.setItem('osu-toolbox.tournament-client.v1', '{'));
  await page.reload();
  await button(page, 'Start fresh').click();
  await button(page, 'Discard and continue').click();
  await input(page, 'Left team').fill('N'.repeat(40));
  await input(page, 'Right team').fill('O'.repeat(40));
  await button(page, 'Start match').click();
  await expect(button(page, 'Open scoreboard')).toBeVisible();
  await input(page, 'N'.repeat(40) + ' total').fill('1234');
  await input(page, 'O'.repeat(40) + ' total').fill('999');
  await button(page, 'Record result').click();
  await expect(page.getByRole('table')).toBeVisible();
  const download = page.getByRole('link', { name: 'Download results (JSON)' });
  await expect(download).toBeVisible();
  await page.evaluate(() =>
    window.dispatchEvent(
      new StorageEvent('storage', {
        key: 'osu-toolbox.tournament-client.v1',
        newValue: null,
      }),
    ),
  );
  await expect(page.getByText('Results and downloads reflect this window only.')).toBeVisible();
  await expect(download).toBeEnabled();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
});

test('Home cards open the desk and a stale window cannot silently overwrite it', async ({
  page,
  context,
}) => {
  await page.addInitScript(() =>
    localStorage.setItem('osu-toolbox.home.v1', '{"layout":"groups"}'),
  );
  await page.goto(toolbox + '#tools');
  await page.getByRole('link', { name: 'Open Tournament Client' }).click();
  const field = input(page, 'Left team');
  await field.fill('Old name');
  await field.clear();
  await page.reload();
  await expect(field).toHaveValue('');
  const second = await context.newPage();
  await second.goto(page.url());
  await expect(input(second, 'Left team')).toBeVisible();
  await field.fill('Northwind');
  await input(second, 'Left team').fill('Orbit');
  await button(second, 'Load saved match').click();
  await button(second, 'Load match').click();
  await expect(input(second, 'Left team')).toHaveValue('Northwind');
});

// The picker is replaced with local canvas streams. The compositor, popout,
// inter-window transport, audio routing and track lifecycle are the production path.
async function captureFixture(page: Page) {
  await page.addInitScript(() => {
    const tracks: MediaStreamTrack[] = [];

    let audio: AudioContext | undefined;
    Object.defineProperty(navigator.mediaDevices, 'getDisplayMedia', {
      value: async (opts: DisplayMediaStreamOptions) => {
        const surface = document.documentElement.dataset.pick || 'window';
        if (surface === 'deny') throw new DOMException('Canceled', 'NotAllowedError');
        const canvas = document.createElement('canvas');
        canvas.width = 480;
        canvas.height = 270;
        const ctx = canvas.getContext('2d')!;
        const number = tracks.length;
        let step = 0;
        function paint() {
          ctx.fillStyle = 'hsl(' + (195 + number * 26) + ' 54% 22%)';
          ctx.fillRect(0, 0, 480, 270);
          ctx.fillStyle = 'white';
          ctx.font = '600 16px sans-serif';
          ctx.fillText('P' + (number + 1) + '   /   ' + String(step).padStart(6, '0'), 20, 28);
          ctx.fillStyle = 'hsl(' + (195 + number * 26) + ' 78% 72%)';
          ctx.beginPath();
          ctx.arc(
            220 + 88 * Math.sin(step / 12),
            135 + 42 * Math.cos(step / 10),
            34,
            0,
            Math.PI * 2,
          );
          ctx.fill();
          ctx.strokeStyle = 'white';
          ctx.lineWidth = 3;
          ctx.stroke();
          ctx.fillStyle = 'white';
          ctx.fillRect(0, 264, step % 480, 6);
          // A two-colour marker can look frozen when the receiver samples
          // every second frame. Use a cycle longer than the polling window.
          ctx.fillStyle = 'hsl(' + ((step * 137) % 360) + ' 100% 50%)';
          ctx.fillRect(0, 0, 10, 270);
          step++;
        }
        paint();
        const stream = canvas.captureStream(25);
        const track = stream.getVideoTracks()[0]!;
        const timer = setInterval(() => {
          if (track.readyState === 'ended') clearInterval(timer);
          else paint();
        }, 40);
        tracks.push(track);
        Object.defineProperty(track, 'getSettings', { value: () => ({ displaySurface: surface }) });
        if (opts.audio) {
          audio ??= new AudioContext();
          const channel = audio.createMediaStreamDestination();
          const silent = audio.createConstantSource();
          silent.offset.value = 0;
          silent.connect(channel);
          silent.start();
          const sound = channel.stream.getAudioTracks()[0]!;
          stream.addTrack(sound);
          Object.defineProperty(sound, 'label', { value: 'audio-' + number });
        }
        return stream;
      },
    });
    const play = HTMLMediaElement.prototype.play;
    HTMLMediaElement.prototype.play = function () {
      if (this instanceof HTMLAudioElement && this.srcObject instanceof MediaStream) {
        const name = this.srcObject.getAudioTracks()[0]?.label;
        if (name?.startsWith('audio-')) {
          document.documentElement.dataset.audio = name;
          this.addEventListener('pause', () => {
            if (document.documentElement.dataset.audio === name)
              delete document.documentElement.dataset.audio;
          });
        }
      }
      return play.call(this);
    };
    window.addEventListener('lose-window', () => {
      const t = tracks.at(-1)!;
      t.stop();
      t.dispatchEvent(new Event('ended'));
    });
    window.addEventListener('count-sources', () => {
      document.documentElement.dataset.count = String(
        tracks.filter((t) => t.readyState === 'live').length,
      );
    });
  });
}
async function enterViewer(page: Page, url: string) {
  await captureFixture(page);
  await page.goto(url);
  await input(page, 'Left team').fill('North');
  await input(page, 'Right team').fill('South');
  await button(page, 'Start match').click();
  await button(page, 'Set up capture').click();
}
async function expectNarrowDesk(page: Page, height: number) {
  await page.setViewportSize({ width: 390, height });
  // The shell removes the rail on its media-query event, after the resize command returns.
  await expect(button(page, 'Open navigation')).toBeVisible();
  await expect
    .poll(() => page.evaluate(() => document.documentElement.scrollWidth))
    .toBeLessThanOrEqual(390);
}
async function countSources(page: Page, n: number) {
  await page.evaluate(() => window.dispatchEvent(new Event('count-sources')));
  await expect(page.locator('html')).toHaveAttribute('data-count', String(n));
}

test('Toolbox restricts spectator capture to windows and stops sharing on exit', async ({
  page,
}) => {
  await enterViewer(page, url);
  const pick = button(page, 'Choose Spectator window');
  await page.evaluate(() => (document.documentElement.dataset.pick = 'monitor'));
  await pick.click();
  await expect(page.getByText(/Choose a game window/)).toBeVisible();
  await countSources(page, 0);
  await page.evaluate(() => (document.documentElement.dataset.pick = 'window'));
  await pick.click();
  await expect(page.getByText('1 of 1 ready')).toBeVisible();
  await page.evaluate(() => (document.documentElement.dataset.pick = 'deny'));
  await button(page, 'Replace Spectator window').click();
  await expect(page.getByText(/No window shared/)).toBeVisible();
  await countSources(page, 1);
  const [output] = await Promise.all([
    page.waitForEvent('popup'),
    button(page, 'Open output').click(),
  ]);
  await button(page, 'Show gameplay').click();
  await expect(output.getByLabel('Live gameplay')).toBeVisible();
  await expect(button(page, 'Show scoreboard')).toBeFocused();
  await page.getByLabel('Output resolution').selectOption('720');
  await expect(output.getByLabel('Live gameplay')).toHaveJSProperty('width', 1280);
  await button(page, 'Collapse').click();
  await button(page, 'Show scoreboard').click();
  await expect(output.getByRole('region', { name: 'Scoreboard' })).toBeVisible();
  await expect(button(page, 'Show controls')).toBeFocused();
  await button(page, 'Show controls').click();
  await button(page, 'Show gameplay').click();
  await expect(output.getByLabel('Live gameplay')).toBeVisible();
  const other = await page.context().newPage();
  await other.goto(url);
  await input(other, 'North total').fill('81');
  await button(page, 'Load saved match').click();
  await button(page, 'Load match').click();
  await expect(output.getByLabel('Live gameplay')).toBeHidden();
  await countSources(page, 0);
  await button(page, 'Set up capture').click();
  await page.evaluate(() => (document.documentElement.dataset.pick = 'window'));
  await pick.click();
  await expect(page.getByText('1 of 1 ready')).toBeVisible();
  await button(page, 'Settings').click();
  await countSources(page, 0);
});
test('Toolbox broadcasts ten moving windows privately cued and recovers a lost player', async ({
  page,
}) => {
  test.setTimeout(60000);
  await page.setViewportSize({ width: 1600, height: 1000 });
  await enterViewer(page, url);
  await page.getByLabel('Source', { exact: true }).selectOption('players');
  const teams = page.getByLabel('Players per side', { exact: true });
  for (const n of [1, 2, 3, 4, 6, 8, 5]) {
    await teams.selectOption(String(n));
    await expect(page.getByRole('button', { name: /^Choose .* window$/ })).toHaveCount(n * 2);
  }
  await button(page, 'Add player to South').click();
  await expect(button(page, 'Choose South 6 window')).toBeVisible();
  await button(page, 'Remove South 6').click();
  await page.getByRole('checkbox', { name: 'Request window audio' }).click();
  const names = ['Ellis', 'Ari', 'Cove', 'Kim', 'Fall', 'Rei', 'Robin', 'Jules', 'Pine', 'Aster'];
  for (const [i, name] of names.entries()) {
    const slot = (i < 5 ? 'North ' : 'South ') + ((i % 5) + 1);
    await input(page, slot + ' name').fill(name);
    await button(page, 'Choose ' + slot + ' window').click();
    await expect(page.getByText(i + 1 + ' of 10 ready', { exact: true })).toBeVisible();
  }
  await input(page, 'Beatmap (optional)').fill('PRIVATE DRAFT');
  const [output] = await Promise.all([
    page.waitForEvent('popup'),
    button(page, 'Open output').click(),
  ]);
  await output.setViewportSize({ width: 1280, height: 720 });
  const broadcast = output.getByLabel('Live gameplay');
  await expect(output.getByRole('region', { name: 'Scoreboard' })).toBeVisible();
  await expect(broadcast).toBeHidden();
  const audio = page.getByLabel('Audio source', { exact: true });
  await audio.selectOption({ index: 1 });
  await button(page, 'Show gameplay').click();
  await expect(broadcast).toBeVisible();
  await expect(output.locator('body')).not.toContainText('PRIVATE DRAFT');
  await expect(output.getByRole('button')).toHaveCount(0);
  await expect(page.locator('html')).toHaveAttribute('data-audio', 'audio-0');
  await audio.selectOption({ index: 10 });
  await expect(page.locator('html')).toHaveAttribute('data-audio', 'audio-9');
  const pixel = () =>
    broadcast.evaluate((node: HTMLCanvasElement) => {
      const ctx = node.getContext('2d')!;
      return Array.from(
        ctx.getImageData(Math.round(node.width * 0.01875), Math.round(node.height * 0.2), 1, 1)
          .data,
      );
    });
  const before = await pixel();
  await expect.poll(pixel).not.toEqual(before);
  const side = () =>
    broadcast.evaluate((node: HTMLCanvasElement) =>
      Array.from(node.getContext('2d')!.getImageData(220, 210, 1, 1).data),
    );
  const old = await side();
  if (process.env.TOURNEY_SHOTS) {
    await page.getByLabel('Capture setup').scrollIntoViewIfNeeded();
    await page.screenshot({ path: process.env.TOURNEY_SHOTS + '/Toolbox-desk.png' });
    await output.screenshot({ path: process.env.TOURNEY_SHOTS + '/Toolbox-output.png' });
  }
  await button(page, 'Swap sides').click();
  await expect.poll(side).not.toEqual(old);
  await page.evaluate(() => window.dispatchEvent(new Event('lose-window')));
  await expect(page.getByText('9 of 10 ready', { exact: true })).toBeVisible();
  await expect(audio).toHaveValue('');
  await expect(broadcast).toBeVisible();
  if (process.env.TOURNEY_SHOTS) {
    await page.screenshot({ path: process.env.TOURNEY_SHOTS + '/Toolbox-lost.png' });
    await output.screenshot({
      path: process.env.TOURNEY_SHOTS + '/Toolbox-lost-output.png',
    });
  }
  await button(page, 'Pause').click();
  await expect(broadcast).toBeHidden();
  await button(page, 'Resume').click();
  await expect(button(page, 'Show gameplay')).toBeEnabled();
  await button(page, 'Stop capture').click();
  await countSources(page, 0);
  await expectNarrowDesk(page, 780);
});
test('Toolbox stages an editable tournament layout and restores the artwork and hidden slots', async ({
  page,
}) => {
  test.setTimeout(60000);

  await page.setViewportSize({ width: 1440, height: 900 });
  await enterViewer(page, url);
  const select = (name: string, value: string) =>
    page.getByLabel(name, { exact: true }).selectOption(value);
  const click = (name: string) => button(page, name).click();
  await click('How to use');
  await expect(page.getByRole('dialog')).toContainText('osu!tourney');
  await page.keyboard.press('Escape');
  await select('Source', 'players');
  await select('Players per side', '2');
  await input(page, 'North 1 name').fill('Nori');
  await input(page, 'South 1 name').fill('Lyra');
  await input(page, 'North 2 name').fill('Atlas');
  await input(page, 'South 2 name').fill('CC');
  await select('Controls', 'Branding');
  await input(page, 'Tournament name').fill('Polar Open');
  await input(page, 'Round (optional)').fill('Semifinal');
  const image = Buffer.from(
    await page.evaluate(() => {
      const canvas = document.createElement('canvas');
      canvas.width = 200;
      canvas.height = 100;
      const ctx = canvas.getContext('2d')!;
      ctx.fillStyle = '#4a507f';
      ctx.fillRect(0, 0, 200, 100);
      ctx.fillStyle = '#daeeff';
      ctx.font = 'bold 64px sans-serif';
      ctx.fillText('PO', 50, 75);
      return canvas.toDataURL().split(',')[1]!;
    }),
    'base64',
  );
  const file = page.waitForEvent('filechooser');
  await click('Choose logo');
  await (await file).setFiles({ name: 'event.png', mimeType: 'image/png', buffer: image });
  await expect(button(page, 'Replace logo')).toBeVisible();
  await select('Scene', 'Lobby');
  await select('Layout group', 'Drift');
  await select('Controls', 'Song & chat');
  await input(page, 'Song and difficulty').fill('Kinu – Afterglow [Beyond]');
  await input(page, 'Mapper and stats').fill('Synth · 200 BPM · AR 7.25');
  for (const line of ['Host · Welcome to the semifinal', 'Nori · Ready!', 'Lyra · glhf']) {
    await input(page, 'Lobby message').fill(line);
    await click('Add to preview');
  }
  const [output] = await Promise.all([page.waitForEvent('popup'), click('Open output')]);
  await output.setViewportSize({ width: 1600, height: 900 });
  await click('Show lobby');
  await expect(output.getByLabel('Live gameplay')).toBeVisible();
  if (process.env.TOURNEY_SHOTS)
    await output.screenshot({ path: process.env.TOURNEY_SHOTS + '/Toolbox-lobby.png' });
  await click('Mappool');
  await select('Layout group', 'Velocity');
  for (const [group, title] of [
    ['HD', 'Echoes'],
    ['NM', 'Aurora'],
    ['HR', 'Whirlwind'],
    ['DT', 'Monsoon'],
    ['HD', 'Skyline'],
    ['FM', 'Harbor'],
    ['NM', 'Solstice'],
    ['DT', 'Northbound'],
    ['HR', 'Overnight'],
    ['FM', 'Afterglow'],
    ['TB', 'Final stretch'],
  ] as const) {
    await select('Group', group);
    await input(page, 'Map and difficulty').fill(title);
    await input(page, 'Mapper or details').fill('Synth · Expert');
    await page.getByRole('button', { name: /^Add map ·/ }).click();
    if (title === 'Echoes') await click('Ban · North');
    if (title === 'Aurora') await click('Played');
    if (title === 'Northbound') await select('Map status', 'Pick 2');
  }
  const colour = () =>
    output
      .getByLabel('Live gameplay')
      .evaluate((c: HTMLCanvasElement) =>
        Array.from(c.getContext('2d')!.getImageData(500, 610, 10, 1).data),
      );
  const lobby = await colour();
  await click('Update output');
  await expect.poll(colour).not.toEqual(lobby);
  if (process.env.TOURNEY_SHOTS) {
    await output.screenshot({ path: process.env.TOURNEY_SHOTS + '/Toolbox-pool.png' });
  }
  await click('Show scoreboard');
  await select('Scene', 'Gameplay');
  await select('Controls', 'Windows');
  await select('Layout group', 'Classic');
  await select('Players per side', '4');
  await click('Edit layout');
  const tile = button(page, 'Position North 1');
  await tile.focus();
  await tile.press('ArrowRight');
  await tile.scrollIntoViewIfNeeded();
  const box = (await tile.boundingBox())!;
  await page.mouse.move(box.x + 30, box.y + 30);
  await page.mouse.down();
  await page.mouse.move(box.x + 30 + box.width * 0.21, box.y + 30);
  await page.mouse.up();
  await expect.poll(() => tile.evaluate((el) => parseFloat(el.style.left))).toBeCloseTo(5, 1);
  if (process.env.TOURNEY_SHOTS) {
    await page
      .getByLabel('Capture setup')
      .evaluate((node) => node.scrollIntoView({ block: 'center' }));
    await page.screenshot({ path: process.env.TOURNEY_SHOTS + '/Toolbox-editor.png' });
  }
  await click('Swap sides');
  await expect.poll(() => tile.evaluate((el) => parseFloat(el.style.left))).toBeCloseTo(55, 1);
  await page.getByLabel('Show layer', { exact: true }).uncheck();
  await expect(tile).toHaveCount(0);
  await click('Save layout');
  await expect(page.getByText('Stream layout saved on this device.')).toBeVisible();
  await page.reload();
  await click('Set up capture');
  await select('Source', 'players');
  await select('Players per side', '2');
  await click('Load layout');
  await expect(page.getByText('Stream layout loaded in preview.')).toBeVisible();
  await click('Edit layout');
  await expect(tile).toHaveCount(0);
  await select('Players per side', '2');
  await expect(tile).toHaveCount(1);
  await select('Players per side', '4');
  await expect(tile).toHaveCount(0);
  await select('Layout group', 'Hive');
  await expect(tile).toHaveCount(1);
  await select('Controls', 'Branding');
  await expect(button(page, 'Replace logo')).toBeVisible();
  await expect(input(page, 'Tournament name')).toHaveValue('Polar Open');
  await click('Mappool');
  await expect(page.getByLabel('Pool map').locator('option')).toHaveCount(12);
  await expectNarrowDesk(page, 780);
});
for (const client of ['lazer', 'stable'] as const) {
  test(
    'Toolbox ' +
      client +
      ' tracks tosu scores across ties, swaps and lobby changes without publishing drafts',
    async ({ page }) => {
      let send!: (msg: object) => void;
      await page.routeWebSocket('ws://127.0.0.1:24050/websocket/v2', (ws) => {
        // Live tosu continues sending packets between score changes. Silence for five
        // seconds deliberately takes the scene off air, even on a slow test runner.
        let latest = '';
        send = (msg) => {
          latest = JSON.stringify(msg);
          ws.send(latest);
        };
        const beat = setInterval(() => {
          if (latest) ws.send(latest);
        }, 500);
        ws.onClose(() => clearInterval(beat));
        page.once('close', () => clearInterval(beat));
      });
      await enterViewer(page, url);
      await page.evaluate(() => (document.documentElement.dataset.pick = 'window'));
      const click = (name: string) => button(page, name).click();
      await click('Choose Spectator window');
      await page.getByLabel('Controls', { exact: true }).selectOption('Scores');
      await click('Connect tosu');
      await expect.poll(() => !!send).toBe(true);
      const feed = (left: number, right: number, roomID = 111) =>
        send({
          client,
          room: { roomID },
          tourney: {
            team: { left: 'North', right: 'South' },
            scoreVisible: true,
            totalScore: { left, right },
            chat: [{ name: 'Ref', message: 'Good luck' }],
            clients: [
              {
                team: 'left',
                user: { name: 'Nori' },
                play: { score: left, pp: { current: 51.8 } },
              },
              { team: 'right', user: { name: 'Lyra' }, play: { score: right } },
            ],
          },
        });
      feed(500, 100);
      await expect(page.getByText(/Nori · 500 · 51.8 pp/)).toBeVisible();
      await expect(page.getByLabel('Share live chat in this scene')).not.toBeChecked();
      const [out] = await Promise.all([page.waitForEvent('popup'), click('Open output')]);
      await click('Show gameplay');
      const canvas = out.getByLabel('Live gameplay');
      const bar = () =>
        canvas.evaluate((c: HTMLCanvasElement) => {
          const ctx = c.getContext('2d')!;
          const pixel = (x: number) =>
            ctx
              .getImageData(c.width * x, c.height * 0.757, 1, 1)
              .data.slice(0, 3)
              .join(',');
          return [pixel(0.35) !== pixel(0.02), pixel(0.65) !== pixel(0.98)];
        });
      await expect.poll(bar).toEqual([true, false]);
      feed(0, 0);
      await expect.poll(bar).toEqual([false, false]);
      feed(100, 500);
      await expect.poll(bar).toEqual([false, true]);
      await click('Swap sides');
      await expect.poll(bar).toEqual([true, false]);
      await expect(input(page, 'North total')).toHaveValue('');
      await page.getByLabel('Scene', { exact: true }).selectOption('Lobby');
      await page.getByLabel('Share live chat in this scene').check();
      await click('Update output');
      feed(0, 0, 222);
      feed(0, 0);
      await expect(canvas).toBeHidden();
      await expect(page.getByLabel('Share live chat in this scene')).not.toBeChecked();
      feed(0, 0, 0);
      await expect(page.getByLabel('Share live chat in this scene')).toBeDisabled();
      await click('Add chat line 1 to preview');
      await click('Disconnect tosu');
      await input(page, 'North broadcast score').fill('800');
      await input(page, 'South broadcast score').fill('400');
      await expect(page.getByText(/North \+400/)).toBeVisible();
    },
  );
}
test('Toolbox switches sample layouts by team size and stages team introductions', async ({
  page,
}) => {
  test.setTimeout(60000);
  await page.setViewportSize({ width: 1440, height: 900 });
  await enterViewer(page, url);
  const select = (name: string, value: string) =>
    page.getByLabel(name, { exact: true }).selectOption(value);
  await button(page, 'Teams').click();
  await select('Players per side', '5');
  const roster = ['Nori', 'Rei', 'Atlas', 'Mio', 'Ash', 'Lyra', 'Robin', 'Sky', 'Jules', 'Kit'];
  await input(page, 'North seed (optional)').fill('3');
  await input(page, 'South seed (optional)').fill('7');
  for (const [i, name] of roster.entries())
    await input(page, (i < 5 ? 'North ' : 'South ') + ((i % 5) + 1) + ' name').fill(name);
  await select('Controls', 'Branding');
  await input(page, 'Tournament name').fill('POLAR OPEN');
  await input(page, 'Round (optional)').fill('Semifinal');
  await select('Layout group', 'Hive');
  const [output] = await Promise.all([
    page.waitForEvent('popup'),
    button(page, 'Open output').click(),
  ]);
  await output.setViewportSize({ width: 1600, height: 900 });
  await button(page, 'Show teams').click();
  const audience = output.getByLabel('Live gameplay');
  await expect(audience).toBeVisible();
  if (process.env.TOURNEY_SHOTS)
    await output.screenshot({ path: process.env.TOURNEY_SHOTS + '/Toolbox-teams.png' });
  const pixels = () =>
    audience.evaluate((el: HTMLCanvasElement) =>
      Array.from(el.getContext('2d')!.getImageData(926, 550, 80, 1).data),
    );
  const before = await pixels();
  await select('Scene', 'Lobby');
  for (const [group, motion] of [
    ['Classic', 'Still'],
    ['Velocity', 'Lines'],
    ['Drift', 'Circles'],
    ['Hive', 'Honeycomb'],
  ] as const) {
    await select('Layout group', group);
    await expect(page.getByLabel('Background animation')).toHaveValue(motion);
  }
  await select('Controls', 'Layout');
  for (let n = 5; n >= 1; n--) {
    await select('Players per side', String(n));
    await expect(page.getByRole('button', { name: /Position (North|South) [1-5]/ })).toHaveCount(
      2 * n,
    );
  }
  await expect.poll(pixels).toEqual(before);
  await button(page, 'Update output').click();
  await expect.poll(pixels).not.toEqual(before);
  await button(page, 'Show scoreboard').click();
  await select('Controls', 'Branding');
  await select('Background animation', 'Lines');
  await select('Layout group', 'Classic');
  await button(page, 'Save layout').click();
  await expect(page.getByText('Stream layout saved on this device.')).toBeVisible();
  await page.reload();
  await button(page, 'Set up capture').click();
  await button(page, 'Load layout').click();
  await expect(page.getByText('Stream layout loaded in preview.')).toBeVisible();
  await select('Layout group', 'Hive');
  await select('Controls', 'Branding');
  await expect(page.getByLabel('Background animation')).toHaveValue('Lines');
  await button(page, 'Teams').click();
  await expect(input(page, 'North 1 name')).toHaveValue('Nori');
  await expect(input(page, 'South seed (optional)')).toHaveValue('7');
});

test('Toolbox manages custom broadcast scenes and immediately hides public layers', async ({
  page,
}) => {
  test.setTimeout(60000);
  await page.setViewportSize({ width: 1600, height: 1000 });
  await enterViewer(page, url);
  const click = (name: string) => button(page, name).click();
  const control = (name: string) => page.getByLabel(name, { exact: true });
  const select = (name: string, value: string) => control(name).selectOption(value);
  await click('Pause');
  await select('Layout group', 'Hive');
  await select('Scene', 'soon');
  await click('Manage scenes');
  await control('Lobby chat').check();
  await input(page, 'Subtitle').fill('Semifinal  ·  North vs South');
  await select('Controls', 'Branding');
  await input(page, 'Tournament name').fill('POLAR OPEN');
  await select('Controls', 'Gradients');
  await control('Enable gradient').check();
  await select('Direction', 'Right');
  await select('Gradient layer', '1');
  await control('Enable gradient').check();
  await control('Animate gradient').check();
  await select('Controls', 'Song & chat');
  await input(page, 'Lobby message').fill('Host · Welcome to the semifinals!');
  await click('Add to preview');
  const [output] = await Promise.all([page.waitForEvent('popup'), click('Open output')]);
  await output.setViewportSize({ width: 1600, height: 900 });
  await click('Show starting soon');
  const air = output.getByLabel('Live gameplay');
  await expect(air).toBeVisible();
  const pixel = () =>
    air.evaluate((el: HTMLCanvasElement) =>
      [0.1, 0.8].map((x) =>
        Array.from(el.getContext('2d')!.getImageData(el.width * x, el.height * 0.85, 2, 1).data),
      ),
    );
  const before = await pixel();
  if (process.env.TOURNEY_SHOTS)
    await output.screenshot({ path: process.env.TOURNEY_SHOTS + '/Toolbox-soon.png' });
  await click('Manage scenes');
  await input(page, 'Scene name').fill('On deck');
  await click('Duplicate scene');
  const id = await control('Scene').inputValue();
  expect(id).toMatch(/^custom-/);
  await input(page, 'Headline').fill('Up next');
  await select('Controls', 'Gradients');
  await select('Gradient layer', '0');
  await click('Customize this gradient');
  await select('Direction', 'Up');
  await expect.poll(pixel).toEqual(before);
  // The audience must redact the last delivered frame even when the compositor stalls.
  await page.evaluate(() => {
    const make = window.createImageBitmap;
    const wait = new Promise<void>((resolve) =>
      window.addEventListener(
        'resume-frames',
        () => {
          window.createImageBitmap = make;
          resolve();
        },
        { once: true },
      ),
    );
    window.createImageBitmap = new Proxy(make, {
      async apply(target, receiver, args) {
        await wait;
        return Reflect.apply(target, receiver, args);
      },
    });
  });
  await click('Collapse');
  await click('Hide chat now');
  await expect.poll(async () => (await pixel())[0]).not.toEqual(before[0]);
  expect((await pixel())[1]).toEqual(before[1]);
  await page.evaluate(() => window.dispatchEvent(new Event('resume-frames')));
  await click('Show controls');
  await click('Update output');
  await expect(button(page, 'Restore chat')).toBeVisible();
  await expect.poll(async () => (await pixel())[1]).not.toEqual(before[1]);
  await click('On-air layers');
  await click('Hide Announcement');
  await expect(button(page, 'Restore Announcement')).toBeVisible();
  await click('Restore Announcement');
  await click('Restore chat');
  await click('Show scoreboard');
  await select('Scene', 'soon');
  await expect(control('Direction')).toHaveValue('Right');
  await select('Scene', id);
  await expect(control('Direction')).toHaveValue('Up');
  await click('Use shared gradient');
  await expect(control('Direction')).toHaveValue('Right');
  await click('Customize this scene');
  await select('Direction', 'Down');
  if (process.env.TOURNEY_SHOTS) {
    await page.getByLabel('Capture setup').evaluate((el) => el.scrollIntoView({ block: 'center' }));
    await page.screenshot({ path: process.env.TOURNEY_SHOTS + '/Toolbox-gradients.png' });
  }
  await click('Edit layout');
  await select('Layer', 'chat');
  const chat = button(page, 'Position Lobby chat');
  const x = () => chat.evaluate((el) => el.style.left);
  const initial = await x();
  await click('Center horizontally');
  expect(await x()).not.toEqual(initial);
  await click('Undo layout');
  expect(await x()).toBe(initial);
  await click('Redo layout');
  await control('Lock position').check();
  const locked = await x();
  await chat.press('ArrowLeft');
  expect(await x()).toBe(locked);
  await click('Save layout');
  await expect(page.getByText('Stream layout saved on this device.')).toBeVisible();
  await page.reload();
  await click('Set up capture');
  await click('Load layout');
  await expect(control('Scene')).toHaveValue(id);
  await select('Controls', 'Gradients');
  await expect(control('Direction')).toHaveValue('Down');
  await select('Gradient layer', '1');
  await expect(control('Animate gradient')).toBeChecked();
  await click('Edit layout');
  await select('Layer', 'chat');
  await expect(control('Lock position')).toBeChecked();
  expect(await x()).toBe(locked);
  await click('Manage scenes');
  await expect(input(page, 'Headline')).toHaveValue('Up next');
  await click('Delete scene');
  await click('Delete');
  await expect(control('Scene')).toHaveValue('soon');
  await expect(input(page, 'Headline')).toHaveValue('Starting soon');
  await expectNarrowDesk(page, 810);
});
