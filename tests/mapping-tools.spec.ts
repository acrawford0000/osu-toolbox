import { expect, test, type Page } from '@playwright/test';
import { captureHomePreviews } from '../tooling/home-previews';
import type { Snapshot } from '../modules/mapping-tools/src/desktop';

const url = 'http://127.0.0.1:' + (process.env.MAPPING_TOOLBOX_PORT || 4420) + '/';
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const apply = 'Apply all 6 to copy';
type Timing = Pick<Snapshot, 'times' | 'ends'>;

// Simulate only native replies here. Rust tests exercise the actual file and transaction layers.
async function start(page: Page) {
  await page.addInitScript(() => {
    const base = [42000, 42250, 42500, 42750, 43250, 43500];
    const shift = (data: Timing, n: number) => ({
      times: data.times.map((time) => time + n),
      ends: data.ends.map((time) => time + n),
    });
    let release: (() => void) | undefined;
    Object.assign(window, {
      isTauri: true,
      __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        unregisterCallback() {},
        async invoke(
          command: string,
          args: {
            request: {
              op: string;
              id: number;
              expected: number;
              version: number;
              offset: number;
              token: string;
              text: string;
            };
          },
        ) {
          if (command === 'mapping_cancel') {
            release?.();
            return;
          }
          if (command !== 'mapping_tools') return null;
          const r = args.request;
          const state: { head: Snapshot; backups: Timing[] } | null = JSON.parse(
            sessionStorage.mapping || 'null',
          );
          if (r.op === 'list') return state ? [state.head.copy] : [];
          if (r.op === 'validate') {
            if (!/^\ufeffosu file format v(14|128)\r\n/.test(r.text))
              throw Error('Invalid synthetic source.');
            sessionStorage.validated = r.text;
            return;
          }
          if (r.op === 'example' || r.op === 'open') {
            const file = r.op === 'open';
            if (file && sessionStorage.validated !== r.text) throw Error('Unvalidated');
            const mixed = file && r.text.startsWith('\ufeffosu file format v128');
            const times = mixed ? [3.1, 1002.4, 2007.125, 4300.25] : file ? [...base, 44000] : base;
            const ends = mixed ? [3.1, 1502.4, 3009.125, 5900.25] : times;
            const kinds: Snapshot['kinds'] = mixed
              ? ['circle', 'slider', 'spinner', 'hold']
              : times.map(() => 'circle');
            const copy = {
              id: 1,
              name: 'Glass Harbor [Hard].osu',
              title: 'Glass Harbor [Hard]',
              version: 2,
            };
            const history = [
              { version: 2, label: 'Shift −4 ms', created: 2000 },
              { version: 1, label: 'Imported', created: 1000 },
            ];
            const head = { copy, times, ends, kinds, shown: 2, history };
            sessionStorage.mapping = JSON.stringify({
              head,
              backups: [shift(head, 4), { times, ends }],
            });
            return head;
          }
          if (!state || r.id !== 1) throw Error('No copy');
          const { head, backups } = state;
          if (r.op === 'read' && r.version === 2 && sessionStorage.damaged)
            throw Error('Damaged backup.');
          if (r.op === 'read')
            return r.version ? { ...head, shown: r.version, ...backups[r.version - 1] } : head;
          if (r.expected !== head.copy.version) throw Error('Stale copy');
          if (r.op === 'remove') {
            delete sessionStorage.mapping;
            return;
          }
          if (r.op === 'preview') {
            if (head.kinds.includes('slider') && r.offset > 100)
              throw Error("This offset changes a slider's duration. Try a smaller offset.");
            if (sessionStorage.delay)
              await new Promise<void>((done) => {
                release = done;
              });
            return {
              ...shift(head, r.offset),
              offset: r.offset,
              token: 'verified-' + r.offset,
            };
          }
          if (r.op === 'apply' && r.token !== 'verified-' + r.offset)
            throw Error('Preview mismatch');
          if (sessionStorage.failSave) throw Error('Backup failed. Check free space.');
          const restore = r.op === 'restore';
          if (!restore && r.op !== 'apply') throw Error('Unexpected command');
          Object.assign(head, restore ? backups[r.version - 1]! : shift(head, r.offset));
          head.shown = ++head.copy.version;
          head.history.unshift({
            version: head.shown,
            created: 3000,
            label: restore ? 'Restored v' + r.version : 'Shift +' + r.offset + ' ms',
          });
          backups.push({ times: head.times, ends: head.ends });
          sessionStorage.mapping = JSON.stringify(state);
          return head;
        },
      },
    });
  });
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.goto(url);
  await page.locator('[data-home-app="mapping-tools"]').click();
  await expect(button(page, 'Try example')).toBeEnabled();
}

