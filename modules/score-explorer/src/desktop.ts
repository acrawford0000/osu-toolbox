import type { Score } from './model';
import type { Score as Play } from '@osu-toolbox/score-queries';

export type SourceChoice = { kind: 'stable' | 'lazer'; customSongs: boolean };
export type Source = SourceChoice & {
  id: string;
  path: string;
  songsPath: string | null;
  available: boolean;
};
export type DetectedSource = Pick<Source, 'id' | 'kind' | 'path'> & { added: boolean };
export type ScanMode = 'incremental' | 'force' | 'resume';
export type Control = 'pause' | 'resume' | 'cancel';
export type ScanReport = {
  completed: number;
  errors: string[];
  cancelled: boolean;
  skipped: boolean;
  newScores: number;
  calculated: number;
  reused: number;
  unchanged: number;
  elapsedMs: number;
};
export type Progress = {
  scan: {
    phase: 'idle' | 'running' | 'paused' | 'cancelling' | 'interrupted';
    folder: number;
    folders: number;
    stage: string;
    processed: number;
    total: number;
    workers: number;
  };
  calculation: {
    running: boolean;
    phase: string;
    processed: number;
    total: number;
    calculated: number;
    unavailable: number;
    workers: number;
    updates: Play[];
  };
};
export type RemoteReplay = {
  state: 'available' | 'unavailable' | 'no-id' | 'mismatch' | 'rate-limited';
  retryAfter: number | null;
};

export interface Desktop {
  open(): Promise<Score[] | null>;
  cancel(): Promise<void>;
  sources(): Promise<Source[]>;
  detect(): Promise<DetectedSource[]>;
  addDetected(id: string): Promise<boolean>;
  add(source: SourceChoice): Promise<boolean>;
  remove(id: string): Promise<void>;
  snapshot(): Promise<ArrayBuffer>;
  scan(mode: ScanMode): Promise<ScanReport>;
  control(action: Control | 'discard'): Promise<void>;
  progress(): Promise<Progress>;
  calculator(value: 'rosu' | 'lazer'): Promise<void>;
  controlCalculator(action: Control): Promise<void>;
  prioritize(ids: string[]): Promise<void>;
  artwork(id: string): Promise<ArrayBuffer>;
  track(id: string): Promise<ArrayBuffer>;
  replays(ids: string[]): Promise<{ available: string[]; warning: boolean }>;
  check(id: string): Promise<RemoteReplay>;
  exportReplay(id: string, online: boolean): Promise<boolean>;
  csv(csv: string): Promise<boolean>;
}
