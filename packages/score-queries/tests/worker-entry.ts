// Bridge a real Node worker thread to the browser worker's two messaging operations.
import { parentPort } from 'node:worker_threads';
import type { ScoreReply, ScoreRequest } from '../src/index.ts';

if (!parentPort) throw new Error('Expected a worker thread.');
const port = parentPort;
const scope = {
  postMessage: (reply: ScoreReply) => port.postMessage(reply),
  onmessage: (_event: { data: ScoreRequest }) => {},
};
Object.assign(globalThis, { self: scope });
await import('../src/search.worker.ts');
port.on('message', (data: ScoreRequest) => scope.onmessage({ data }));