test('Mapping tools · preview, Home round trip, apply, undo, restart and restore', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1360, height: 840 });
  await start(page);
  await button(page, 'Try example').click();
  await expect(button(page, apply)).toBeEnabled();
  await expect(page.getByRole('table').getByText('00:42:512')).toBeVisible();
  await expect(button(page, 'Circle 3')).toHaveAttribute('aria-pressed', 'true');
  if (process.env.MAPPING_CAPTURE) {
    await page.evaluate(() => document.fonts.ready);
    await page.waitForTimeout(500);
    await page.screenshot({ path: process.env.MAPPING_CAPTURE + '/Mapping-tools-implemented.png' });
    console.log(await captureHomePreviews(page, 'mapping-tools'));
  }
  await button(page, 'Circle 5').focus();
  await page.keyboard.press('Enter');
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await page.locator('[data-home-app="mapping-tools"]').click();
  await expect(button(page, 'Circle 5')).toHaveAttribute('aria-pressed', 'true');
  await expect(button(page, 'Circle 5')).toBeFocused();
  const offset = page.getByLabel('Time offset (ms)');
  await offset.fill('0');
  await expect(button(page, apply)).toBeDisabled();
  await offset.fill('-4');
  await expect(button(page, apply)).toBeDisabled();
  await button(page, 'Preview changes').click();
  await expect(page.getByRole('table').getByText('00:41:996')).toBeVisible();
  await offset.fill('+12');
  await button(page, 'Preview changes').click();
  await page.evaluate(() => (sessionStorage.failSave = 'yes'));
  await button(page, apply).click();
  await expect(page.getByText(/Backup failed/)).toBeFocused();
  await page.evaluate(() => delete sessionStorage.failSave);
  await button(page, apply).click();
  await expect(page.getByText('Toolbox copy v3')).toBeVisible();
  await button(page, 'Undo last shift (+12 ms)').click();
  await button(page, 'Undo shift').click();
  await expect(page.getByText('Toolbox copy v4')).toBeVisible();
  await expect(offset).toBeFocused();
  await page.reload();
  await button(page, 'Open copy 1 of Glass Harbor [Hard]').click();
  await button(page, 'Backups & restore').click();
  await button(page, 'Inspect v3').click();
  const table = page.getByRole('table', { name: 'Hit objects' });
  await expect(table.getByRole('columnheader')).toHaveText([
    'Object',
    'Current (v4)',
    'Backup (v3)',
  ]);
  await expect(
    table
      .getByRole('row')
      .filter({ has: button(page, 'Circle 3') })
      .getByRole('cell'),
  ).toHaveText(['Circle 3', '00:42:500', '00:42:512']);
  await expect(page.getByText(/6 of 6 objects differ/)).toBeVisible();
  await expect(button(page, 'Circle 3')).toBeFocused();
  await page.evaluate(() => (sessionStorage.damaged = 'yes'));
  await button(page, 'Inspect v2').click();
  await expect(page.getByText(/Could not inspect v2/)).toBeFocused();
  await expect(button(page, 'Restore v3')).toHaveCount(0);
  await page.evaluate(() => delete sessionStorage.damaged);
  await button(page, 'Retry v2').click();
  await expect(button(page, 'Restore v2')).toBeVisible();
  await expect(page.getByText(/0 of 6 objects differ/)).toBeVisible();
  await button(page, 'Inspect v3').click();
  await button(page, 'Restore v3').click();
  await button(page, 'Restore copy').click();
  await expect(page.getByText('Toolbox copy v5')).toBeVisible();
  await button(page, 'Open copy').click();
  await button(page, 'Remove copy #1 of Glass Harbor [Hard]').click();
  await page.keyboard.press('Escape');
  await button(page, 'Remove copy #1 of Glass Harbor [Hard]').click();
  await button(page, 'Remove copy').click();
  await expect(page.getByText('Toolbox copies')).toHaveCount(0);
});

