import test from 'node:test';
import assert from 'node:assert/strict';
import { followPreview } from './transport.js';

test('clock sink receives only supported visible grid ticks and detaches', () => {
  let channel;
  globalThis.location = { hash: '#preview-1-test' };
  globalThis.document = { hidden: false };
  globalThis.BroadcastChannel = class {
    constructor(name) {
      assert.equal(name, 'osu-toolbox.preview.1-test');
      channel = this;
    }
    close() {
      this.closed = true;
    }
  };
  const calls = [];
  const stop = followPreview((...args) => calls.push(args));
  const clock = { time: 230662, rate: 0, end: 240271, at: Date.now() };
  const send = (data) => channel.onmessage({ data });
  const setup = { cells: Array.from({ length: 4 }, () => ({ shift: 0 })) };
  send({ type: 'grid', clock });
  send({ type: 'grid', clock, setup });
  document.hidden = true;
  send({ type: 'grid', clock });
  document.hidden = false;
  send({ type: 'grid', clock: { ...clock, rate: Infinity } });
  setup.cells[0].shift = 200;
  send({ type: 'grid', clock, setup });
  send({ type: 'grid', clock });
  assert.deepEqual(calls, [[1, 230662, 0, 240271]]);
  stop();
  assert.equal(channel.closed, true);
});
