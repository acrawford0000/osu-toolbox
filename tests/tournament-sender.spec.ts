import { expect, test } from '@playwright/test';
import { playerSender } from '../modules/tournament-client/src/sender';
import { decode } from '../modules/tournament-client/src/spectate';

class Feed {
  static sockets: Feed[] = [];
  onmessage?: (e: { data: string }) => void;
  onclose?: () => void;
  closed = false;
  constructor(readonly url: string) {
    Feed.sockets.push(this);
  }
  send(data: unknown) {
    this.onmessage?.({ data: JSON.stringify(data) });
  }
  close() {
    this.closed = true;
  }
}

const game = { focused: true, paused: false };
const hash = 'a'.repeat(32);
function reading(live: number, mode = 0, checksum = hash) {
  return {
    client: 'stable',
    game,
    state: { number: 2 },
    beatmap: { checksum, time: { live }, path: 'private folder' },
    play: {
      mode: { number: mode },
      score: 12,
      mods: { number: 64, rate: 1.5 },
      pp: { current: 44.1 },
      name: 'private name',
    },
    chat: ['private chat'],
  };
}
const keys = {
  k1: { isPressed: true, count: 1 },
  k2: { isPressed: false },
  m1: { isPressed: false },
  m2: { isPressed: false },
};

test('sharing confirms focus twice, limits fields and ignores late pointer responses', async () => {
  const real = globalThis.WebSocket;
  Object.assign(globalThis, { WebSocket: Feed });
  const sent: string[] = [];
  let reads = 0;
  let complete: ((point: [number, number]) => void) | undefined;
  const sender = playerSender(
    { readyState: 'open', bufferedAmount: 0, send: (message: string) => sent.push(message) },
    async (stable) => {
      expect(stable).toBe(true);
      reads++;
      if (reads === 3)
        return new Promise((resolve) => {
          complete = resolve;
        });
      return [122, 77];
    },
    () => {},
  );
  try {
    expect(Feed.sockets).toHaveLength(0);
    sender.start();
    const [regular, precise] = Feed.sockets;
    expect(Feed.sockets.map((feed) => feed.url)).toEqual([
      'ws://127.0.0.1:24050/websocket/v2',
      'ws://127.0.0.1:24050/websocket/v2/precise',
    ]);
    const press = async () => {
      precise!.send({ keys, other: 'private' });
      await Promise.resolve();
    };
    await press();
    for (const mode of [2, 3]) {
      regular!.send(reading(500, mode));
      await press();
    }
    expect(reads).toBe(0);

    regular!.send(reading(1000));
    await press();
    expect(sent).toEqual([]);
    regular!.send(reading(1100));
    expect(decode(sent[0])).toEqual({
      seq: 1,
      hash,
      mode: 0,
      mods: 64,
      rate: 1.5,
      client: 'stable',
      score: 12,
      pp: 44.1,
      frames: [[1100, 122, 77, 5]],
    });

    await press();
    regular!.send({ ...reading(1200), game: { ...game, focused: false } });
    await press();
    expect(sent.slice(1)).toEqual(['stop']);
    expect(reads).toBe(2);
    regular!.send(reading(1300));
    await press();
    regular!.send({ ...reading(1400), game: { ...game, paused: true } });
    complete?.([300, 160]);
    await new Promise<void>((resolve) => setImmediate(resolve));
    regular!.send(reading(1500));
    await press();
    regular!.send(reading(1600, 0, 'b'.repeat(32)));
    expect(sent).toHaveLength(2);

    regular!.send(reading(1700, 1));
    for (let i = 0; i < 70; i++) await press();
    regular!.send(reading(1800, 1));
    expect(reads).toBe(4);
    const packet = decode(sent[2]);
    expect(packet?.frames).toHaveLength(64);
    expect(packet?.frames.at(-1)).toEqual([1800, 256, 192, 4]);
    expect(packet?.seq).toBe(2);
    sender.stop();
    expect(sent.at(-1)).toBe('stop');
    expect(Feed.sockets.every((socket) => socket.closed)).toBe(true);
    sender.start();
    Feed.sockets[2]!.send(reading(1900, 1));
    Feed.sockets[3]!.send({ keys });
    Feed.sockets[2]!.send(reading(2000, 1));
    expect(decode(sent.at(-1))?.seq).toBe(3);
    await expect.poll(() => sent.at(-1)).toBe('stop');
    Feed.sockets[2]!.send(reading(2100, 1));
    expect(sent.at(-1)).toBe('stop');
    Feed.sockets[3]!.send({ keys });
    Feed.sockets[2]!.send(reading(2200, 1));
    expect(decode(sent.at(-1))?.seq).toBe(4);
    Feed.sockets[3]!.onclose?.();
    expect(sent.at(-1)).toBe('stop');
    expect(Feed.sockets.every((socket) => socket.closed)).toBe(true);
  } finally {
    sender.stop();
    Feed.sockets = [];
    globalThis.WebSocket = real;
  }
});
