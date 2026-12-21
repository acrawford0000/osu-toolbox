import type { Draft, Reference } from './draft';
import type { Files } from './desktop';
import { reference } from './draft';

type Snapshot = Draft & { revision: number; modified: number };
type RecordPair = { head: Snapshot; previous?: Snapshot };
export type Summary = Reference & { revision: number; modified: number; backup: boolean };
const drafts = 'drafts',
  assets = 'assets';
function connect() {
  return new Promise<IDBDatabase>((resolve, reject) => {
    const req = indexedDB.open('toolbox-skin-studio', 1);
    req.onupgradeneeded = () => {
      req.result.createObjectStore(drafts);
      req.result.createObjectStore(assets);
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}
async function use<T>(
  mode: IDBTransactionMode,
  task: (tx: IDBTransaction) => Promise<T>,
): Promise<T> {
  const db = await connect();
  try {
    const tx = db.transaction([drafts, assets], mode, { durability: 'strict' });
    const done = new Promise<void>((resolve, reject) => {
      tx.oncomplete = () => resolve();
      tx.onabort = () => reject(tx.error ?? Error('Draft write interrupted.'));
    });
    try {
      const value = await task(tx);
      await done;
      return value;
    } catch (error) {
      try {
        tx.abort();
      } catch {
        /* Already finished. */
      }
      await done.catch(() => {});
      throw error;
    }
  } finally {
    db.close();
  }
}
function read<T>(request: IDBRequest<T>) {
  return new Promise<T>((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}
async function hash(text: string) {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
  return Array.from(new Uint8Array(digest), (v) => v.toString(16).padStart(2, '0')).join('');
}
export async function indexFiles(files: Files, prior?: { files: Files; index: Files }) {
  const index: Files = Object.create(null);
  for (const [name, content] of Object.entries(files))
    index[name] =
      prior && prior.files[name] === content && prior.index[name]
        ? prior.index[name]!
        : await hash(content);
  return index;
}
export function fingerprint(index: Files) {
  return hash(
    JSON.stringify(
      Object.keys(index)
        .sort()
        .map((k) => [k, index[k]]),
    ),
  );
}
export function list() {
  return use('readonly', async (tx) => {
    const all = await read<RecordPair[]>(tx.objectStore(drafts).getAll());
    return all
      .map(({ head, previous }): Summary => ({
        ...reference(head),
        modified: head.modified,
        revision: head.revision,
        backup: !!previous,
      }))
      .sort((a, b) => b.modified - a.modified);
  });
}
export function load(id: string, backup = false) {
  return use('readonly', async (tx) => {
    const pair: RecordPair | undefined = await read(tx.objectStore(drafts).get(id));
    const snapshot = backup ? pair?.previous : pair?.head;
    if (!pair || !snapshot) throw Error('That draft is no longer available.');
    const files = Object.fromEntries(
      await Promise.all(
        Object.entries(snapshot.files).map(async ([file, key]) => {
          const data: string | undefined = await read(tx.objectStore(assets).get(key));
          if (data === undefined)
            throw Error('A working file is missing. Try restoring the previous revision.');
          return [file, data] as const;
        }),
      ),
    );
    return {
      draft: {
        ...reference(snapshot),
        wrapper: snapshot.wrapper,
        files,
        ...(snapshot.hudKeys ? { hudKeys: snapshot.hudKeys } : {}),
      } as Draft,
      index: snapshot.files,
      revision: pair.head.revision,
    };
  });
}
// Write only changed blobs. Keep one complete prior manifest and reclaim orphaned blobs
// inside this same transaction, including when another draft shares the original bytes.
export function save(d: Draft, index: Files, revision: number) {
  return use('readwrite', async (tx) => {
    const records = tx.objectStore(drafts),
      blobs = tx.objectStore(assets);
    const previous: RecordPair | undefined = await read(records.get(d.id));
    if ((previous?.head.revision ?? 0) !== revision)
      throw Error(
        'This draft changed in another window. Duplicate your edits before reopening it.',
      );
    const added = new Map<string, string>();
    for (const [path, key] of Object.entries(index))
      if (key !== previous?.head.files[path]) added.set(key, d.files[path]!);
    await Promise.all(
      Array.from(added, async ([key, data]) => {
        if (!(await read(blobs.count(key)))) blobs.add(data, key);
      }),
    );
    const head = { ...d, files: index, revision: revision + 1, modified: Date.now() };
    records.put({ head, previous: previous?.head }, d.id);
    const candidates = new Set(Object.values(previous?.previous?.files ?? {}));
    for (const key of Object.values(index)) candidates.delete(key);
    if (candidates.size) {
      const all = await read<RecordPair[]>(records.getAll());
      for (const pair of all)
        for (const snapshot of [pair.head, pair.previous])
          for (const key of Object.values(snapshot?.files ?? {})) candidates.delete(key);
      for (const key of candidates) blobs.delete(key);
    }
    return head.revision;
  });
}
