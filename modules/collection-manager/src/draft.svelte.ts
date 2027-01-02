import type { Copy, Difficulty, DownloadEntry } from './desktop';
export type Row = { key: number; hash: string; original: number; moved?: boolean };
type Change = { row: Row; from: number; to: number; replacement?: string };
export const sorts = ['artist', 'title', 'difficulty'].map((value) => ({
  value,
  label: value.charAt(0).toUpperCase() + value.slice(1),
}));
export const stamp = (n: number) =>
  new Date(n).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
export const short = (hash: string) => hash.slice(0, 6) + '…' + hash.slice(-4);
export function sourceName(map: Difficulty | undefined, sources: { id: string; kind: string }[]) {
  return sources
    .flatMap((s, i) => (map?.installations.includes(s.id) ? [s.kind + ' ' + (i + 1)] : []))
    .join(', ');
}
// Read-only sources and editable copies share one occurrence projection.
export class EntryList {
  rows = $state.raw<Row[]>([]);
  selected = $state(0);
  current = $derived(this.rows.findIndex((r) => r.key === this.selected));
  maps = $state.raw<Record<string, Difficulty>>({});
  ready = $state(false);
  missingOnly = $state(false);
  missingCount = $derived(this.rows.filter((row) => !this.maps[row.hash]).length);
  query = $state('');
  sort = $state('grouped');
  desc = $state(false);
  collapsed = $state.raw(new Set<string>());
  readonly positions = { main: 0, side: 0 };
  page = $state(0);
  size = $state(20);
  constructor(hashes: string[]) {
    this.rows = hashes.map((hash, i) => ({ key: i + 1, original: i + 1, hash }));
    this.selected = this.rows[0]?.key ?? 0;
  }
  // The projection can hide or regroup occurrences. Only rows is serialized.
  view = $derived.by(() => {
    const terms = this.query.toLowerCase().trim().split(/\s+/);
    const all = this.rows
      .map((row, i) => ({ row, pos: i + 1, map: this.maps[row.hash] }))
      .filter(({ row, map }) => {
        if (this.missingOnly && map) return false;
        if (!terms[0]) return true;
        const text = [
          row.hash,
          map?.artist,
          map?.title,
          map?.titleRomanized,
          map?.titleReading?.replace(/\s+/g, ''),
          map?.difficulty,
          map?.mapper,
          !map ? 'missing' : '',
        ]
          .join(' ')
          .toLowerCase();
        return terms.every((t) => text.includes(t));
      });
    const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });
    const field = this.sort as 'artist' | 'title' | 'difficulty';
    const dir = this.desc ? -1 : 1;
    if (this.sort !== 'order' && this.sort !== 'grouped')
      all.sort((a, b) =>
        !a.map || !b.map
          ? Number(!!b.map) - Number(!!a.map)
          : dir *
            (collator.compare(a.map[field], b.map[field]) ||
              collator.compare(a.map.title, b.map.title) ||
              collator.compare(a.map.difficulty, b.map.difficulty)),
      );
    else if (this.desc) all.reverse();
    const sets = new Map<string, typeof all>();
    for (const item of all) {
      const key = item.map?.setKey;
      if (key) {
        const group = sets.get(key) ?? [];
        group.push(item);
        sets.set(key, group);
      }
    }
    for (const [key, group] of sets)
      if (new Set(group.map((x) => x.row.hash)).size < 2) sets.delete(key);
    const visible: typeof all = [];
    for (const item of all) {
      const key = item.map?.setKey;
      const group = key && sets.get(key);
      if (!group) visible.push(item);
      else if (this.collapsed.has(key)) {
        if (item === group[0]) visible.push(item);
      } else if (this.sort !== 'grouped') visible.push(item);
      else if (item === group[0]) for (const entry of group) visible.push(entry);
    }
    return { visible, sets, hidden: all.length - visible.length };
  });
  toggle(key: string) {
    const keys = new Set(this.collapsed);
    if (keys.has(key)) keys.delete(key);
    else {
      keys.add(key);
      const group = this.view.sets.get(key);
      if (group?.some((x) => x.row.key === this.selected)) this.selected = group[0]!.row.key;
    }
    this.collapsed = keys;
    this.clampPage();
  }
  clampPage() {
    this.page = Math.min(
      this.page,
      Math.max(0, Math.ceil(this.view.visible.length / this.size) - 1),
    );
  }
}

