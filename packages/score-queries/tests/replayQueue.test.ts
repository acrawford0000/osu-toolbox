// Adapted from osu! Score Explorer d4c00c2 (GPL-3.0-only). See THIRD_PARTY_NOTICES.md.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { checkReplayPage } from '../src/replayQueue.ts';
import type { OnlineReplayStatus } from '../src/replayQueue.ts';
const status = (id: string, state: string): OnlineReplayStatus => ({
  id,
  state,
  message: state,
  retryAfter: null,
});
test('one rejected lookup and one mismatch do not skip later scores', async () => {
  const checked: string[] = [],
    results: string[] = [],
    errors: string[] = [];
  await checkReplayPage(
    ['bad', 'mismatch', 'good'],
    async (id) => {
      checked.push(id);
      if (id === 'bad') throw Error('lookup failed');
      return status(id, id === 'mismatch' ? 'mismatch' : 'available');
    },
    () => true,
    (s) => results.push(s.state),
    (id) => errors.push(id),
  );
  assert.deepEqual(checked, ['bad', 'mismatch', 'good']);
  assert.deepEqual(results, ['mismatch', 'available']);
  assert.deepEqual(errors, ['bad']);
});
test('rate limits pause remaining requests', async () => {
  const checked: string[] = [];
  await checkReplayPage(
    ['limited', 'later'],
    async (id) => {
      checked.push(id);
      return status(id, 'rate-limited');
    },
    () => true,
    () => {},
    () => {},
  );
  assert.deepEqual(checked, ['limited']);
});
test('changing pages discards late results and stops old requests', async () => {
  let active = true;
  const checked: string[] = [],
    results: string[] = [];
  await checkReplayPage(
    ['old', 'next'],
    async (id) => {
      checked.push(id);
      active = false;
      return status(id, 'available');
    },
    () => active,
    (s) => results.push(s.id),
    () => {},
  );
  assert.deepEqual(checked, ['old']);
  assert.deepEqual(results, []);
});
