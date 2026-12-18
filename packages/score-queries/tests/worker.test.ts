import assert from 'node:assert/strict';
import { once } from 'node:events';
import { test } from 'node:test';
import { Worker } from 'node:worker_threads';
import {
  defaultFilters,
  emptyRetryList,
  type ScoreMapData,
  type ScoreReply,
  type ScoreRequest,
} from '../src/index.ts';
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

    const atlas = await send({ id: 10, method: 'scoreMap', args: [true] });
    assert.ok('value' in atlas);
    const data = atlas.value as ScoreMapData;
    assert.deepEqual(
      data.ids,
      rows.map((row) => row.id),
    );
    assert.ok(data.x instanceof Float32Array);
    assert.equal('scores' in data, false);
    const matching = await send({
      id: 11,
      method: 'mapMatches',
      args: [{ search: 'Blue Zenith', mode: '', player: '', estimated: false }],
    });
    const attempts = await send({ id: 12, method: 'mapAttempts', args: ['demo-0'] });
    const expected = Uint32Array.from(rows.keys())
      .filter((i) => rows[i]!.mapHash === rows[0]!.mapHash)
      .sort((a, b) => Date.parse(rows[b]!.date) - Date.parse(rows[a]!.date));
    assert.deepEqual(matching, { id: 11, value: expected });
    assert.deepEqual(attempts, { id: 12, value: expected });

    const retry = await send({
      id: 9,
      method: 'retry',
      args: [
        {
          player: 'name:sample player',
          mode: '0',
          sample: true,
          goal: 'pp',
          list: emptyRetryList,
          now: Date.UTC(2026, 11, 14),
          size: 2,
          page: 1,
        },
      ],
    });
    assert.partialDeepStrictEqual(retry, {
      value: {
        page: 1,
        total: 8,
        suggestions: [{ score: { id: 'demo-85' } }, { score: { id: 'demo-92' } }],
      },
    });

    const collection = { id: 'a', revision: 'r1', label: 'Practice', exclude: false };
    const mapHash = '00000000000000000000000000000001';
    const members = new Uint8Array(16);
    members[15] = 1;
    await send({ id: 6, method: 'closed', args: [[{ ...rows[0]!, mapHash }]] });
    const installed = await send(
      {
        id: 7,
        method: 'setCollection',
        args: [members.buffer, collection.id, collection.revision, 1],
      },
      [members.buffer],
    );
    assert.equal(members.byteLength, 0);
    assert.equal('error' in installed, false);
    const filtered = await send({
      id: 8,
      method: 'query',
      args: [{ ...query, page: 0, filters: { ...query.filters, collection } }],
    });
    assert.partialDeepStrictEqual(filtered, { value: { total: 1, ids: ['demo-0'] } });
  },
);
