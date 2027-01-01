import type { Files } from './desktop';
import { artworkSize, checkFiles, decodedSize } from './artwork-pixels';

// Window state only. A freshly activated working copy starts at its own root.
export function folderView() {
  return {
    paths: ['', ''],
    pages: [0, 0],
    empty: [] as string[],
    size: 'thumb',
    returnToPicker: false,
  };
}

// Undo and Redo restore working files. A restored file wins over a
// temporary folder of the same name, including all its descendants.
export function reconcileFolders(view: ReturnType<typeof folderView>, files: Files) {
  if (!view.empty.length && !view.paths[0]) return;
  const names = Object.keys(files);
  const occupied = new Set(names.map((name) => name.toLowerCase()));
  const available = view.empty.filter((path) => {
    for (let slash = path.indexOf('/'); slash >= 0; slash = path.indexOf('/', slash + 1))
      if (occupied.has(path.slice(0, slash).toLowerCase())) return false;
    return true;
  });
  if (available.length !== view.empty.length) view.empty = available;
  let path = view.paths[0] ?? '';
  while (
    path &&
    !available.some((key) => key.startsWith(path)) &&
    !names.some((key) => key.startsWith(path))
  )
    path = path.slice(0, path.slice(0, -1).lastIndexOf('/') + 1);
  if (path !== view.paths[0]) {
    view.paths[0] = path;
    view.pages[0] = 0;
  }
}

export function fileDetails(path: string, data: string | undefined, image: boolean) {
  if (data === undefined) return path;
  const bytes = decodedSize(data).toLocaleString() + ' bytes';
  if (!image) return path + ' · ' + bytes;
  try {
    const { width, height } = artworkSize(path, data);
    return path + ' · ' + width + ' × ' + height + ' px · ' + bytes;
  } catch {
    return path + ' · Dimensions unavailable · ' + bytes;
  }
}

export function validPart(name: string) {
  return (
    name.length > 0 &&
    name.length <= 150 &&
    !/[<>:"/\\|?*\u0000-\u001f\u007f]|[. ]$/u.test(name) &&
    !/^(con|prn|aux|nul|com[1-9¹²³]|lpt[1-9¹²³]|__proto__)(\.|$)/i.test(name)
  );
}
export function entries(files: Files, path: string, empty: string[] = []) {
  return [
    ...new Set(
      [...Object.keys(files), ...empty]
        .filter((k) => k.startsWith(path) && k !== path)
        .map((k) => {
          const relative = k.slice(path.length);
          const end = relative.indexOf('/');
          return end < 0 ? relative : relative.slice(0, end + 1);
        }),
    ),
  ].sort(
    (a, b) =>
      Number(b.endsWith('/')) - Number(a.endsWith('/')) ||
      a.localeCompare(b, undefined, { numeric: true }),
  );
}
export function proposal(
  files: Files,
  source: Files,
  from: string,
  to: string,
  op: 'copy' | 'delete' | 'rename',
  empty: string[] = [],
) {
  const selected = Object.entries(source).filter(([k]) =>
    from.endsWith('/') ? k.startsWith(from) : k === from,
  );
  const folder = from.endsWith('/');
  const affected = (path: string) => folder && op !== 'copy' && path.startsWith(from);
  if (!selected.length && !empty.some(affected)) throw Error('Choose an existing file or folder.');
  if (op !== 'delete') {
    const path = folder ? to.slice(0, -1) : to;
    if (folder !== to.endsWith('/') || path.length > 240 || !path.split('/').every(validPart))
      throw Error('Use a shorter, valid file or folder name.');
    if (
      op === 'rename' &&
      folder &&
      to.toLowerCase() !== from.toLowerCase() &&
      [...Object.keys(files), ...empty].some((key) =>
        key.toLowerCase().startsWith(to.toLowerCase()),
      )
    )
      throw Error('That folder name is already in use.');
  }
  const folders = empty.flatMap((path) => {
    if (!affected(path)) return [path];
    if (op === 'delete') return [];
    const moved = to + path.slice(from.length);
    if (moved.length > 241) throw Error('Use a shorter folder name.');
    return [moved];
  });
  const next = { ...files };
  if (op !== 'copy') for (const [k] of selected) delete next[k];
  const existing = new Map(Object.keys(next).map((k) => [k.toLowerCase(), k]));
  const incoming = new Set<string>();
  let overwritten = 0;
  if (op !== 'delete')
    for (const [k, data] of selected) {
      const dest = to + k.slice(from.length);
      if (dest.length > 240 || !dest.split('/').every(validPart))
        throw Error('Use a shorter, valid file or folder name.');
      const key = dest.toLowerCase();
      if (incoming.has(key)) throw Error('Two source files have the same destination.');
      incoming.add(key);
      const prior = existing.get(key);
      if (prior) {
        if (op === 'rename') throw Error('That name is already in use.');
        delete next[prior];
        overwritten++;
      }
      existing.set(key, dest);
      next[dest] = data;
    }
  if (op !== 'delete') {
    const directories = new Map<string, string>();
    for (const path of [...Object.keys(next), ...folders]) {
      for (let slash = path.indexOf('/'); slash >= 0; slash = path.indexOf('/', slash + 1)) {
        const prefix = path.slice(0, slash);
        const key = prefix.toLowerCase();
        if (existing.has(key)) throw Error('A file blocks this folder.');
        const prior = directories.get(key);
        if (prior && prior !== prefix)
          throw Error('Match the capitalization of folder ' + prior + '.');
        directories.set(key, prefix);
      }
    }
  }
  if (op === 'copy') checkFiles(next);
  return { next, folders, overwritten, count: selected.length };
}
