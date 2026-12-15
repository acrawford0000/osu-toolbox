import assert from 'node:assert/strict';
import { once } from 'node:events';
import { test } from 'node:test';
import { Worker } from 'node:worker_threads';
import { defaultFilters, type ScoreReply, type ScoreRequest } from '../src/index.ts';
import { demoScores } from '../src/demo.ts';

test(
  'a real worker pages transferred data and keeps the prior history on failure',
  { timeout: 10000 },
  async (t) => {
    const worker = new Worker(new URL('./worker-entry.ts', import.meta.url));
    t.after(async () => {
      await worker.terminate();
    });
    async function send(message: ScoreRequest, transfer: ArrayBuffer[] = []) {
      const pending = once(worker, 'message');
      worker.postMessage(message, transfer);
      const [reply] = (await pending) as [ScoreReply];
      assert.equal(reply.id, message.id);
      return reply;
    }

    const rows = demoScores();
    const encode = (value: string) => new TextEncoder().encode(value).buffer;
    const input = encode(JSON.stringify({ scores: rows }));
    const loaded = await send({ id: 1, method: 'load', args: [input] }, [input]);
    assert.equal(input.byteLength, 0);
    assert.partialDeepStrictEqual(loaded, { value: { library: {}, summary: { count: 96 } } });
    const query = {
      requestId: 7,
      filters: { ...defaultFilters, sort: 'date' },
      page: 1,
      size: 2,
      metric: 'pp',
      bucket: 'month',
      unique: false,
      progression: false,
    } as const;
    const page = await send({ id: 2, method: 'query', args: [query] });
    assert.partialDeepStrictEqual(page, {
      value: { requestId: 7, total: 96, ids: ['demo-93', 'demo-92'] },
    });

    for (const invalid of ['private-marker', JSON.stringify({ scores: [rows[0], rows[0]] })]) {
      const bytes = encode(invalid);
      const failure = await send({ id: 3, method: 'load', args: [bytes] }, [bytes]);
      assert.ok('error' in failure);
      assert.doesNotMatch(failure.error, /private-marker/);
    }
    const unknown = await send({ id: 4, method: 'replace', args: [[]] } as unknown as ScoreRequest);
    assert.ok('error' in unknown);
    const lookup = await send({ id: 5, method: 'lookup', args: [['demo-0']] });
    assert.deepEqual(lookup, { id: 5, value: [rows[0]] });
  },
);
