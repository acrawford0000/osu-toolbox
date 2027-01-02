export type Selection = {
  id: string;
  title: string;
  installation: string;
  client: 'stable' | 'lazer';
};
export type Level = 'Problem' | 'Warning' | 'Minor' | 'Info' | 'Error';
export type Issue = {
  file?: string | null;
  check: string;
  map: number | null;
  level: Level;
  time: number | null;
  message: string;
  evidence: string[][];
};
export type Hit = [
  start: number,
  end: number,
  x: number,
  y: number,
  kind: number,
  sound: number,
  spans: number,
  length: number,
];
export type HitDetail =
  [path: string, sample: string, edgeSounds: string, edgeBanks: string] | null;
export type Point = [
  offset: number,
  beat: number,
  red: boolean,
  meter: number,
  bank: number,
  index: number,
  volume: number,
  effects: number,
];
export type Difficulty = {
  records?: { hits: Hit[]; details?: HitDetail[]; points: Point[] };
  stars?: number | null;
  file: string;
  name: string;
  creator: string;
  mode: number;
  cs: number;
  ar: number;
  hp: number;
  od: number;
  tier: number;
  inferred: number;
  objects: number;
  timing: number;
  duration: number;
  revision: string;
  incomplete: boolean;
};
export type Spectrum =
  | { status: 'limited' | 'unavailable' | 'tooShort' }
  | {
      status: 'measured';
      rate: number;
      frames: number;
      window: number;
      peak: number | null;
      bands: [low: number, high: number, percent: number][];
    };
export type Report = {
  artist: string;
  title: string;
  maps: Difficulty[];
  references_complete?: boolean;
  files: {
    name: string;
    size: number;
    available: boolean;
    detail?: string | null;
    references?: { maps: number[]; shared: boolean };
    spectrum?: Spectrum;
    video?: {
      video_tracks: number;
      audio_tracks: number;
      tracks: {
        dimensions: [number, number] | null;
        duration_ms: number | null;
        sample_entry: string | null;
      }[];
    };
  }[];
  issues: Issue[];
  states: [string, number | null, string | null][];
  warnings: string[];
};
export type Result = { run: number; selection: Selection; report: Report; artwork: string | null };
export type Request =
  | { kind: 'folder' }
  | { kind: 'recheck'; run: number }
  | { kind: 'set'; installation: string; id: string };
export type Preview = {
  title: string;
  titleOriginal?: string;
  titleReading?: string;
  artist: string;
  mapper: string;
  hasArtwork: boolean;
};
export type Page = {
  total: number;
  items: Selection[];
  previews: Record<string, Preview>;
};
export type Verifier = {
  sources: () => Promise<
    {
      id: string;
      kind: 'stable' | 'lazer';
      path: string;
      songsPath?: string | null;
      available: boolean;
    }[]
  >;
  add: (kind: 'stable' | 'lazer', customSongs: boolean) => Promise<boolean>;
  search: (installation: string, query: string, offset: number) => Promise<Page>;
  artwork: (installation: string, id: string) => Promise<ArrayBuffer>;
  check: (request: Request, overrides: Record<string, number>) => Promise<Result | null>;
  cancel: () => Promise<void>;
  jump: (run: number, issue: number) => Promise<void>;
  criterion: (id: string) => Promise<void>;
};
