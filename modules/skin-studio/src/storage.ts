import type { Draft, Reference } from './draft';
import type { Files } from './desktop';
import type { LayoutScene } from './layout';
import { reference } from './draft';

type Snapshot = Draft & { revision: number; modified: number };
export type LayoutPreset = {
  id: string;
  name: string;
  mode: number;
  scene: LayoutScene;
  revision: number;
};
type DraftRecord = {
  head: Snapshot;
  previous?: Snapshot;
  saved?: Snapshot;
  layout?: Pick<LayoutPreset, 'mode' | 'scene'>;
};
export type Summary = Reference & {
  revision: number;
  modified: number;
  backup: boolean;
  saved?: Pick<Snapshot, 'name' | 'revision' | 'modified'>;
};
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
    const all = await read<DraftRecord[]>(tx.objectStore(drafts).getAll());
    return all
      .filter((x) => !x.layout && !x.head.id.startsWith('upload:'))
      .map(({ head, previous, saved }): Summary => ({
        ...reference(head),
        modified: head.modified,
        revision: head.revision,
        backup: !!previous,
        saved: saved && { name: saved.name, revision: saved.revision, modified: saved.modified },
      }))
      .sort((a, b) => b.modified - a.modified);
  });
}
// ':' cannot be part of a native game path. Inactive originals share the
// content-addressed blob store, never the archive or render surface.
const inactive = 'inactive:';
export function workingFiles(d: Draft) {
  if (!d.disabled) return d.files;
  const all = { ...d.files };
  for (const [name, data] of Object.entries(d.disabled)) all[inactive + name] = data;
  return all;
}
async function readFiles(tx: IDBTransaction, index: Files) {
  const entries = await Promise.all(
    Object.entries(index).map(async ([file, key]) => {
      const data: string | undefined = await read(tx.objectStore(assets).get(key));
      if (data === undefined)
        throw Error('A stored file is missing. Try restoring an earlier version.');
      return [file, data] as const;
    }),
  );
  return Object.fromEntries(entries);
}

async function writeFiles(tx: IDBTransaction, files: Files, index: Files, prior?: Files) {
  const blobs = tx.objectStore(assets);
  const added = new Map<string, string>();
  for (const [path, key] of Object.entries(index))
    if (key !== prior?.[path]) added.set(key, files[path]!);
  await Promise.all(
    Array.from(added, async ([key, data]) => {
      if (!(await read(blobs.count(key)))) blobs.add(data, key);
    }),
  );
}

export function load(id: string, backup: boolean | 'saved' = false) {
  return use('readonly', async (tx) => {
    const pair: DraftRecord | undefined = await read(tx.objectStore(drafts).get(id));
    const snapshot = backup === 'saved' ? pair?.saved : backup ? pair?.previous : pair?.head;
    if (!pair || pair.layout || !snapshot) throw Error('That draft is no longer available.');
    const files = await readFiles(tx, snapshot.files);
    const disabled: Files = {};
    for (const path of Object.keys(files))
      if (path.startsWith(inactive)) {
        disabled[path.slice(inactive.length)] = files[path]!;
        delete files[path];
      }
    return {
      draft: {
        ...reference(snapshot),
        wrapper: snapshot.wrapper,
        ...(Object.keys(disabled).length ? { disabled } : {}),
        files,
        ...(snapshot.hudKeys ? { hudKeys: snapshot.hudKeys } : {}),
      } as Draft,
      index: snapshot.files,
      revision: pair.head.revision,
      savedRevision: pair.saved?.revision,
    };
  });
}
// Layout presets, uploads, recovery revisions and explicit saves can share the same bytes.
async function reclaim(tx: IDBTransaction, discarded: Snapshot | undefined, retained?: Snapshot) {
  const candidates = new Set(Object.values(discarded?.files ?? {}));
  for (const key of Object.values(retained?.files ?? {})) candidates.delete(key);
  if (!candidates.size) return;
  const all = await read<DraftRecord[]>(tx.objectStore(drafts).getAll());
  for (const record of all)
    for (const snapshot of [record.head, record.previous, record.saved])
      for (const key of Object.values(snapshot?.files ?? {})) candidates.delete(key);
  for (const key of candidates) tx.objectStore(assets).delete(key);
}

// Pin exactly the working revision reviewed by the user. A competing window can
// change the saved version without touching the recovery revision and vice versa.
export function saveEdits(id: string, revision: number, expectedSave: number | undefined) {
  return use('readwrite', async (tx) => {
    const records = tx.objectStore(drafts);
    const record: DraftRecord | undefined = await read(records.get(id));
    if (
      !record ||
      record.layout ||
      record.head.revision !== revision ||
      record.saved?.revision !== expectedSave
    )
      throw Error('This skin changed in another window. Reopen it before saving edits.');
    const saved = { ...record.head, modified: Date.now() };
    records.put({ ...record, saved }, id);
    await reclaim(tx, record.saved, saved);
  });
}

