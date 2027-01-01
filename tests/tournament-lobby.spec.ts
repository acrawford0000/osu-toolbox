import { expect, test, type Page } from '@playwright/test';
import { join } from 'node:path';
import { roomId, lineup, type Referee } from '../modules/tournament-client/src/lobby';

const button = (p: Page, name: string) => p.getByRole('button', { name, exact: true });
const field = (p: Page, name: string) => p.getByLabel(name, { exact: true });
const sample: Referee = {
  roomId: 81421,
  session: 3,
  name: 'Aurora Cup · Semifinal',
  beatmapId: 341,
  locked: false,
  players: [
    { userId: 101, team: 'red', status: 'ready' },
    { userId: 202, team: 'blue', status: 'idle' },
    { userId: 303, team: null, status: 'spectating' },
  ],
};
test('room links reject foreign hosts, wrong clients, extra arguments and oversized IDs', () => {
  expect(roomId('osu://room/19', true)).toBe(19);
  expect(roomId('#mp_19', false)).toBe(19);
  for (const v of [
    '0',
    '-1',
    '19.5',
    '4294967296',
    'https://example.org/mp/19',
    'https://osu.ppy.sh/mp/19?password=abc',
    'osu://room/19',
    'https://osu.ppy.sh/multiplayer/rooms/19',
  ])
    expect(roomId(v, false)).toBe(0);
  expect(roomId('https://osu.ppy.sh/community/matches/52', true)).toBe(0);
  expect(lineup(sample, {})).toEqual([['#101'], ['#202']]);
  expect(
    lineup(
      { ...sample, players: [...sample.players, { userId: 999, team: null, status: 'ready' }] },
      {},
    ),
  ).toBeNull();
});

async function mock(page: Page) {
  await page.evaluate((room) => {
    const calls: { command: string; args: unknown }[] = [];
    Object.assign(window, {
      calls,
      __TAURI_INTERNALS__: {
        invoke: async (command: string, args: unknown) => {
          calls.push({ command, args });
          if (command === 'tournament_players')
            return [
              { id: 101, username: 'North Star' },
              { id: 202, username: 'Pine' },
            ];
          if (command === 'stable_match')
            return {
              name: 'Winter Cup',
              ended: false,
              seats: [
                { name: 'Winter Star', slot: 0 },
                { name: 'Pine', slot: 3 },
              ],
            };
          if (command.startsWith('lazer_referee_')) return room;
        },
      },
    });
  }, sample);
}
function calls(page: Page) {
  return page.evaluate(() => Reflect.get(window, 'calls') as { command: string; args: unknown }[]);
}

const url =
  'http://127.0.0.1:' + (process.env.TOURNAMENT_TOOLBOX_PORT ?? 4420) + '/#tournament-client';
