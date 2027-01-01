import AxeBuilder from '@axe-core/playwright';
import { test, expect, type Page } from '@playwright/test';
import { readFile } from 'node:fs/promises';
import {
  parse,
  defaults,
  alpha,
  readProject,
  subtitleCopy,
} from '../modules/lyric-storyboard/src/timing';

const lrc = '[offset: 100]\r\n[00:01.10][00:05.10]Lift 2\r\n[00:02.10]\r\n[00:03.10]Hall 東';
const srt =
  '1\n00:00:01,000 --> 00:00:01,100\nDoor\n二\n\n2\n00:00:02,000 --> 00:00:03,000\n../entry,"';
test('line boundaries, offsets, gaps and rejected inputs', () => {
  const cues = parse({ ...defaults, source: lrc, offset: '+250' }).cues;
  expect(cues.map((c) => [c.start, c.end])).toEqual([
    [1250, 2250],
    [3250, 5250],
    [5250, 8250],
  ]);
  const first = parse({ ...defaults, source: srt }).cues[0]!;
  expect([999, 1000, 1025, 1050, 1099, 1100].map((t) => alpha(first, t, defaults))).toEqual([
    0, 0, 0.5, 1, 0.02, 0,
  ]);
  expect(parse({ ...defaults, source: '[00:01]A\n[00:02]\n[00:02]B' }).cues[1]?.start).toBe(2000);
  for (const source of [
    srt.replace('02,000', '01,025'),
    '[00:01]A\n[00:01]B',
    '[00:61]Q',
    '[00:01]'.repeat(501) + 'R',
    'X'.repeat(131073),
    '[00:01]<00:01.5>X',
    srt.replace('01,100', '00,100'),
  ])
    expect(() => parse({ ...defaults, source })).toThrow();
  expect(() => parse({ ...defaults, source: lrc, offset: '-1001' })).toThrow(/before zero/);
  expect(() => readProject('{"version":2}')).toThrow();
});

test('subtitle copies preserve gaps and reject ranges that cannot reopen', () => {
  const { cues } = parse({ ...defaults, source: lrc, offset: '+250' });
  const copy = subtitleCopy(cues, 2, 3, '-1000');
  expect(
    parse({ ...defaults, source: copy.text }).cues.map(({ start, end, text }) => [
      start,
      end,
      text,
    ]),
  ).toEqual([
    [1250, 2250, 'Lift 2'],
    [2250, 4250, 'Hall 東'],
    [4250, 7250, 'Lift 2'],
  ]);
  expect(cues[1]!.start).toBe(3250);
  expect(() => subtitleCopy(cues, 2, 2, '1')).toThrow(/overlap cue 3/);
  expect(() => subtitleCopy(cues, 2, 2, '-1001')).toThrow(/overlap cue 1/);
  expect(() => subtitleCopy(cues, 3, 2, '0')).toThrow(/first cue/);
  expect(() => subtitleCopy(cues, 1, 1, '-1251')).toThrow(/before zero/);
  expect(() => subtitleCopy(cues, 1, 1, '1.5')).toThrow(/whole number/);
  const arrow = parse({ ...defaults, source: '[00:01]A --> B' }).cues;
  expect(() => subtitleCopy(arrow, 1, 1, '0')).toThrow(/arrow/);
  const stamps = Array.from(
    { length: 500 },
    (_, i) => '[' + Math.floor(i / 60) + ':' + String(i % 60).padStart(2, '0') + ']',
  ).join('');
  const expanded = parse({ ...defaults, source: stamps + '東'.repeat(100) }).cues;
  expect(() => subtitleCopy(expanded, 1, 500, '0')).toThrow(/128 KiB/);
});

