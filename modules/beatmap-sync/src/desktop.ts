export type Direction = 'both' | 'toLazer' | 'toStable';
export type Finding =
  'match' | 'mixed' | 'duplicate' | 'conflict' | 'unknown' | 'toLazer' | 'toStable';
export type Side = { revision: string; copies: number };
export interface Difficulty {
  name: string;
  id: number | null;
  stable: Side | null;
  lazer: Side | null;
  finding: Finding;
}
export interface Entry {
  key: string;
  title: string;
  titleReading?: string;
  titleRomanized?: string;
  artist: string;
  mapper: string;
  finding: Finding;
  stable: number;
  lazer: number;
  difficulties: Difficulty[];
  files: number | null;
  bytes: number | null;
  failed: boolean;
}
export interface Source {
  id: string;
  name: string;
  kind: 'stable' | 'lazer';
  status: 'ready' | 'unavailable' | 'unindexed' | 'overlap' | 'partial';
}
export interface Inventory {
  token: string;
  sources: Source[];
}
export interface Leg {
  sets: number;
  files: number | null;
  bytes: number | null;
  failed: number;
}
export interface Summary {
  run: number;
  token: string;
  stable: string;
  lazer: string;
  time: number;
  sets: number;
  matched: number;
  held: number;
  toLazer: Leg;
  toStable: Leg;
  checked: boolean;
}
export interface Query {
  run: number;
  direction: Direction;
  finding: Finding | 'all' | 'differences' | 'failed';
  search: string;
  offset: number;
  limit: number;
}
export interface Page {
  items: Entry[];
  total: number;
}
export interface BeatmapSync {
  state(): Promise<Inventory>;
  compare(token: string, stable: string, lazer: string): Promise<Summary>;
  check(run: number, retry: boolean): Promise<Summary>;
  page(query: Query): Promise<Page>;
  progress(): Promise<[number, number]>;
  cancel(): Promise<void>;
  refresh(): Promise<{ warnings: number }>;
  refreshProgress(): Promise<[string, number, number] | null>;
  cancelRefresh(): Promise<void>;
}