async function start(page: Page) {
  await page.setViewportSize({ width: 1600, height: 1000 });
  await page.goto(url);
  await button(page, 'Lobby').click();
  await expect(field(page, 'Lobby ID or URL')).toBeFocused();
  await mock(page);
}
async function shot(page: Page, name: string) {
  if (process.env.TOURNEY_SHOTS)
    await page.screenshot({
      path: join(process.env.TOURNEY_SHOTS, 'toolbox-' + name + '.png'),
      animations: 'disabled',
    });
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
}
test('toolbox spectator-only setup needs no credentials and rejects a different local room', async ({
  page,
}) => {
  await start(page);
  await page.routeWebSocket('ws://127.0.0.1:24050/websocket/v2', (ws) =>
    ws.send(
      JSON.stringify({
        room: { roomID: 333 },
        tourney: { clients: [{ team: 'left', user: { name: 'Foreign' } }] },
      }),
    ),
  );
  await field(page, 'Lobby ID or URL').fill('81421');
  await button(page, 'Read local tosu').click();
  await expect(page.getByText('tosu is showing another room.')).toBeVisible();
  await expect(page.getByText('Foreign')).toHaveCount(0);
  await field(page, 'Game client').selectOption('lazer');
  await field(page, 'Lobby ID or URL').fill('81421');
  await page.setViewportSize({ width: 390, height: 844 });
  // The media query updates the shell after Chromium reports the new viewport size.
  await expect(button(page, 'Open navigation')).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  await button(page, 'Start without roster').click();
  await expect(field(page, 'Source')).toHaveValue('observer');
  expect(
    (await calls(page)).filter((c) => /referee|stable_match|tournament_players/.test(c.command)),
  ).toHaveLength(0);
});
test('toolbox resolves confirmed lobby media privately and drops stale map results', async ({
  page,
}) => {
  await start(page);
  await page.evaluate(() => {
    const bridge = Reflect.get(window, '__TAURI_INTERNALS__');
    const previous = bridge.invoke;
    const hash = 'f'.repeat(32);
    let id = 341;
    let release: (() => void) | undefined;
    const slow = new Promise<void>((resolve) => {
      release = resolve;
    });
    Reflect.set(window, 'releaseOldMap', release);
    const revisions: number[] = [];
    Reflect.set(window, 'lookups', revisions);
    let plays = 0;
    HTMLMediaElement.prototype.play = async () => {
      Reflect.set(window, 'plays', ++plays);
    };
    bridge.invoke = async (
      command: string,
      args: {
        action?: { type: string; beatmapId: number };
        ids: number[];
        hash: string;
        kind: string;
      },
    ) => {
      if (command === 'score_sources') return [{ id: 'l', kind: 'lazer', available: true }];
      if (command === 'tournament_check') {
        const beatmapId = args.ids[0]!;
        revisions.push(beatmapId);
        if (beatmapId === 341) await slow;
        return [
          {
            beatmapId,
            status: beatmapId === 700 ? 'missing' : 'ready',
            revision: hash,
            title: 'Track ' + beatmapId,
            artist: 'Fixture',
            difficulty: 'Easy',
          },
        ];
      }
      if (command === 'viewer_media') {
        if (args.hash !== hash) throw Error('Unexpected chart revision');
        if (args.kind === 'background') {
          const canvas = document.createElement('canvas');
          const art = canvas.getContext('2d')!;
          art.fillStyle = 'midnightblue';
          art.fillRect(0, 0, canvas.width, canvas.height);
          art.fillStyle = 'gold';
          art.beginPath();
          art.arc(150, 75, 46, 0, 2 * Math.PI);
          art.fill();
          return Uint8Array.from(atob(canvas.toDataURL().split(',')[1]!), (c) => c.charCodeAt(0))
            .buffer;
        }
        // A small silent mono WAV. Playback is intercepted above.
        const buffer = new ArrayBuffer(8044);
        const view = new DataView(buffer);
        const ascii = (at: number, value: string) =>
          [...value].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)));
        ascii(0, 'RIFF');
        ascii(8, 'WAVEfmt ');
        ascii(36, 'data');
        for (const [at, n] of [
          [4, 8036],
          [16, 16],
          [24, 8000],
          [28, 8000],
          [40, 8000],
        ] as const)
          view.setUint32(at, n, true);
        for (const [at, n] of [
          [20, 1],
          [22, 1],
          [32, 1],
          [34, 8],
        ] as const)
          view.setUint16(at, n, true);
        new Uint8Array(buffer, 44).fill(128);
        return buffer;
      }
      const result = await previous(command, args);
      if (command.startsWith('lazer_referee_')) {
        if (args.action?.type === 'beatmap') id = args.action.beatmapId;
        return { ...result, beatmapId: id };
      }
      return result;
    };
  });
  await field(page, 'Game client').selectOption('lazer');
  await field(page, 'Lobby ID or URL').fill('81421');
  await button(page, 'Connect as referee').click();
  await button(page, 'Join as referee').click();
  await expect(page.getByText('Checking installed lobby media…')).toBeVisible();
  await field(page, 'Referee controls').selectOption('beatmap');
  await field(page, 'Beatmap ID').fill('342');
  expect(await page.evaluate(() => Reflect.get(window, 'lookups'))).toEqual([341]);
  await button(page, 'Set beatmap').click();
  await expect(page.getByText('Artwork ready · Audio ready')).toBeVisible();
  await page.evaluate(() => Reflect.get(window, 'releaseOldMap')());
  await expect(page.getByText(/Lobby map · Fixture .*Track 342/)).toBeVisible();
  await button(page, 'Use lineup').click();
  await button(page, 'Open lobby').click();
  await shot(page, 'lobby-media');
  await button(page, 'Use in preview').click();
  await expect(field(page, 'Song and difficulty')).toHaveValue('Fixture – Track 342 [Easy]');
  await expect(button(page, 'Play preview')).toBeEnabled();
  expect(await page.evaluate(() => Reflect.get(window, 'plays'))).toBeUndefined();
  await button(page, 'Play preview').click();
  await expect(button(page, 'Pause preview')).toBeVisible();
  await field(page, 'Beatmap ID').fill('700');
  await button(page, 'Set beatmap').click();
  await expect(page.getByText(/Lobby map missing/)).toBeVisible();
  await expect(button(page, 'Unload audio')).toHaveCount(0);
  await expect(field(page, 'Song and difficulty')).toHaveValue('Fixture – Track 342 [Easy]');
  await expect(button(page, 'Use in preview')).toHaveCount(0);
  await button(page, 'Disconnect referee').click();
  await button(page, 'Disconnect').click();
  await expect(page.getByText(/Lobby map missing/)).toHaveCount(0);
});

