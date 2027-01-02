import type { CollectionInfo } from '@osu-toolbox/ui';
import type { PlayedComparison } from '@osu-toolbox/score-queries';
export type Source = { id: string; kind: string; available: boolean };
export type Version = {
  id: string;
  version: number;
  name: string;
  count: number;
  savedAt: number;
  source: string;
  origin: string;
  collection: string;
  revision: string;
};
export type Copy = { version: Version; hashes: string[] };
export type SourcePage = {
  total: number;
  name: string;
  source: string;
  origin: string;
  hashes: string[];
};
export type Difficulty = {
  revision: string;
  title: string;
  titleReading?: string;
  titleRomanized?: string;
  artist: string;
  mapper: string;
  difficulty: string;
  installations: string[];
  hasAudio: boolean;
  hasBackground: boolean;
  setKey?: string | null;
};
export type IdMatch = {
  beatmapId: number;
  status: 'ready' | 'missingAudio' | 'ambiguous' | 'missing';
  revision: string;
  title: string;
  difficulty: string;
};
export type DownloadEntry = {
  hash: string;
  set: number | null;
  phase:
    | 'waiting'
    | 'lookingUp'
    | 'queued'
    | 'downloading'
    | 'verifying'
    | 'saved'
    | 'installed'
    | 'failed'
    | 'stopped';
  detail: string;
};
export interface Manager {
  sources(): Promise<Source[]>;
  collections(): Promise<CollectionInfo[]>;
  refresh(): Promise<{ warnings: number }>;
  cancel(): Promise<void>;
  progress(): Promise<[string, number, number] | null>;
  cover(id: string): Promise<ArrayBuffer>;
  search(query: {
    comparisons?: PlayedComparison[];
    sort: string;
    descending: boolean;
    search: string;
    offset: number;
    limit: number;
    installation: string;
    collection: string;
    collection_revision?: string;
  }): Promise<{ items: Difficulty[]; total: number; unknown?: number }>;
  list(): Promise<Version[]>;
  history(id: string): Promise<Version[]>;
  read(id: string, version: number): Promise<Copy>;
  page(id: string, revision: string, offset: number): Promise<SourcePage>;
  maps(hashes: string[], source: string): Promise<Difficulty[]>;
  downloadMaps(hashes: string[]): Promise<DownloadEntry[] | null>;
  downloadProgress(): Promise<DownloadEntry[] | null>;
  cancelDownload(): Promise<void>;
  checkIds(source: string, ids: number[]): Promise<IdMatch[]>;
  create(id: string, revision: string, name: string): Promise<Copy>;
  createFromHashes(name: string, hashes: string[]): Promise<Copy>;
  previewOsdb(): Promise<{ name: string; hashes: string[] }[] | null>;
  exportOsdb(id: string, version: number): Promise<string | null>;
  cancelOsdb(): Promise<void>;
  save(id: string, expected: number, name: string, hashes: string[]): Promise<Copy>;
  restore(id: string, expected: number, version: number): Promise<Copy>;
  guard(dirty: boolean): Promise<void>;
}
