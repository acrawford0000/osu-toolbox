import type { CollectionInfo, ReadBeatmapDetails } from '@osu-toolbox/ui';
import type { PlayedComparison } from '@osu-toolbox/score-queries';

export interface MapInfo {
  revision: string;
  title: string;
  titleReading?: string;
  titleRomanized?: string;
  artist: string;
  difficulty: string;
  mapper: string;
  installations: string[];
  hasAudio: boolean;
  hasBackground: boolean;
}
export type SetPage = { installation: string; total: number; items: MapInfo[] };
export type Source = { id: string; kind: string; available: boolean };
export type Scope = { search: string; installation: string; collection: string };
export interface Explorer {
  details: ReadBeatmapDetails;
  sources(): Promise<Source[]>;
  collections(): Promise<CollectionInfo[]>;
  snapshot(): Promise<ArrayBuffer>;
  matches(token: string, query: Scope & { comparisons: PlayedComparison[] }): Promise<ArrayBuffer>;
  rows(token: string, ids: string[]): Promise<MapInfo[]>;
  siblings(token: string, id: string, installation: string, offset: number): Promise<SetPage>;
  cover(id: string): Promise<ArrayBuffer>;
  analyze(progress: (done: number, total: number) => void, difficulty?: boolean): Promise<boolean>;
  refresh(): Promise<{ warnings: number }>;
  progress(): Promise<[string, number, number] | null>;
  cancel(): Promise<void>;
}