test('toolbox drops superseded stable map snapshots when the score feed disconnects', async ({
  page,
}) => {
  await start(page);
  await page.routeWebSocket('ws://127.0.0.1:24050/websocket/v2', (ws) =>
    ws.send(
      JSON.stringify({
        room: { roomID: 81421 },
        beatmap: { checksum: 'b'.repeat(32) },
        tourney: { clients: [] },
      }),
    ),
  );
  await page.evaluate(() => {
    const bridge = Reflect.get(window, '__TAURI_INTERNALS__');
    const previous = bridge.invoke;
    bridge.invoke = async (command: string, args: unknown) => {
      if (command === 'score_sources') return [{ id: 's', kind: 'stable', available: true }];
      if (command === 'tournament_check')
        return [
          {
            beatmapId: 341,
            status: 'ready',
            revision: 'a'.repeat(32),
            title: 'Snapshot',
            artist: 'Fixture',
            difficulty: 'Hard',
          },
        ];
      if (command === 'viewer_media') return new ArrayBuffer(0);
      return previous(command, args);
    };
  });
  await field(page, 'Left team').fill('Blue');
  await field(page, 'Right team').fill('Red');
  await button(page, 'Start match').click();
  await button(page, 'Set up capture').click();
  await field(page, 'Lobby ID or URL').fill('81421');
  await field(page, 'Slots per side').selectOption('1');
  const paste = () =>
    field(page, 'Paste BanchoBot reply').evaluate((node) => {
      const data = new DataTransfer();
      data.setData(
        'text/plain',
        [
          'BanchoBot: Room name: Winter, History: https://osu.ppy.sh/mp/81421',
          'Players: 1',
          'Slot 1 Ready https://osu.ppy.sh/u/110 North',
          'BanchoBot: Beatmap: https://osu.ppy.sh/b/341 Synthetic [Hard]',
        ].join('\n'),
      );
      node.dispatchEvent(
        new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }),
      );
    });
  await paste();
  const old = page.getByText(/Lobby map · Fixture – Snapshot/);
  await expect(old).toBeVisible();
  await field(page, 'Controls').selectOption('Scores');
  await button(page, 'Connect tosu').click();
  await expect(page.getByText(/Lobby map missing/)).toBeVisible();
  await expect(old).toHaveCount(0);
  await button(page, 'Disconnect tosu').click();
  await expect(page.getByText(/Lobby map missing/)).toHaveCount(0);
  await expect(button(page, 'Use in preview')).toHaveCount(0);
  await paste();
  await expect(old).toBeVisible();
});

