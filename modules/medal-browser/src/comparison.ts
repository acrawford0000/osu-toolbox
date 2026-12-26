import type { Medal, Progress } from './types';

// The shared cache is indexed by name. Retain only IDs across in-session renames.
export function awardHistory() {
  const accounts = new Map<
    number,
    { updated: number; ids: Set<number>; added: Set<number> | null }
  >();
  return (snapshot: Progress, refresh: boolean) => {
    const previous = accounts.get(snapshot.id);
    const ids = new Set(snapshot.awards.map((a) => a.id));
    if (previous && !refresh) {
      if (snapshot.updated < previous.updated) return null;
      if (
        snapshot.updated === previous.updated &&
        ids.size === previous.ids.size &&
        [...ids].every((id) => previous.ids.has(id))
      )
        return previous.added;
    }
    // A renamed account may have no cache for the bridge's completeness check.
    // Never forget awards seen under another name and reannounce them on recovery.
    if (previous && [...previous.ids].some((id) => !ids.has(id))) return null;
    const added =
      refresh && previous ? new Set([...ids].filter((id) => !previous.ids.has(id))) : null;
    accounts.set(snapshot.id, { updated: snapshot.updated, ids, added });
    return added;
  };
}

export function byEarnedDate(rows: Medal[], progress: Progress | null, order: string) {
  if (!progress || !order) return rows;
  const dates = new Map(progress.awards.map((a) => [a.id, Date.parse(a.earned)]));
  return rows.sort((a, b) => {
    const left = dates.get(a.id);
    const right = dates.get(b.id);
    if (left === undefined) return right === undefined ? 0 : 1;
    if (right === undefined) return -1;
    return order === 'newest' ? right - left : left - right;
  });
}
