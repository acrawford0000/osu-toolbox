export interface Copy {
  id: string;
  source: string;
  installation: string;
  origin: 'history' | 'exports';
  filename: string | null;
}
export interface Recording {
  key: string;
  attempt: {
    title: string;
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
export interface Manager {
  cover?(hash: string): Promise<ArrayBuffer>;
  scan(refresh?: boolean, cursor?: string): Promise<Inventory>;
  cancel(): Promise<void>;
  favorite(key: string, value: boolean, revision: string): Promise<string>;
}