test('toolbox checks readiness and prepares stable commands only on request', async ({ page }) => {
  await start(page);
  await page.evaluate(() => {
    const lines: string[] = [];
    Reflect.set(window, 'clipboardLines', lines);
    Object.defineProperty(navigator, 'clipboard', {
      value: {
        writeText: async (text: string) => {
          lines.push(text);
        },
      },
    });
  });
  const copied = () => page.evaluate(() => Reflect.get(window, 'clipboardLines'));
  const command = field(page, 'Room command');
  const copy = button(page, 'Copy command');
  await field(page, 'Lobby ID or URL').fill('81421');
  await command.selectOption('ready');
  await expect(page.getByText('!mp settings', { exact: true })).toBeVisible();
  await field(page, 'Slots per side').selectOption('2');
  await field(page, 'Paste BanchoBot reply').evaluate((node) => {
    const clip = new DataTransfer();
    clip.setData(
      'text/plain',
      [
        'Room name: Fixture, History: https://osu.ppy.sh/mp/81421',
        'Players: 2',
        'Slot 1 Ready https://osu.ppy.sh/u/110 North Star',
        'Slot 3 No Map https://osu.ppy.sh/u/101 Pine',
      ].join('\n'),
    );
    node.dispatchEvent(
      new ClipboardEvent('paste', { clipboardData: clip, bubbles: true, cancelable: true }),
    );
  });
  await expect(page.getByText('Last reply · 1 of 2 players ready · 2 empty slots')).toBeVisible();
  await expect(page.getByText('3 Pine (no map)', { exact: false })).toBeVisible();
  await command.selectOption('move');
  await field(page, 'Player from reply').selectOption('1');
  await field(page, 'Destination slot').selectOption('2');
  await expect(page.getByText('!mp move North_Star 2', { exact: true })).toBeVisible();
  await command.selectOption('team');
  await field(page, 'Team colour').selectOption('red');
  await expect(page.getByText('!mp team North_Star red', { exact: true })).toBeVisible();
  await shot(page, 'readiness');
  expect(await copied()).toEqual([]);
  await copy.click();
  await button(page, 'Prepare start').click();
  await expect(command).toBeFocused();
  await expect(page.getByText('!mp start 10', { exact: true })).toBeVisible();
  await command.selectOption('invite');
  await field(page, 'Player username or #ID').fill('Fresh Player');
  await expect(page.getByText('!mp invite Fresh_Player', { exact: true })).toBeVisible();
  await field(page, 'Lobby ID or URL').fill('99999');
  await expect(page.getByText('players ready')).toHaveCount(0);
  await command.selectOption('team');
  await expect(field(page, 'Player from reply')).toHaveCount(0);
  await expect(copy).toBeDisabled();
  expect(await copied()).toEqual(['!mp team North_Star red']);
  expect((await calls(page)).filter((c) => c.command.startsWith('lazer_referee_'))).toHaveLength(0);
});

