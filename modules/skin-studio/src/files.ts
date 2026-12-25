import type { Files } from './desktop';
export function validPart(name: string) {
  return (
    name.length > 0 &&
    name.length <= 150 &&
    !/[<>:"/\\|?*\u0000-\u001f]|[. ]$/u.test(name) &&
    !/^(con|prn|aux|nul|com[1-9]|lpt[1-9]|__proto__)(\.|$)/i.test(name)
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
) {
  const selected = Object.entries(source).filter(([k]) =>
    from.endsWith('/') ? k.startsWith(from) : k === from,
  );
  if (!selected.length) throw Error('Select a file or populated folder.');
  const next = { ...files };
  if (op !== 'copy') for (const [k] of selected) delete next[k];
  const existing = new Map(Object.keys(next).map((k) => [k.toLowerCase(), k]));
  let overwritten = 0;
  if (op !== 'delete')
    for (const [k, data] of selected) {
      const dest = to + k.slice(from.length);
      if (dest.length > 240 || !dest.split('/').every(validPart))
        throw Error('Use a shorter, valid file or folder name.');
      const key = dest.toLowerCase();
      const prior = existing.get(key);
      if (prior) {
        if (op === 'rename') throw Error('That name is already in use.');
        delete next[prior];
        overwritten++;
      }
      existing.set(key, dest);
      next[dest] = data;
    }
  for (const key of existing.keys()) {
    const parts = key.split('/');
    parts.pop();
    while (parts.length) {
      if (existing.has(parts.join('/'))) throw Error('A file blocks this folder.');
      parts.pop();
    }
  }
  if (
    Object.keys(next).length > 10000 ||
    Object.values(next).reduce((n, x) => n + x.length, 0) > 512 * 1024 * 1024
  )
    throw Error('Working copy is too large.');
  return { next, overwritten, count: selected.length };
}
