import { expect, test } from '@playwright/test';
import type { Payload } from '../modules/replay-viewer/src/linked.svelte';
import { recording } from './replay-recording';

function preview(): Payload[] {
  const { beatmap, replay } = recording();
  const skin = { name: 'Harbor', colors: ['#66ccff'], images: {}, animations: {}, flat: true };
  const choices = [
    'A · Mira · Standard',
    'B · Ren · Taiko',
    'D · Ivy · Mania',
    'E · Sora · Taiko',
  ].map((label) => ({ id: label[0]!, label, selected: !label.startsWith('A') }));
  return [
    {
      type: 'choices',
      choices: [
        { label: 'Harbor', value: 'main' },
        { label: 'Sunset', value: 'sun' },
        { label: 'Taiko · osu!stable', value: 'one', scope: 'stable' },
        { label: 'Taiko · osu!lazer', value: 'two', scope: 'lazer' },
      ],
    },
    { type: 'selection', source: 'main', busy: false },
    {
      type: 'map',
      map: { ...beatmap, mode: 1, version: 'Oni' },
      replay: {
        ...replay,
        player: 'Ren',
        mode: 1,
        health: { initial: 0, points: [[77360, 0.5, 0]] },
      },
      second: {
        ...replay,
        player: 'Sora',
        mode: 1,
        health: {
          initial: 0,
          points: [
            [77160, 0, 0],
            [77161, 1, 0],
          ],
        },
      },
      background: '',
      issues: [{ time: 77360, kind: 'miss', name: 'Miss 1', detail: 'Note' }],
    },
    { type: 'skin', skin },
    { type: 'skin', skin: { ...skin, name: 'Sunset', colors: ['#ffbb77'] }, second: true },
    { type: 'tracks', first: 'B', second: 'E', own: true, secondSource: 'sun', choices },
    {
      type: 'inputs',
      rows: choices
        .filter((c) => c.selected)
        .map(({ id, label }) => ({
          id,
          label,
          time: id === 'D' ? 77160 : 77360,
          auto: false,
          paired: false,
          items: [{ label: id === 'D' ? 'S' : 'Don L', active: id === 'D', color: undefined }],
        })),
    },
    {
      type: 'tick',
      acceleration: 'auto',
      chartOffset: 120,
      secondOffset: -80,
      flag: '',
      secondFlag: '',
      comparisonView: 'split',
      division: 0.5,
      mods: '',
      time: 77240,
      at: 0,
      rate: 0,
      end: 180000,
      ratio: 16 / 9,
      quality: 1,
      colors: ['#ffd368', '#63e8fc'],
      cursorSize: 1,
      trails: true,
      showHidden: true,
      showFlashlight: true,
      gain: 0,
    },
  ];
}

test('Toolbox · paired preview uses chart offsets and selected remote inputs', async ({ page }) => {
  await page.addInitScript((messages) => {
    const channel = new BroadcastChannel(
      'osu-toolbox.preview.' + location.hash.slice('#preview-'.length),
    );
    const actions: string[] = [],
      headers: string[] = [];
    const fill = CanvasRenderingContext2D.prototype.fillText;
    CanvasRenderingContext2D.prototype.fillText = function (...args) {
      if (args[0].endsWith('% HP')) headers.push(args[0]);
      fill.apply(this, args);
    };
    Object.assign(window, { actions, headers });
    channel.onmessage = ({ data }) => {
      if (data.type === 'hello') messages.forEach((message) => channel.postMessage(message));
      else actions.push(data.type + ' ' + (data.text ?? data.value ?? ''));
    };
  }, preview());
  await page.goto('http://127.0.0.1:4420/#preview-1-00000000-0000-0000-0000-000000000001');
  const button = (name: string) => page.getByRole('button', { name, exact: true });
  const action = (expected: string) =>
    expect.poll(() => page.evaluate(() => Reflect.get(window, 'actions'))).toContain(expected);
  await expect
    .poll(() => page.evaluate(() => Reflect.get(window, 'headers')))
    .toEqual(expect.arrayContaining(['50% HP', '0% HP']));
  await expect(button('S')).toHaveAttribute('aria-pressed', 'true');
  await button('Inputs from (3)').click();
  await page.getByRole('checkbox', { name: /A · Mira/ }).click();
  await action('inputs A,B,D,E');
  await button('None').click();
  await action('inputs ');
  await expect(button('S')).toHaveCount(0);
  await button('All').click();
  await expect(button('Inputs from (4)')).toHaveAttribute('aria-expanded', 'true');
  await button('This window only').click();
  await action('inputs B,E');
  await button('Inputs from (2)').click();
  await expect(button('Skin for B')).toContainText('Harbor');
  await button('Skin for E').click();
  const search = page.getByRole('searchbox', { name: 'Search skins' });
  await search.fill('taiko');
  const client = page.getByLabel('Game client');
  await client.selectOption('lazer');
  await expect(button('Taiko · osu!stable')).toHaveCount(0);
  await expect(button('Taiko · osu!lazer')).toBeVisible();
  await search.press('Escape');
  await expect(button('Skin for E')).toContainText('Sunset');
  await button('Skin for B').click();
  await expect(search).toHaveValue('taiko');
  await expect(client).toHaveValue('lazer');
  await search.press('Enter');
  await action('choose two');
  await button('Skin for E').click();
  await expect(search).toHaveValue('taiko');
  await client.selectOption('');
  await search.fill('harbor');
  await search.press('Enter');
  await action('chooseSecond main');
  await button('Miss 1 · 01:17.240').click();
  await action('seek 77240');
  await button('Swap sides').click();
  await action('swap ');
  await button('Pop out E').click();
  await action('detach ');
  await button('Replace replay B').click();
  await action('search B');
  await button('Align audio · E').click();
  await action('align E');
  await page.getByRole('slider', { name: 'Lane divider' }).press('ArrowRight');
  await action('division 0.51');
});