test('toolbox stable room safely separates past and current players', async ({ page }) => {
  await start(page);
  await field(page, 'Lobby ID or URL').fill('https://osu.ppy.sh/community/matches/81421');
  await expect(page.getByText('/join #mp_81421', { exact: true })).toBeVisible();
  await field(page, 'Room command').selectOption('addref');
  await field(page, 'Referee username or #ID').fill('Aurora');
  await expect(page.getByText('!mp addref Aurora', { exact: true })).toBeVisible();
  await shot(page, 'stable-lobby');
  await field(page, 'Room command').selectOption('timer');
  await button(page, '90s').click();
  const custom = field(page, 'Custom timer (seconds)');
  await expect(custom).toHaveValue('90');
  await custom.fill('3601');
  await expect(button(page, 'Copy command')).toBeDisabled();
  await custom.fill('47');
  await field(page, 'Room command').selectOption('start');
  await expect(field(page, 'Start delay in seconds')).toHaveValue('10');
  await field(page, 'Room command').selectOption('timer');
  await expect(page.getByText('!mp timer 47', { exact: true })).toBeVisible();
  await page.evaluate(() => {
    Object.defineProperty(navigator, 'clipboard', {
      value: {
        writeText: async () => {
          throw Error('Denied by fixture');
        },
      },
    });
  });
  await button(page, 'Copy command').click();
  await expect(page.getByText('Copy manually · !mp timer 47')).toBeVisible();
  expect((await calls(page)).filter((c) => c.command.startsWith('lazer_referee_'))).toHaveLength(0);
  await button(page, 'Look up match history').click();
  await expect(page.getByText(/Last completed game/)).toBeVisible();
  await field(page, 'osu!tourney team size').selectOption('2');
  await expect(page.getByText(/Winter Star/)).toBeVisible();
  await button(page, 'Dismiss').click();
  await field(page, 'Slots per side').selectOption('2');
  const paste = async (room: number) =>
    field(page, 'Paste BanchoBot reply').evaluate((el, id) => {
      const data = new DataTransfer();
      data.setData(
        'text/plain',
        'Room name: Winter, History: https://osu.ppy.sh/mp/' +
          id +
          '\nPlayers: 2\nSlot 1 Ready https://osu.ppy.sh/u/101 North Star [Team Blue]\nSlot 4 Ready https://osu.ppy.sh/u/202 Pine [Team Red]',
      );
      el.dispatchEvent(
        new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }),
      );
    }, room);
  await paste(1);
  await expect(button(page, 'Replace roster')).toHaveCount(0);
  await paste(81421);
  await button(page, 'Replace roster').click();
  await expect(field(page, 'Source')).toHaveValue('observer');
  await expect(field(page, 'Players per side')).toHaveValue('2');
  await field(page, 'Controls').selectOption('Teams');
  await expect(field(page, 'Blue 1 name')).toHaveValue('North Star');
  await expect(field(page, 'Red 1 name')).toHaveValue('');
  await expect(field(page, 'Red 2 name')).toHaveValue('Pine');
});
test('toolbox explicit lazer authorization, timer, roster and disconnect', async ({ page }) => {
  await start(page);
  await field(page, 'Game client').selectOption('lazer');
  await field(page, 'Lobby ID or URL').fill('https://osu.ppy.sh/multiplayer/rooms/81421');
  await button(page, 'Connect as referee').click();
  await expect(page.getByRole('dialog')).toContainText('multiplayer.write_manage');
  expect((await calls(page)).some((c) => c.command === 'lazer_referee_connect')).toBe(false);
  await button(page, 'Join as referee').click();
  await expect(page.getByText(/North Star · red/)).toBeVisible();
  await expect(field(page, 'Lobby ID or URL')).toBeDisabled();
  await button(page, 'Join in lazer').click();
  const custom = field(page, 'Custom timer (seconds)');
  const delay = field(page, 'Start delay in seconds');
  await custom.fill('0');
  await expect(button(page, 'Start timer')).toBeDisabled();
  await expect(button(page, 'Stop timer')).toBeEnabled();
  await expect(button(page, 'Start game')).toBeEnabled();
  await custom.fill('601');
  await expect(button(page, 'Start timer')).toBeDisabled();
  await custom.fill('47');
  await delay.fill('invalid');
  await expect(button(page, 'Start game')).toBeDisabled();
  await button(page, 'Start timer').click();
  await expect(page.getByText(/Timer set for 47 seconds/)).toBeVisible();
  await delay.fill('10');
  await button(page, '60s timer').click();
  await expect(page.getByText(/Timer set for 60 seconds/)).toBeVisible();
  await expect(custom).toHaveValue('47');
  await expect(delay).toHaveValue('10');
  await shot(page, 'lazer-referee');
  await button(page, 'Start game').click();
  await expect(page.getByRole('dialog')).toContainText('Start game in 10 seconds?');
  await page.keyboard.press('Escape');
  await expect(button(page, 'Start game')).toBeFocused();
  const controls = async () =>
    (await calls(page)).filter((c) => c.command === 'lazer_referee_control').map((c) => c.args);
  await expect.poll(controls).toEqual(
    [47, 60].map((seconds) => ({
      roomId: 81421,
      session: 3,
      action: { type: 'timer', seconds },
    })),
  );
  await delay.fill('0');
  await button(page, 'Start game').click();
  await expect(page.getByRole('dialog')).toContainText('Start game immediately?');
  await button(page, 'Start immediately').click();
  await expect.poll(controls).toHaveLength(3);
  expect((await controls())[2]).toEqual({
    roomId: 81421,
    session: 3,
    action: { type: 'start', seconds: 0 },
  });
  await field(page, 'Referee controls').selectOption('users');
  await field(page, 'osu! user ID').fill('987');
  await button(page, 'Add referee').click();
  await button(page, 'Grant access').click();
  await button(page, 'Use lineup').click();
  await field(page, 'Controls').selectOption('Teams');
  await expect(field(page, 'Red 1 name')).toHaveValue('North Star');
  await button(page, 'Open lobby').click();
  await expect
    .poll(async () => (await calls(page)).map((c) => c.command))
    .toContain('lazer_referee_poll');
  await button(page, 'Disconnect referee').click();
  await button(page, 'Disconnect').click();
  await expect(field(page, 'Lobby ID or URL')).toBeEnabled();
  expect(await calls(page)).toEqual(
    expect.arrayContaining([
      { command: 'open_lazer_room', args: { roomId: 81421 } },
      {
        command: 'lazer_referee_control',
        args: { roomId: 81421, session: 3, action: { type: 'timer', seconds: 60 } },
      },
      {
        command: 'lazer_referee_control',
        args: { roomId: 81421, session: 3, action: { type: 'addReferee', userId: 987 } },
      },
      { command: 'lazer_referee_disconnect', args: { roomId: 81421, session: 3 } },
    ]),
  );
});
