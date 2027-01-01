/** A window's library serves bounded results. Raw filesystem paths stay native. */
export type CollectionInfo = {
  id: string;
  name: string;
  source: string;
  client: 'stable' | 'lazer';
  count: number;
  revision: string;
};
export type Song = {
  id: string;
  title: string;
  titleReading?: string;
  titleRomanized?: string | null;
  artist: string;
};
export type SongQuery = {
  search: string;
  collection: string;
  offset: number;
  limit: number;
  seed: number;
};
export type SongPage = { total: number; revision?: string; tracks: Song[] };
export type MusicFolders = { total: number; available: number };
export type CopyHead = { id: string; version: number; count: number; name: string; source: string };
type Snapshot = { version: CopyHead; hashes: string[] };
export interface CopyLibrary {
  list(): Promise<CopyHead[]>;
  read(id: string, version: number): Promise<Snapshot>;
  maps(
    hashes: string[],
    source: string,
  ): Promise<(Pick<Song, 'title' | 'titleReading' | 'titleRomanized'> & { difficulty: string })[]>;
  create(name: string, hashes: string[]): Promise<Snapshot>;
  save(id: string, expected: number, name: string, hashes: string[]): Promise<Snapshot>;
}

export function copyKey(head: CopyHead) {
  return 'copy:' + head.id + ':' + head.version;
}

export function copyPin(key: string) {
  const parts = /^copy:([0-9a-f]{32}):([1-9]\d{0,4})$/.exec(key);
  return parts ? { id: parts[1]!, version: parts[2]! } : undefined;
}

export function copyOptions(heads: CopyHead[]) {
  return heads.map((head) => ({
    value: copyKey(head),
    label:
      head.name +
      ' · v' +
      head.version +
      ' · ' +
      head.count.toLocaleString() +
      (head.count === 1 ? ' entry · ' : ' entries · ') +
      head.id.slice(0, 6),
  }));
}

export interface MusicLibrary {
  copies?: CopyLibrary;
  demo?: boolean;
  /** Shared installations, independent of this app's music index. */
  folders?(): Promise<MusicFolders>;
  collections(): Promise<CollectionInfo[]>;
  /** Sorted, unique, packed 16-byte revision keys, only for the requested collection. */
  members(id: string, revision: string): Promise<ArrayBuffer>;
  songs(query: SongQuery): Promise<SongPage>;
  track(id: string): Promise<ArrayBuffer>;
  refreshCollections?(): Promise<{ warnings: number }>;
  refresh(): Promise<{ warnings: number }>;
  add(kind: 'stable' | 'lazer', customSongs: boolean): Promise<boolean>;
}

/** Stable disambiguation for same-name collections across installations. */
export function collectionChoices(items: CollectionInfo[]): (CollectionInfo & { label: string })[] {
  const seen: Record<string, number> = Object.create(null);
  return items.map((item) => {
    const text = (item.name.trim() || 'Untitled') + ' · ' + item.source;
    const occurrence = 1 + (seen[text] ?? 0);
    seen[text] = occurrence;
    return { ...item, label: occurrence === 1 ? text : text + ' (' + occurrence + ')' };
  });
}
