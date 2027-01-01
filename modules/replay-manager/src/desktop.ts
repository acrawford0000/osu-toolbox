import type { PlayedValues } from '@osu-toolbox/score-queries';
export interface Copy {
  id: string;
  source: string;
  installation: string;
  origin: 'history' | 'exports';
  filename: string | null;
}
export interface Recording {
  key: string;
  attempt: PlayedValues & {
    title: string;
    titleReading?: string;
    titleRomanized?: string;
    artist: string;
    difficulty: string;
    player: string;
    mode: number;
    date: string;
    modsDisplay: string;
    accuracy: number | null;
    combo: number;
    hash: string;
    filename: string | null;
  };
  copies: Copy[];
  mapAvailable: boolean | null;
  mapInstallation: string | null;
  favorite: boolean;
}
export interface Inventory {
  rows: Recording[];
  partial: boolean;
  indexing: boolean;
  next?: string | null;
  unavailable: boolean;
  unavailableInstallations: string[];
  revision: string;
  favoriteCount: number;
}
export interface RecordingList {
  id: string;
  name: string;
  keys: string[];
}
export interface RecordingLists {
  revision: string;
  lists: RecordingList[];
}
export type ListEdit =
  | { kind: 'create'; name: string; keys: string[] }
  | { kind: 'rename'; id: string; name: string }
  | { kind: 'delete'; id: string }
  | { kind: 'add' | 'remove'; id: string; keys: string[] };
export interface Manager {
  lists(change?: { revision: string; edit: ListEdit }): Promise<RecordingLists>;
  cover?(hash: string): Promise<ArrayBuffer>;
  scan(refresh?: boolean, cursor?: string): Promise<Inventory>;
  cancel(): Promise<void>;
  favorite(key: string, value: boolean, revision: string): Promise<string>;
}
