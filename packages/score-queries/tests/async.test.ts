// Adapted from osu! Score Explorer d4c00c2 (GPL-3.0-only). See THIRD_PARTY_NOTICES.md.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { withTimeout } from '../src/async.ts';

test('a stalled lookup stops waiting at the deadline', async () => {
  await assert.rejects(
    withTimeout(new Promise(() => {}), 5, 'Audio unavailable'),
    /Audio unavailable/,
  );
});
test('lookups settle before the deadline and preserve failures', async () => {
  assert.equal(await withTimeout(Promise.resolve(null), 8000, 'timeout'), null);
  await assert.rejects(
    withTimeout(Promise.reject(new Error('missing')), 8000, 'timeout'),
    /missing/,
  );
});
