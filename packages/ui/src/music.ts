/** A window's library serves bounded results. Raw filesystem paths stay native. */
export type CollectionInfo = {
  id: string;
  name: string;
  source: string;
  count: number;
  revision: string;
};
export type Song = { id: string; title: string; artist: string };
export type SongQuery = {
  search: string;
  collection: string;
  offset: number;
  limit: number;
  seed: number;
};
export type SongPage = { total: number; revision?: string; tracks: Song[] };
export type MusicFolders = { total: number; available: number };
export interface MusicLibrary {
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
