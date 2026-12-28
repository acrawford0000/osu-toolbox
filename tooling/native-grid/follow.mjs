// Optional instrumentation for a preview-only Playwright test. The caller must
// verify the fixture paths before launching and set up a four-cell, zero-shift
// preview. Register before the first grid payload.
import { spawn } from 'node:child_process';
import { followPreview } from './transport.js';

export async function attachNative(grid, exe, args, output) {
  const child = spawn(exe, args, {
    stdio: ['pipe', 'pipe', 'inherit'],
    env: { ...process.env, GRID_CONTROL: '1' },
  });
  const done = new Promise((resolve, reject) => {
    child.once('error', reject);
    child.once('close', resolve);
  });
  child.stdout.pipe(output);
  let failure;
  child.stdin.on('error', (e) => {
    failure = e;
  });
  const finish = async () => {
    child.stdin.end();
    const timer = setTimeout(() => child.kill(), 5000);
    try {
      const code = await done;
      if (failure) throw failure;
      if (code !== 0) throw Error('Native clock consumer stopped unexpectedly');
    } finally {
      clearTimeout(timer);
    }
  };
  try {
    await grid.exposeFunction('forwardReplayTime', (seq, time, rate, end) => {
      if (
        [seq, time, rate, end].every(Number.isFinite) &&
        child.stdin.writable &&
        !child.stdin.writableNeedDrain
      )
        child.stdin.write([seq, time, rate, end].join(' ') + '\n');
    });
    await grid.evaluate(
      'window.stopReplayClock=(' + followPreview.toString() + ')(window.forwardReplayTime);void 0',
    );
    return async () => {
      await grid.evaluate(() => window.stopReplayClock?.()).catch(() => {});
      await finish();
    };
  } catch (error) {
    await finish();
    throw error;
  }
}
