import { execFileSync } from 'node:child_process';
import test from 'node:test';
import assert from 'node:assert/strict';
import offline from '../modules/chart/src/metrics.json' with { type: 'json' };

test('the offline chart selector follows the Rust metric catalogue', () => {
  const native = execFileSync(
    'cargo',
    ['run', '--locked', '--quiet', '-p', 'chart-engine', '--example', 'chart_metadata'],
    { encoding: 'utf8' },
  );
  assert.deepEqual(offline, JSON.parse(native));
});
