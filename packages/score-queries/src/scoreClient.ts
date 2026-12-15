// Adapted from osu! Score Explorer d4c00c2 (GPL-3.0-only). See THIRD_PARTY_NOTICES.md.
import type { ScoreStore, ScoreMethod, ScoreReply } from './scoreStore.ts';

export class ScoreClient {
  private readonly worker: Worker;
  private id = 0;
  private pending = new Map<
    number,
    { resolve: (result: unknown) => void; reject: (error: Error) => void }
  >();
  private failure?: Error;

  constructor(
    worker = new Worker(new URL('./search.worker.ts', import.meta.url), { type: 'module' }),
  ) {
    this.worker = worker;
    this.worker.onmessage = ({ data }: MessageEvent<ScoreReply>) => {
      const task = this.pending.get(data.id);
      if (!task) return;
      this.pending.delete(data.id);
      if ('error' in data) task.reject(new Error(data.error));
      else task.resolve(data.value);
    };
    this.worker.onerror = this.worker.onmessageerror = () => this.close();
  }

  request<K extends ScoreMethod>(
    method: K,
    ...args: Parameters<ScoreStore[K]>
  ): Promise<ReturnType<ScoreStore[K]>> {
    return new Promise((resolve, reject) => {
      if (this.failure) return reject(this.failure);
      const id = ++this.id;
      this.pending.set(id, {
        resolve: (value) => resolve(value as ReturnType<ScoreStore[K]>),
        reject,
      });
      try {
        // The desktop response is detached on this thread immediately.
        // Older IPC fallbacks may deliver an array of bytes instead.
        const input: unknown = args[0];
        if (method === 'load' && Array.isArray(input)) args[0] = new Uint8Array(input).buffer;
        const transfer = args[0] instanceof ArrayBuffer ? [args[0]] : [];
        this.worker.postMessage({ id, method, args }, transfer);
      } catch (reason) {
        this.pending.delete(id);
        reject(reason);
      }
    });
  }

  close() {
    this.worker.terminate();
    this.failure = new Error('The score worker stopped. Reopen Score Explorer to retry.');
    for (const task of this.pending.values()) task.reject(this.failure);
    this.pending.clear();
  }
}