test('Mapping tools · narrow import, retry, pagination and cancellation', async ({ page }) => {
  await page.setViewportSize({ width: 480, height: 760 });
  await start(page);
  const input = page.locator('input[type=file][accept=".osu"]');
  const upload = (text: string) =>
    input.setInputFiles({ name: 'Fixture.osu', mimeType: 'text/plain', buffer: Buffer.from(text) });
  await upload('truncated');
  await expect(page.getByText('Invalid synthetic source.')).toBeVisible();
  await upload('\ufeffosu file format v14\r\n');
  await button(page, 'Preview changes').click();
  await expect(button(page, 'Apply all 7 to copy')).toBeEnabled();
  if (process.env.MAPPING_CAPTURE)
    await page.screenshot({ path: process.env.MAPPING_CAPTURE + '/narrow.png', fullPage: true });
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(480);
  await button(page, 'Circle 6').click();
  await button(page, 'Next hit object').click();
  await expect(button(page, 'Circle 7')).toHaveAttribute('aria-pressed', 'true');
  await button(page, 'Discard preview').click();
  await page.evaluate(() => (sessionStorage.delay = 'yes'));
  await button(page, 'Preview changes').click();
  await button(page, 'Cancel').click();
  await expect(page.getByText('Previewing changes cancelled.')).toBeVisible();
  await expect(page.getByLabel('Time offset (ms)')).toBeFocused();
  await expect(button(page, 'Apply all 7 to copy')).toHaveCount(0);
});
test('Mapping tools · mixed v128 objects retain fractional starts and ends', async ({ page }) => {
  await start(page);
  await page.locator('input[type=file][accept=".osu"]').setInputFiles({
    name: 'Mixed.osu',
    mimeType: 'text/plain',
    buffer: Buffer.from('\ufeffosu file format v128\r\n'),
  });
  await expect(button(page, 'Spinner 3')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByText('00:03:009.125', { exact: true })).toBeVisible();
  const offset = page.getByLabel('Time offset (ms)');
  await offset.fill('+101');
  await button(page, 'Preview changes').click();
  await expect(page.getByText(/changes a slider's duration/)).toBeFocused();
  await expect(button(page, 'Apply all 4 to copy')).toHaveCount(0);
  await offset.fill('+12');
  await button(page, 'Preview changes').click();
  const table = page.getByRole('table', { name: 'Hit objects' });
  await expect(table.getByText('00:00:003.1')).toBeVisible();
  await expect(table.getByText('00:01:014.4')).toBeVisible();
  await expect(page.getByText('00:03:021.125', { exact: true })).toBeVisible();
  await button(page, 'Previous hit object').click();
  await expect(button(page, 'Slider 2')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByText('00:01:502.4', { exact: true })).toBeVisible();
  await expect(page.getByText('00:01:514.4', { exact: true })).toBeVisible();
  await button(page, 'Hold 4').click();
  await expect(page.getByText('00:05:912.25', { exact: true })).toBeVisible();
  await button(page, 'Apply all 4 to copy').click();
  await expect(page.getByText('Toolbox copy v3')).toBeVisible();
  await expect(page.getByText('00:05:912.25', { exact: true })).toBeVisible();
  await button(page, 'Backups & restore').click();
  await button(page, 'Inspect v2').click();
  await expect(table.getByText('End 00:05:900.25')).toBeVisible();
  await expect(table.getByText('End 00:05:912.25')).toBeVisible();
  await expect(button(page, 'Hold 4')).toBeFocused();
  await expect(page.getByText('4 start times · 3 end times')).toBeVisible();
});

test('Mapping tools · zoomed keyboard review and named palette', async ({ page }) => {
  await page.setViewportSize({ width: 760, height: 780 });
  await page.addInitScript(() => localStorage.setItem('osu-toolbox.theme.v1', 'nord'));
  await start(page);
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'nord');
  await button(page, 'Try example').press('Enter');
  await expect(button(page, apply)).toBeEnabled();
  await page.evaluate(() => {
    document.body.style.zoom = '150%';
  });
  await button(page, 'Interact with preview').press('Enter');
  await expect(button(page, 'Circle 4')).toHaveAttribute('aria-pressed', 'true');
  await button(page, apply).focus();
  await page.getByRole('link', { name: 'Back to Toolbox' }).click();
  await expect(page.locator('[data-home-app="mapping-tools"]')).toBeVisible();
  await page.goBack();
  await expect(button(page, apply)).toBeFocused();
  await expect(button(page, apply)).toBeInViewport();
  await button(page, 'Undo last shift (−4 ms)').press('Enter');
  await expect(page.getByRole('dialog')).toContainText('discard this preview');
  await page.keyboard.press('Escape');
  await expect(button(page, apply)).toBeEnabled();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(760);
});