// Read ZIP local headers independently of the writer. PNGs are already compressed.
function entries(bytes: Buffer) {
  const files = new Map<string, Buffer>();
  let pos = 0;
  while (bytes.readUInt32LE(pos) === 0x04034b50) {
    expect(bytes.readUInt16LE(pos + 8)).toBe(0);
    const size = bytes.readUInt32LE(pos + 18);
    const end = pos + 30 + bytes.readUInt16LE(pos + 26);
    const name = bytes.toString('ascii', pos + 30, end);
    expect(name).toMatch(/^(storyboard\.osb|sb\/lyrics\/\d{4}\.png)$/);
    expect(files.has(name)).toBeFalsy();
    const start = end + bytes.readUInt16LE(pos + 28);
    files.set(name, bytes.subarray(start, start + size));
    pos = start + size;
  }
  expect(bytes.readUInt32LE(pos)).toBe(0x02014b50);
  return files;
}
async function open(page: Page, name: string, buffer: Buffer) {
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Open file' }).press('Enter');
  await (await chooser).setFiles({ name, buffer, mimeType: 'text/plain' });
}
async function download(page: Page, name: string) {
  const event = page.waitForEvent('download');
  await page.getByRole('button', { name }).click();
  return readFile(await (await event).path());
}
const url = 'http://127.0.0.1:' + (process.env.LYRIC_TOOLBOX_PORT ?? 4420) + '/';
test('handles native Save As cancellation, error and retry without downloads', async ({ page }) => {
  const packets: Buffer[] = [];
  const downloads: string[] = [];
  page.on('download', (d) => downloads.push(d.suggestedFilename()));
  let complete: ((ok: boolean) => void) | undefined;
  await page.exposeFunction('testNativeSave', async (encoded: string) => {
    packets.push(Buffer.from(encoded, 'base64'));
    if (packets.length % 3 === 1) return false;
    if (packets.length % 3 === 2) throw Error('private destination');
    return new Promise<boolean>((resolve) => {
      complete = resolve;
    });
  });
  await page.addInitScript(() => {
    Object.assign(window, {
      isTauri: true,
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        unregisterCallback() {},
        async invoke(command: string, args: Uint8Array) {
          if (command === 'storyboard_save') {
            if (!(args instanceof Uint8Array)) throw Error('Expected binary IPC');
            return (
              window as unknown as { testNativeSave: (encoded: string) => Promise<boolean> }
            ).testNativeSave(btoa(String.fromCharCode(...args)));
          }
          if (command === 'plugin:event|listen') return 1;
          if (['score_sources', 'music_collections', 'viewer_attempts'].includes(command))
            return [];
          return null;
        },
      },
    });
  });
  await page.goto(url + '#lyric-storyboard');
  const source = page.getByLabel('Paste LRC or SRT');
  await source.fill(lrc);
  for (const kind of ['project', 'ZIP']) {
    const button = page.getByRole('button', { name: 'Save ' + kind, exact: true });
    await button.press('Enter');
    await expect(page.getByText('Save cancelled.')).toBeVisible();
    await expect(button).toBeFocused();
    await button.click();
    await expect(page.getByText(/Save failed/)).toBeVisible();
    await expect(page.getByText(/private destination/)).toHaveCount(0);
    await button.click();
    const busy = page.getByRole('button', { name: 'Saving ' + kind + '…' });
    await expect(busy).toBeDisabled();
    await busy.press('Enter');
    await expect.poll(() => typeof complete).toBe('function');
    complete!(true);
    complete = undefined;
    await expect(
      page.getByText(kind === 'ZIP' ? 'Storyboard ZIP saved.' : /Project saved\./),
    ).toBeVisible();
    await expect(button).toBeFocused();
    await expect(source).toHaveValue(lrc.replaceAll('\r', ''));
  }
  expect(downloads).toHaveLength(0);
  expect(packets).toHaveLength(6);
  expect(JSON.parse(packets[0]!.toString())).toEqual({
    ...defaults,
    source: lrc.replaceAll('\r', ''),
  });
  const raw = packets[5]!;
  const boundary = raw.indexOf(10);
  const [y, cues, sizes] = JSON.parse(raw.subarray(0, boundary).toString());
  expect(y).toBe(400);
  expect(cues).toEqual([
    [1, 1000, 2000, 200],
    [2, 3000, 5000, 200],
    [1, 5000, 8000, 200],
  ]);
  expect(sizes).toHaveLength(2);
  expect(raw.length).toBe(boundary + 1 + sizes[0] + sizes[1]);
  expect(raw.subarray(boundary + 1, boundary + 9).toString('hex')).toBe('89504e470d0a1a0a');
  const exportButton = page.getByRole('button', { name: 'Export SRT…' });
  await exportButton.click();
  const shift = page.getByLabel('Shift (ms)');
  await shift.fill('100');
  const save = page.getByRole('button', { name: 'Save SRT' });
  await save.press('Enter');
  await expect(page.getByText('Save cancelled.')).toBeVisible();
  await expect(save).toBeFocused();
  await save.click();
  await expect(page.getByText(/Save failed.*\.srt/)).toBeVisible();
  await expect(shift).toHaveValue('100');
  await save.click();
  await expect.poll(() => typeof complete).toBe('function');
  await page.getByRole('button', { name: 'Saving SRT…' }).press('Enter');
  complete!(true);
  await expect(page.getByText('SRT saved.')).toBeVisible();
  await expect(exportButton).toBeFocused();
  expect(downloads).toHaveLength(0);
  expect(packets).toHaveLength(9);
  expect(packets[8]!.toString()).toBe(
    'SRT\n[[1100,2100,"Lift 2"],[3100,5100,"Hall 東"],[5100,8100,"Lift 2"]]',
  );
});
test('corrected SRT exports only the selected timing shift and leaves the editor unchanged', async ({
  page,
}) => {
  await page.goto(url);
  await page.getByRole('link', { name: 'Open Lyrics to Storyboard Generator' }).click();
  await page.setViewportSize({ width: 375, height: 700 });
  const source = page.getByLabel('Paste LRC or SRT');
  await source.fill(srt);
  await page.getByLabel('Offset (ms)').fill('100');
  const button = page.getByRole('button', { name: 'Export SRT…' });
  await button.click();
  const dialog = page.getByRole('dialog', { name: 'Export SRT' });
  await dialog.getByLabel('Last cue').selectOption('1');
  const shift = dialog.getByLabel('Shift (ms)');
  await dialog.getByLabel('First cue').selectOption('2');
  await expect(dialog.getByRole('status')).toContainText('Choose a first cue');
  await expect(shift).not.toHaveAttribute('aria-invalid', 'true');
  await expect(dialog.getByRole('button', { name: 'Download SRT' })).toBeDisabled();
  await dialog.getByLabel('First cue').selectOption('1');
  await shift.fill('901');
  await expect(shift).toHaveAttribute('aria-invalid', 'true');
  await expect(dialog.getByText(/overlap cue 2/)).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Download SRT' })).toBeDisabled();
  await shift.fill('200');
  await expect(dialog.getByText(/00:00:01,300/)).toBeVisible();
  expect(await dialog.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  const bytes = await download(page, 'Download SRT');
  expect(bytes.toString()).toBe(
    '1\r\n00:00:01,300 --> 00:00:01,400\r\nDoor\r\n二\r\n\r\n2\r\n00:00:02,100 --> 00:00:03,100\r\n../entry,"\r\n\r\n',
  );
  await expect(button).toBeFocused();
  await expect(source).toHaveValue(srt);
  await expect(page.getByLabel('Offset (ms)')).toHaveValue('100');
  await button.click();
  await expect(shift).toHaveValue('0');
  await page.keyboard.press('Escape');
  await expect(button).toBeFocused();
  await open(page, 'copy.srt', bytes);
  await page.getByRole('button', { name: 'Replace draft' }).click();
  await expect(page.getByLabel('Offset (ms)')).toHaveValue('0');
  await expect(source).toHaveValue(bytes.toString().replaceAll('\r', ''));
});
test('edits, seeks, restores and exports complete assets', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('osu-toolbox.home.v1', '{"layout":"cards"}'));
  await page.goto(url);
  const launch = page.getByRole('link', { name: /Open Lyrics to Storyboard Generator/ });
  await launch.click();
  const source = page.getByLabel('Paste LRC or SRT');
  await expect(source).toHaveValue('');
  await page.context().setOffline(true);
  await open(page, 'test.lrc', Buffer.from(lrc));
  await expect(source).toBeFocused();
  await page.getByLabel('Offset (ms)').fill('250');
  const time = page.getByRole('textbox', { name: /Time of/ });
  await time.fill('1.249');
  await time.press('Enter');
  await expect(page.getByText('No text at this time.')).toBeVisible();
  await page.getByRole('slider', { name: /Time of/ }).press('ArrowRight');
  await expect(page.getByText('Cue 1 of 3')).toBeVisible();
  await page.getByRole('button', { name: 'Next', exact: true }).press('Enter');
  await expect(page.getByText('Cue 2 of 3')).toBeVisible();
  await page.getByRole('button', { name: 'Play', exact: true }).press('Space');
  await expect
    .poll(async () => Number(await page.getByRole('slider', { name: /Time of/ }).inputValue()))
    .toBeGreaterThan(3450);
  const back = page.getByRole('link', { name: 'Back to Toolbox' });
  await back.click();
  await launch.click();
  await expect(page.getByRole('button', { name: 'Play', exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Play', exact: true }).click();
  await page.getByRole('button', { name: 'Pause', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Play', exact: true })).toBeVisible();
  await expect(page.getByLabel('Offset (ms)')).toHaveValue('250');
  await open(page, 'bad.srt', Buffer.from('invalid'));
  await expect(page.getByText(/File not opened/)).toBeVisible();
  await expect(source).toHaveValue(lrc.replaceAll('\r', ''));
  const project = await download(page, 'Save project');
  expect(JSON.parse(project.toString()).offset).toBe('250');
  const files = entries(await download(page, 'Download ZIP'));
  expect(files.size).toBe(3);
  const osb = files.get('storyboard.osb')!.toString();
  expect(osb).toMatch(/^\[Events\]\r\nSprite,Foreground,Centre,"sb\/lyrics\/0001.png",320,400/);
  expect(osb).toContain(' F,0,1250,1450,0,1\r\n F,0,2050,2250,1,0');
  expect(osb).toContain(' F,0,8050,8250,1,0');
  const paths = [...osb.matchAll(/Sprite,Foreground,Centre,"([^"]+)"/g)].map((m) => m[1]!);
  expect(paths).toHaveLength(3);
  expect(paths[2]).toBe(paths[0]);
  for (const path of new Set(paths)) {
    expect(
      await page.evaluate(async (base64) => {
        const bitmap = await createImageBitmap(
          new Blob([Uint8Array.from(atob(base64), (c) => c.charCodeAt(0))], {
            type: 'image/png',
          }),
        );
        const ctx = new OffscreenCanvas(bitmap.width, bitmap.height).getContext('2d')!;
        ctx.drawImage(bitmap, 0, 0);
        const pixels = ctx.getImageData(0, 0, bitmap.width, bitmap.height).data;
        return (
          bitmap.width <= 640 && pixels[3] === 0 && pixels.some((v, i) => i % 4 === 3 && v > 0)
        );
      }, files.get(path)!.toString('base64')),
    ).toBeTruthy();
  }
  await open(page, 'next.srt', Buffer.from(srt));
  await page.getByRole('dialog').waitFor();
  await page.keyboard.press('Escape');
  await expect(source).toHaveValue(lrc.replaceAll('\r', ''));
  await open(page, 'next.srt', Buffer.from(srt));
  await page.getByRole('button', { name: 'Replace draft' }).click();
  await expect(source).toHaveValue(srt);
  const second = entries(await download(page, 'Download ZIP'))
    .get('storyboard.osb')!
    .toString();
  expect(second).toContain(' F,0,1000,1050,0,1\r\n F,0,1050,1100,1,0');
  expect(second).not.toContain('../');
  await open(page, 'project.json', project);
  await page.getByRole('button', { name: 'Replace draft' }).click();
  await page.context().setOffline(false);
  await page.reload();
  await expect(page.getByLabel('Offset (ms)')).toHaveValue('250');
  await page.setViewportSize({ width: 480, height: 800 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(480);
  await page.getByRole('button', { name: 'Reset settings' }).click();
  await page.getByRole('slider', { name: /Time of/ }).press('Home');
  await source.fill('[00:00.00]' + 'W'.repeat(100));
  await expect(page.getByText(/too wide/)).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(480);
  await source.fill('[00:00.00]Door');
  await expect(page.getByRole('slider', { name: /Time of/ })).toHaveValue('200');
  await page.emulateMedia({ colorScheme: 'light' });
  const results = await new AxeBuilder({ page })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
    .analyze();
  expect(results.violations.map((v) => [v.id, v.nodes.map((n) => n.target)])).toEqual([]);
  await page.getByLabel('Style', { exact: true }).selectOption('cut');
  await page.getByLabel('Position', { exact: true }).selectOption('top');
  const cut = entries(await download(page, 'Download ZIP'))
    .get('storyboard.osb')!
    .toString();
  expect(cut).toContain('",320,80\r\n F,0,0,3000,1,1');
  await source.fill('invalid');
  await expect(page.getByRole('button', { name: 'Download ZIP' })).toBeDisabled();
});
test('cancels rendering and retries without losing edits', async ({ page }) => {
  await page.goto(url + '#lyric-storyboard');
  const source = page.getByLabel('Paste LRC or SRT');
  await source.fill(srt);
  await page.evaluate(() => {
    const original = HTMLCanvasElement.prototype.toBlob;
    HTMLCanvasElement.prototype.toBlob = function (callback) {
      HTMLCanvasElement.prototype.toBlob = original;
      setTimeout(() => original.call(this, callback), 500);
    };
  });
  const downloads: string[] = [];
  page.on('download', (d) => downloads.push(d.suggestedFilename()));
  const button = page.getByRole('button', { name: 'Download ZIP' });
  await button.click();
  await page.getByRole('button', { name: 'Cancel export' }).press('Enter');
  await expect(button).toBeFocused();
  await expect(page.getByText('Export cancelled.')).toBeVisible();
  await expect(source).toHaveValue(srt);
  await download(page, 'Download ZIP');
  await page.waitForTimeout(550);
  expect(downloads).toEqual(['lyric-storyboard.zip']);
});
test('survives corrupt storage and failed image encoding', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('lyric-storyboard.draft.v1', 'bad'));
  await page.goto(url + '#lyric-storyboard');
  await expect(page.getByText(/Local draft unavailable/)).toBeVisible();
  await page.evaluate(() => {
    HTMLCanvasElement.prototype.toBlob = (done) => done(null);
    Storage.prototype.setItem = () => {
      throw Error('blocked');
    };
  });
  await page.getByLabel('Paste LRC or SRT').fill(srt);
  await expect(page.getByText(/Draft could not be saved/)).toBeVisible();
  await page.getByRole('button', { name: 'Download ZIP' }).click();
  await expect(page.getByText(/Export failed/)).toBeVisible();
  await expect(page.getByRole('button', { name: 'Download ZIP' })).toBeFocused();
  await expect(page.getByLabel('Paste LRC or SRT')).toHaveValue(srt);
});
