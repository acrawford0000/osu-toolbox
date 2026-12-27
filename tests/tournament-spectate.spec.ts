import { expect, test, type Page } from '@playwright/test';
import { decode, Stream } from '../modules/tournament-client/src/spectate';

// These peers run in the same ephemeral GitHub VM. The macOS runner exchanged
// only .local candidates and stalled during ICE. Use local host addresses in
// this spec there, leaving the real data channels and all app settings intact.
if (process.platform === 'darwin' && process.env.GITHUB_ACTIONS === 'true') {
  test.use({ launchOptions: { args: ['--disable-features=WebRtcHideLocalIpsWithMdns'] } });
}

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const hash = 'b'.repeat(32);
test('direct player data validates bounds and drops expired or reordered samples', () => {
  const sample = {
    seq: 1,
    hash,
    client: 'stable',
    score: 100,
    mode: 0,
    mods: 0,
    rate: 1,
    pp: 0,
    frames: [[50, 50, 100, 5]],
  };
  const stream = new Stream();
  stream.receive(JSON.stringify(sample), 100);
  stream.receive(JSON.stringify({ ...sample, score: 200 }), 200);
  expect(stream.score).toBe(100);
  expect(stream.hash).toBe(hash);
  expect(stream.draw(1101)).toBe(false);
  expect(stream.hash).toBeUndefined();
  for (const bad of [
    { hash: '../file' },
    { mode: 2 },
    { rate: 0 },
    { frames: [[1, 5, 400, 0]] },
    { frames: [[1, 2, 3, 16]] },
    {
      frames: [
        [100, 1, 2, 0],
        [10, 2, 1, 1],
      ],
    },
    { frames: Array(65).fill([50, 1, 2, 0]) },
  ])
    expect(decode(JSON.stringify({ ...sample, ...bad }))).toBeNull();
});

function isolate() {
  Object.defineProperty(navigator, 'clipboard', {
    configurable: true,
    value: {
      writeText: async (code: string) => {
        Object.assign(window, { pairCode: code });
      },
    },
  });
  Object.defineProperty(navigator.mediaDevices, 'getDisplayMedia', {
    value: () => {
      throw Error('No capture allowed');
    },
  });
}
async function copy(page: Page, name: string) {
  await button(page, name).click();
  return page.evaluate(() => Reflect.get(window, 'pairCode') as string);
}
async function pair(operator: Page, player: Page) {
  await button(player, 'Share play').click();
  await button(operator, 'Create invite').click();
  await player
    .getByLabel('Operator invite', { exact: true })
    .fill(await copy(operator, 'Copy invite'));
  await button(player, 'Create reply').click();
  await operator.getByLabel('Player reply', { exact: true }).fill(await copy(player, 'Copy reply'));
  await button(operator, 'Connect').click();
  await expect(button(player, 'Start sharing')).toBeEnabled({ timeout: 12000 });
  await button(player, 'Start sharing').click();
}

function fixtureMap() {
  const map = {
    offset: 0,
    stackLeniency: 0.7,
    mode: 0,
    cs: 4,
    ar: 8,
    od: 7,
    artist: 'Signal',
    title: 'Sky Circuit',
    creator: 'Fixture',
    version: 'Flight',
    objects: Array.from({ length: 400 }, (_, i) => ({
      time: i * 300,
      end: i * 300,
      kind: 'circle',
      x: 256 + 155 * Math.cos(i * 2),
      y: 192 + 90 * Math.sin(i * 2),
      ticks: [],
      path: [],
      spans: 1,
      sound: 0,
      combo: i % 5 === 0,
    })),
  };
  const real = Reflect.get(window, '__TAURI_INTERNALS__');
  const invoke = real?.invoke;
  if (!real) Object.assign(window, { __TAURI_INTERNALS__: {} });
  Reflect.get(window, '__TAURI_INTERNALS__').invoke = async (cmd: string, ...args: unknown[]) =>
    cmd === 'viewer_beatmap' ? map : invoke?.(cmd, ...args);
}