export function save(d: Draft, index: Files, revision: number, restoringSave?: number) {
  return use('readwrite', async (tx) => {
    const records = tx.objectStore(drafts);
    const previous: DraftRecord | undefined = await read(records.get(d.id));
    if (
      previous?.layout ||
      (previous?.head.revision ?? 0) !== revision ||
      (restoringSave !== undefined && previous?.saved?.revision !== restoringSave)
    )
      throw Error(
        'This draft changed in another window. Duplicate your edits before reopening it.',
      );
    await writeFiles(tx, workingFiles(d), index, previous?.head.files);
    const head = {
      ...d,
      disabled: undefined,
      files: index,
      revision: revision + 1,
      modified: Date.now(),
    };
    records.put({ head, previous: previous?.head, saved: previous?.saved }, d.id);
    await reclaim(tx, previous?.previous, head);
    return head.revision;
  });
}

const layoutPrefix = 'layout:';
async function layoutRecords(tx: IDBTransaction) {
  const range = IDBKeyRange.bound(layoutPrefix, layoutPrefix + '\uffff');
  const records = await read<DraftRecord[]>(tx.objectStore(drafts).getAll(range));
  return records.filter((record) => record.layout);
}

export function listLayouts(): Promise<LayoutPreset[]> {
  return use('readonly', async (tx) =>
    (await layoutRecords(tx))
      .map(({ head, layout }) => ({
        id: head.id,
        name: head.name,
        revision: head.revision,
        ...layout!,
      }))
      .sort((a, b) => a.name.localeCompare(b.name)),
  );
}

function checkLayout(
  record: DraftRecord | undefined,
  preset: LayoutPreset,
): asserts record is DraftRecord {
  if (
    !record?.layout ||
    record.head.id !== preset.id ||
    record.head.revision !== preset.revision ||
    record.head.name !== preset.name ||
    record.layout.scene !== preset.scene ||
    record.layout.mode !== preset.mode
  )
    throw Error('This layout changed in another window. Refresh your saved layouts and try again.');
}

// Duplicate detection, revision checks, asset writes and reclamation share one
// transaction. A deleted layout recreated under the same name gets a fresh ID.
export async function storeLayout(
  name: string,
  mode: number,
  scene: LayoutScene,
  files: Files,
  prior?: LayoutPreset,
): Promise<void> {
  const clean = name.trim().normalize();
  if (!clean || clean.length > 96 || /[\u0000-\u001f\u007f]/u.test(clean))
    throw Error('Choose a layout name of 1–96 printable characters.');
  const scope = scene === 'song-select' || scene === 'results' ? 0 : mode;
  if (!Number.isInteger(scope) || scope < 0 || scope > 3)
    throw Error('Choose a supported game mode.');
  const index = await indexFiles(files);
  const signature = await fingerprint(index);
  await use('readwrite', async (tx) => {
    const existing = (await layoutRecords(tx)).find(
      ({ head, layout }) =>
        layout?.mode === scope &&
        layout.scene === scene &&
        head.name.toLowerCase() === clean.toLowerCase(),
    );
    if (prior) checkLayout(existing, prior);
    else if (existing)
      throw Error('This layout already exists. Confirm overwrite or choose another name.');
    const head: Snapshot = {
      id: existing?.head.id ?? layoutPrefix + crypto.randomUUID(),
      name: clean,
      client: 'lazer',
      wrapper: '',
      signature,
      revision: (existing?.head.revision ?? 0) + 1,
      modified: Date.now(),
      files: index,
    };
    await writeFiles(tx, files, index, existing?.head.files);
    tx.objectStore(drafts).put({ head, layout: { mode: scope, scene } }, head.id);
    await reclaim(tx, existing?.head, head);
  });
}

export function readStoredLayout(preset: LayoutPreset): Promise<Files> {
  return use('readonly', async (tx) => {
    const record: DraftRecord | undefined = await read(tx.objectStore(drafts).get(preset.id));
    checkLayout(record, preset);
    return readFiles(tx, record.head.files);
  });
}

export function removeLayout(preset: LayoutPreset): Promise<void> {
  return use('readwrite', async (tx) => {
    const records = tx.objectStore(drafts);
    const record: DraftRecord | undefined = await read(records.get(preset.id));
    checkLayout(record, preset);
    records.delete(preset.id);
    await reclaim(tx, record.head);
  });
}

export async function upload(files: Files) {
  const index = await indexFiles(files);
  const signature = await fingerprint(index);
  const id = 'upload:' + signature;
  await save(
    { name: 'Toolbox uploads', client: 'stable', wrapper: '', id, signature, files },
    index,
    0,
  ).catch(async (error) => {
    if (!(await uploads()).some((row) => row.id === id)) throw error;
  });
  return id;
}
export function uploads() {
  return use('readonly', async (tx) => {
    const all = await read<DraftRecord[]>(tx.objectStore(drafts).getAll());
    return all
      .filter((x) => x.head.id.startsWith('upload:'))
      .map(({ head }) => ({ id: head.id, names: Object.keys(head.files) }));
  });
}
export function uploaded(id: string, names: string[]) {
  return use('readonly', async (tx) => {
    const pair: DraftRecord | undefined = await read(tx.objectStore(drafts).get(id));
    if (!pair || !id.startsWith('upload:')) throw Error('Missing upload.');
    const rows = await Promise.all(
      names.map(async (name) => {
        const data: string | undefined = await read(
          tx.objectStore(assets).get(pair.head.files[name]!),
        );
        if (!data) throw Error('Missing upload.');
        return [name, data] as const;
      }),
    );
    return Object.fromEntries(rows);
  });
}
