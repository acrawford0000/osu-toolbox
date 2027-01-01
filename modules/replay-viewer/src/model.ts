import type { NameLink, PlayedComparison, ModSelection } from '@osu-toolbox/score-queries';
export type Frame = [time: number, x: number, y: number, keys: number];
export type Replay = {
  /** Rolling player input, without a complete judgement history. */
  live?: boolean;
  simulated?: number[];
  health?: import('./health').HealthCurve;
  stars?: number;
  estimates?: [time: number, pp: number][];
  rankedStatus?: string;
  auto?: boolean;
  hash: string;
  player: string;
  playerId?: number;
  playerIdInferred?: boolean;
  mode: number;
  mods: number;
  rate: number;
  accuracy: number | null;
  misses: number;
  hits?: { misses: number; n50: number; n100: number; n300: number; nKatu: number; nGeki: number };
  combo: number;
  score: number;
  date: string;
  version: number;
  frames: Frame[];
  catchOffsets?: number[];
  inputOffsets?: number[];
  lifeGraph?: [time: number, health: number][];
  lazer?: {
    pp?: number | null;
    passed?: boolean;
    client_version?: string;
    mods?: { acronym: string; settings?: Record<string, unknown> }[];
  } | null;
};
export type SampleSettings = { bank?: number; additionBank?: number; volume?: number };
export type HitObject = {
  time: number;
  end: number;
  x: number;
  y: number;
  kind: 'circle' | 'slider' | 'spinner' | 'hold';
  ticks: number[];
  path: [number, number][];
  spans: number;
  sound: number;
  samples?: SampleSettings & { edges?: (SampleSettings & { node: number; sound: number })[] };
  combo: boolean;
};
export type Beatmap = {
  beatmapSetId?: number;
  offset: number;
  stackLeniency: number;
  timing?: {
    time: number;
    beatLength: number;
    velocity: number;
    bank?: number;
    volume?: number;
    meter?: number;
    tempoStart?: number;
    omitFirstBarLine?: boolean;
    kiai?: boolean;
  }[];
  title: string;
  artist: string;
  version: string;
  creator: string;
  source?: string;
  mode: number;
  cs: number;
  ar: number;
  od: number;
  hp?: number;
  breaks?: [number, number][];
  legacyStars?: number;
  sliderTickRate?: number;
  format?: number;
  sliderMultiplier?: number;
  objects: HitObject[];
};
export type OverlayArt = 'cursor' | 'catcher';
export type Skin = {
  rendererFiles?: SkinFiles;
  overlayArt?: OverlayArt;
  client?: 'stable' | 'lazer';
  proposed?: string;
  sceneFiles?: SkinFiles;
  installed?: InstalledSkin;
  name: string;
  colors: string[];
  images: Record<string, HTMLImageElement>;
  sounds: Record<string, AudioBuffer>;
  flat: boolean;
  legacy?: import('./skin-layout.ts').LegacySkin;
  lazer?: import('./skin-layout.ts').LazerSkin;
  density?: Record<string, number>;
  animations?: Record<string, HTMLImageElement[]>;
  warnings?: string[];
};
export type ComparisonView = 'overlay' | 'split';
export type AnalysisCursor = {
  id: string;
  color: string;
  offset: number;
  flipX: boolean;
  flipY: boolean;
  frames: Frame[];
};
export type PaintView = {
  analysisCursor?: boolean;
  analysisPlayers?: AnalysisCursor[];
  secondSkin?: Skin;
  distinctCursors?: boolean;
  genericCatchers?: boolean;
  tintMisses?: boolean;
  tintPatterns?: boolean;
  patternColor?: string;
  stack?: { id: string; replay: Replay; map: Beatmap; shift: number; skin?: Skin; color: string }[];
  labels?: [string, string];
  maniaSpeed?: number;
  secondManiaSpeed?: number;
  secondOffset?: number;
  secondMap?: Beatmap | null;
  comparisonView?: ComparisonView;
  division?: number;
  previewHud?: boolean;
  replay: Replay;
  second: Replay | null;
  map: Beatmap;
  time: number;
  skin: Skin;
  colors: [string, string];
  trails: boolean;
  flyingNotes?: boolean;
  showHidden: boolean;
  showFlashlight: boolean;
  cursorSize: number;
};
export function frameIndex(frames: Frame[], time: number): number {
  let lo = 0,
    hi = frames.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (frames[mid]![0] <= time) lo = mid + 1;
    else hi = mid;
  }
  return lo - 1;
}
// K1 and M1 are one logical action, as are K2 and M2.
export function standardActions(mask: number) {
  return (mask & 5 ? 1 : 0) | (mask & 10 ? 2 : 0);
}