export class Draft extends EntryList {
  readonly saved: Copy;
  downloads = $state.raw<Record<string, DownloadEntry>>({});
  retryAfter = $state('');
  unresolved = $derived.by(() => {
    if (!this.ready || !this.missingOnly) return [];
    return [...new Set(this.rows.filter((row) => !this.maps[row.hash]).map((row) => row.hash))];
  });
  private next = 1;
  private edits = $state.raw<Change[]>([]);
  dirty = $derived(this.edits.length > 0);
  get revisions() {
    // Include removed and replaced occurrences that Undo can still restore.
    return this.rows.map((r) => r.hash).concat(this.edits.map((e) => e.row.hash));
  }
  constructor(copy: Copy) {
    super(copy.hashes);
    this.saved = copy;
    this.next = this.rows.length + 1;
  }
  get version() {
    return this.saved.version;
  }
  changes = $derived.by(() => {
    const retained = new Set<number>();
    const changes: {
      key: number;
      label: string;
      detail: string;
      kind: 'added' | 'removed' | 'moved' | 'missing' | 'replaced';
    }[] = [];
    const seen = new Map<string, number>();
    this.rows.forEach((r, i) => {
      const label = this.maps[r.hash]?.title || short(r.hash);
      const n = (seen.get(r.hash) ?? 0) + 1;
      seen.set(r.hash, n);
      retained.add(r.original);
      if (!r.original)
        changes.push({ key: r.key, label, kind: 'added', detail: 'Added at ' + (i + 1) });
      else if (this.saved.hashes[r.original - 1] !== r.hash)
        changes.push({
          key: r.key,
          label,
          kind: 'replaced',
          detail:
            'Replaced ' +
            short(this.saved.hashes[r.original - 1]!) +
            ' at position ' +
            (i + 1) +
            ' · ' +
            (this.maps[r.hash]?.difficulty ?? short(r.hash)),
        });
      else if (r.moved && r.original !== i + 1)
        changes.push({
          key: r.key,
          label,
          kind: 'moved',
          detail: 'Moved ' + r.original + ' → ' + (i + 1) + (n > 1 ? ' · Occurrence ' + n : ''),
        });
      if (!this.maps[r.hash] && this.ready)
        changes.push({
          key: -r.key,
          label: 'Missing difficulty kept',
          kind: 'missing',
          detail:
            short(r.hash) +
            (r.original === i + 1
              ? ' · Position ' + r.original
              : ' · ' + (r.original || 'New') + ' → ' + (i + 1)),
        });
    });
    this.saved.hashes.forEach((h, i) => {
      if (!retained.has(i + 1))
        changes.push({
          key: i + 1,
          label: this.maps[h]?.title || short(h),
          kind: 'removed',
          detail: 'Removed from ' + (i + 1),
        });
    });
    return changes.sort((a, b) => Number(a.kind === 'missing') - Number(b.kind === 'missing'));
  });
  private apply(change: Change, undo = false) {
    const { row, from, to } = change;
    const rows = this.rows.slice();
    if (from >= 0) rows.splice(from, 1);
    if (to >= 0)
      rows.splice(
        to,
        0,
        undo
          ? row
          : change.replacement
            ? { ...row, hash: change.replacement }
            : { ...row, moved: from >= 0 },
      );
    this.rows = rows;
    this.selected = (rows[to] ?? rows[Math.min(from, rows.length - 1)])?.key ?? 0;
    this.edits = undo ? this.edits.slice(0, -1) : [...this.edits, change];
    if (change.replacement || (!row.original && (from < 0 || to < 0))) {
      const index = this.view.visible.findIndex((x) => x.row.key === row.key);
      if (index >= 0) this.page = Math.floor(index / this.size);
      else {
        this.clampPage();
        this.selected = this.view.visible[this.page * this.size]?.row.key ?? 0;
      }
      return;
    }
    this.missingOnly = false;
    this.collapsed = new Set();
    this.query = '';
    this.page = Math.max(
      0,
      Math.floor(this.view.visible.findIndex((x) => x.row.key === this.selected) / this.size),
    );
  }
  move(to: number) {
    const row = this.rows[this.current];
    if (row && Number.isInteger(to) && to >= -1 && to < this.rows.length && to !== this.current)
      this.apply({ row, from: this.current, to });
  }
  replace(row: Row, replacement: string) {
    if (
      this.rows[this.current] !== row ||
      !this.ready ||
      this.maps[row.hash] ||
      !this.maps[replacement]
    )
      throw Error('Entry changed. Return to the copy and select it again.');
    this.apply({ row, from: this.current, to: this.current, replacement });
  }
  add(hash: string) {
    this.apply({ row: { hash, key: this.next++, original: 0 }, from: -1, to: this.rows.length });
  }
  undo() {
    const last = this.edits.at(-1);
    if (last) this.apply({ ...last, from: last.to, to: last.from }, true);
  }
}
