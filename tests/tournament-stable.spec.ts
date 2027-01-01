import { expect, test } from '@playwright/test';
import {
  actions,
  joinCommand,
  parseSettings,
  roomCommand,
} from '../modules/tournament-client/src/stable-commands';

test('stable commands are single, explicit Bancho chat lines', () => {
  expect(joinCommand('81421')).toBe('/join #mp_81421');
  for (const invalid of ['', '0', '1\n/join #mp_2', '12345678901', '10x'])
    expect(joinCommand(invalid)).toBe('');
  for (const action of ['settings', 'listrefs', 'aborttimer', 'lock', 'unlock'])
    expect(roomCommand(action, '')).toBe('!mp ' + action);
  expect(roomCommand('addref', ' Snow Fox ')).toBe('!mp addref Snow_Fox');
  expect(roomCommand('move', '#123', '16')).toBe('!mp move #123 16');
  expect(roomCommand('team', '[Guest] Bear', 'blue')).toBe('!mp team [Guest]_Bear blue');
  expect(roomCommand('invite', 'Mock_User')).toBe('!mp invite Mock_User');
  expect(roomCommand('ready', '')).toBe('!mp settings');
  expect(roomCommand('timer', '90')).toBe('!mp timer 90');
  expect(roomCommand('start', '10')).toBe('!mp start 10');
  for (const action of actions)
    expect(roomCommand(action.value, '123', action.value === 'team' ? 'red' : '1')).toBeTruthy();
  for (const bad of ['!mp close', '#0', 'Test\n!mp close', 'a\u202Eb', 'a\u2028b', 'X'.repeat(41)])
    expect(roomCommand('addref', bad)).toBe('');
  for (const bad of ['-1', '0', '01', '1.5', '1e3', '3601', '5\n!mp settings'])
    expect(roomCommand('start', bad)).toBe('');
  expect(roomCommand('move', 'Guest', '17')).toBe('');
  expect(roomCommand('team', 'Guest', 'red\n!mp close')).toBe('');
  expect(roomCommand('password', 'Test')).toBe('');
});

test('stable map commands use difficulty IDs and reject sets, foreign URLs and extra commands', () => {
  for (const map of [
    '321',
    'https://osu.ppy.sh/b/321',
    'https://osu.ppy.sh/beatmaps/321?m=0',
    'https://osu.ppy.sh/beatmapsets/123#mania/321',
  ])
    expect(roomCommand('map', map, '0')).toBe('!mp map 321 0');
  expect(roomCommand('map', '321')).toBe('!mp map 321');
  for (const map of [
    'https://osu.ppy.sh/beatmapsets/123',
    'https://osu.ppy.sh.invalid/b/321',
    'https://osu.ppy.sh/b/321\n!mp lock',
    '0',
    '123 1',
  ])
    expect(roomCommand('map', map)).toBe('');
  expect(roomCommand('map', '321', '4')).toBe('');
});

const room = '81421';
const reply = [
  '[08:20] BanchoBot: Room name: Winter, History: https://osu.ppy.sh/mp/81421',
  '<BanchoBot> Players: 3',
  'Slot 6  No Map    https://osu.ppy.sh/u/303  Pine [Team Red / Hidden]',
  '08:21 BanchoBot: Slot 1  Ready  https://osu.ppy.sh/u/101   North Star [Host / Team Blue]',
  'Slot 3  Not Ready https://osu.ppy.sh/u/202   [Fox] [Team Blue]',
].join('\r\n');

test('settings preview preserves holes and slot order, discarding room and chat details', () => {
  expect(parseSettings('Guest: private note\n' + reply, room, 3)).toEqual({
    roster: [
      ['North Star', '', '[Fox]'],
      ['', '', 'Pine'],
    ],
    players: [
      { slot: 1, name: 'North Star', status: 'ready' },
      { slot: 3, name: '[Fox]', status: 'not ready' },
      { slot: 6, name: 'Pine', status: 'no map' },
    ],
    verified: true,
    warning: '',
  });
  const mapLine = 'BanchoBot: Beatmap: https://osu.ppy.sh/b/341 Synthetic [Hard]';
  expect(parseSettings(reply + '\n' + mapLine, room, 3)).toMatchObject({ beatmapId: 341 });
  for (const mixed of [
    reply.slice(reply.indexOf('Players:')) + '\n' + mapLine,
    reply + '\n' + mapLine + '\n' + mapLine.replace('341', '123'),
    reply + '\n' + mapLine.replace('osu.ppy.sh', 'example.org'),
  ])
    expect(parseSettings(mixed, room, 3)).not.toHaveProperty('beatmapId');
  const reversed = parseSettings(reply.replace('Team Red', 'Team Blue'), room, 3);
  expect(reversed).toMatchObject({ warning: expect.stringContaining('colours') });
  const partial = parseSettings(reply.slice(reply.indexOf('Players:')), room, 3);
  expect(partial).toMatchObject({ warning: expect.stringContaining('History') });
});

test('reject ambiguous, partial, oversized or wrong-room settings before changing slots', () => {
  for (const invalid of [
    reply.replace('81421', '81422'),
    reply.replace('Players: 3', 'Players: 4'),
    reply.replace('Slot 3', 'Slot 1'),
    reply.replace('Slot 3', 'Slot 0'),
    reply.replace('Slot 3', 'Slot 17'),
    reply.replace('/202', '/303'),
    reply.replace('[Fox]', 'North_Star'),
    reply.replace('osu.ppy.sh/u/101', 'example.org/u/101'),
    reply.replace('Pine', 'Pine\u202E'),
    reply + '\nPlayers: 2',
    reply + '\nSlot 2 broken',
    reply + ' '.repeat(17000),
    'Players: 0',
  ])
    expect(parseSettings(invalid, room, 3)).toHaveProperty('error');
  for (const size of [0, 2, 9, 3.5, Infinity])
    expect(parseSettings(reply, room, size)).toHaveProperty('error');
});

test('head-to-head names retain bracketed suffixes without team flags', () => {
  const result = parseSettings(
    'Players: 2\nSlot 1 Ready https://osu.ppy.sh/u/110 North [Fox]\nSlot 2 Ready https://osu.ppy.sh/u/112 Pine []',
    room,
    1,
  );
  expect(result).toMatchObject({ roster: [['North [Fox]'], ['Pine']] });
});