export function sample(replay: Pick<Replay, 'frames' | 'mode'>, time: number): Frame | null {
  const frames = replay.frames;
  const i = frameIndex(frames, time);
  if (i < 0 || time > frames[frames.length - 1]![0]) return null;
  const [t, x, y, k] = frames[i]!;
  const next = frames[i + 1];
  if (!next || time === t || replay.mode === 3 || replay.mode === 1) return frames[i]!;
  const p = (time - t) / (next[0] - t);
  return [time, x + (next[1] - x) * p, y + (next[2] - y) * p, k];
}
export type Attempt = {
  titleReading?: string;
  titleRomanized?: string;
  source: 'stable' | 'lazer';
  filename: string | null;
  id: string;
  hash: string;
  mode: number;
  player: string;
  date: string;
  title: string;
  artist: string;
  mapper?: string;
  difficulty: string;
  mods: number;
  rate?: number | null;
  modsDisplay: string;
  difficultyAdjust?: Record<string, number>;
  accuracy: number | null;
  pp: number | null;
  stars: number | null;
  rawScore: number;
  combo: number;
  n300: number;
  n100: number;
  n50: number;
  nGeki: number;
  nKatu: number;
  misses: number;
};
export type Loaded = { replay: Replay; beatmap: Beatmap | null };
export type SkinFiles = Record<string, string>;
export type InstalledSkin = {
  id: string;
  name: string;
  source: 'stable' | 'lazer';
  author?: string;
};
export type DropOffer =
  | { token: number; kind: 'replay' | 'skin' | 'folder'; name: string }
  | { token: number; kind: 'assets'; names: string[] }
  | { kind: 'unsupported' };
export type ReplaySort = 'date' | 'pp' | 'misses' | 'accuracy' | 'combo' | 'score' | 'stars';
export type ReplayOrder = { by: ReplaySort; ascending: boolean };
export type Search = {
  comparisons?: PlayedComparison[];
  mods?: ModSelection;
  nameLinks?: NameLink[];
  order?: ReplayOrder;
  player?: string | null;
  mapset?: string;
  refresh?: boolean;
  collection?: [id: string, revision: string];
  query: string;
  origin: string | null;
  kind: string | null;
  mode: number | null;
  hash: string | null;
  offset: number;
};
export type SearchPage = {
  maps?: MapChoice[];
  mapNext?: number | null;
  players?: string[];
  selectedPlayer?: string;
  total?: number;
  unknown?: number;
  rows: Attempt[];
  next: number | null;
  unavailable: boolean;
  indexing?: boolean;
  revision?: number | string;
};
export type MapChoice = {
  titleReading?: string;
  titleRomanized?: string;
  revision: string;
  mode: number | null;
  title: string;
  artist: string;
  mapper: string;
  difficulty: string;
  installations: string[];
};
export type FlagTarget = 'preview' | { account: number } | { recording: string };
export type FlagAction = 'read' | 'refresh' | { set: string | null } | { link: number | null };
export type FlagRecord = { cached: string | null; manual: string | null; linked?: number | null };
export type Viewer = {
  healthCurve?: (input: import('./health').HealthInput) => Promise<import('./health').HealthCurve>;
  scoreCurve?: (input: import('./performance').ScoreInput) => Promise<number[]>;
  enterFullscreen?: () => Promise<() => Promise<void>>;
  difficulty?: (request: import('./performance').DifficultyRequest) => Promise<number[]>;
  performance?: (request: import('./performance').PerformanceRequest) => Promise<number[]>;
  rankedStatus?: (hash: string) => Promise<string | null>;
  details?: import('@osu-toolbox/ui').ReadBeatmapDetails;
  cardDetails?: (
    revisions: string[],
  ) => Promise<(import('@osu-toolbox/ui').BeatmapDetails | null)[]>;
  playerFlag?: (target: FlagTarget, action: FlagAction) => Promise<FlagRecord>;
  closePopout?: (id: string, session: string) => Promise<void>;
  popout?: (id: string, session: string) => Promise<void>;
  maps: (
    filters: Search & { limit?: number },
  ) => Promise<{ items: MapChoice[]; total: number; unknown?: number }>;
  beatmap: (hash: string) => Promise<Beatmap>;
  collections: () => Promise<import('@osu-toolbox/ui').CollectionInfo[]>;
  refreshMaps: () => Promise<{ warnings: number }>;
  online: (link?: string, scoreId?: string) => Promise<Loaded>;
  cancel: () => Promise<void>;
  drop: (token: number) => Promise<Loaded | null>;
  listen: (callback: (offer: DropOffer) => void) => Promise<() => void>;
  dropActive: (active: boolean) => Promise<void>;
  discard: (token: number) => Promise<void>;
  skinDrop: (token: number) => Promise<SkinFiles>;
  installed: () => Promise<{ skins: InstalledSkin[]; unavailable: number }>;
  installedSkin: (id: string, art?: 'cursor' | 'catcher') => Promise<SkinFiles>;
  search: (search: Search) => Promise<SearchPage>;
  skin: (folder: boolean) => Promise<SkinFiles | null>;
  open: (scoreId?: string, client?: Attempt['source']) => Promise<Loaded | null>;
  locate: (hash: string, mode: number, mods?: number) => Promise<Beatmap | null>;
  media: (hash: string, kind: 'audio' | 'background') => Promise<ArrayBuffer>;
  sameAudio: (first: string, second: string) => Promise<boolean>;
  waveform: (
    hash: string,
    duration: number,
    offset: number,
    alignment?: boolean,
  ) => Promise<number[]>;
  attempts: (hash?: string) => Promise<Attempt[]>;
};