async function telemetry(p: Page, score: number) {
  let time = 1200;
  const timers: NodeJS.Timeout[] = [];
  let focused = true;
  await p.routeWebSocket(/127\.0\.0\.1:24050\/websocket\/v2/, (socket) => {
    const precise = socket.url().endsWith('/precise');
    const timer = setInterval(
      () => {
        if (!precise) time += 80;
        socket.send(
          JSON.stringify(
            precise
              ? {
                  keys: {
                    k1: { isPressed: time % 320 === 0 },
                    m1: { isPressed: false },
                    k2: { isPressed: false },
                    m2: { isPressed: false },
                  },
                }
              : {
                  client: 'stable',
                  game: { focused, paused: false },
                  state: { number: 2 },
                  play: {
                    mode: { number: 0 },
                    mods: { number: 0, rate: 1 },
                    score,
                    pp: { current: 142.5 },
                  },
                  beatmap: { checksum: hash, time: { live: time } },
                },
          ),
        );
      },
      precise ? 12 : 80,
    );
    timers.push(timer);
    socket.onClose(() => clearInterval(timer));
  });
  return {
    blur: () => {
      focused = false;
    },
    focus: () => {
      focused = true;
    },
    stop: () => timers.forEach((t) => clearInterval(t)),
  };
}

const standalone = 'http://127.0.0.1:' + (process.env.TOURNAMENT_APP_PORT ?? '4434') + '/';
const toolbox =
  'http://127.0.0.1:' + (process.env.TOURNAMENT_TOOLBOX_PORT ?? '4420') + '/#tournament-client';
for (const url of [standalone, toolbox]) {
  test(
    'direct spectating with two player links and no video capture ' +
      (url === standalone ? 'standalone' : 'Toolbox'),
    async ({ page, browser }) => {
      test.setTimeout(55000);
      const peers = [await browser.newPage(), await browser.newPage()];
      const feeds = await Promise.all(peers.map((p, i) => telemetry(p, i ? 120000 : 159000)));
      try {
        for (const p of [page, ...peers]) {
          p.on('pageerror', (e) => console.error(e.message));
          await p.addInitScript(isolate);
        }
        await page.goto(url);
        await page.getByLabel('Left team', { exact: true }).fill('North');
        await page.getByLabel('Right team', { exact: true }).fill('West');
        await button(page, 'Start match').click();
        await button(page, 'Set up capture').click();
        await page.getByLabel('Source', { exact: true }).selectOption('direct');
        await page.evaluate(fixtureMap);
        for (const [i, p] of peers.entries()) {
          await p.goto(standalone);
          await button(p, 'Open lobby').click();
          await button(p, 'Experimental player links').click();
          await expect(button(p, 'Share play')).toBeVisible();
          await p.evaluate(
            () =>
              Object.assign(window, {
                isTauri: true,
                __TAURI_INTERNALS__: {
                  invoke: async () => [256 + 120 * Math.sin(performance.now() / 250), 192],
                },
              }) && true,
          );
          if (i) await page.getByLabel('Player slot').selectOption({ index: 1 });
          await pair(page, p);
          if (!i) await button(page, 'Load local map').click();
        }
        await expect(page.getByText('2 of 2 ready')).toBeVisible();
        await expect(page.getByText(/North 159,000 · West 120,000 · North \+39,000/)).toBeVisible();
        await button(page, 'Settings').click();
        await button(page, 'Match').click();
        await expect(page.getByText('2 of 2 ready')).toBeVisible();
        const [output] = await Promise.all([
          page.waitForEvent('popup'),
          button(page, 'Open output').click(),
        ]);
        await button(page, 'Show gameplay').click();
        const canvas = output.getByLabel('Live gameplay');
        await expect(canvas).toBeVisible();
        const image = () =>
          canvas.evaluate((c) => (c as HTMLCanvasElement).toDataURL().slice(-180000));
        const first = await image();
        await expect.poll(async () => first !== (await image())).toBe(true);
        feeds[0]!.blur();
        await expect(page.getByText('1 of 2 ready')).toBeVisible();
        await expect(page.getByText(/North \+39,000/)).toHaveCount(0);
        feeds[0]!.focus();
        await expect(page.getByText('2 of 2 ready')).toBeVisible();
        await button(peers[1]!, 'Stop sharing').click();
        await expect(page.getByText('1 of 2 ready')).toBeVisible();
        await button(page, 'Disconnect players').click();
        await expect(button(peers[0]!, 'Start sharing')).toBeDisabled();
        await expect(canvas).toBeHidden();
      } finally {
        feeds.forEach((f) => f.stop());
        await Promise.all(peers.map((p) => p.close()));
      }
    },
  );
}
