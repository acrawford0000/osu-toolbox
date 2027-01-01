// Called by score-engine's disposable stable and lazer catalog test with the pinned Node runtime.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { checkList } from '../modules/collection-manager/src/ids.ts';

const catalogs = JSON.parse(readFileSync(process.argv[2], 'utf8'));
for (const [index, batches] of catalogs.entries()) {
  const source = ['stable', 'lazer'][index];
  const revision = batches[1][0].revision;
  const other = catalogs[1 - index][1][0].revision;
  const text = [
    ...Array.from({ length: 65 }, (_, i) => i + 91),
    '123 ' + other,
    '123 ' + revision,
  ].join('\n');
  for (const stopAfter of [1, 2, 3, 0]) {
    let calls = 0;
    const api = {
      async checkIds(grant, ids) {
        const batch = batches[calls++];
        assert.equal(grant, source);
        assert.deepEqual(
          ids,
          batch.map((row) => row.beatmapId),
        );
        return batch;
      },
    };
    const checked = await checkList(api, source, text, () => !stopAfter || calls < stopAfter);
    assert.equal(calls, stopAfter || 3);
    if (stopAfter) {
      assert.equal(checked, undefined);
      continue;
    }
    assert.equal(checked.length, 67);
    assert.equal(checked.filter((row) => !row.hash).length, 64);
    assert.equal(checked[32].hash, revision);
    assert.equal(checked[65].hash, other);
    assert.equal(checked[65].matched, false);
    assert.equal(checked[66].matched, true);
  }
}
