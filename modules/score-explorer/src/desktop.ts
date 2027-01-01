import type {
  Score as Play,
  PatternEntry as PatternTag,
  PatternGap,
} from '@osu-toolbox/score-queries';

import type { Source } from '@osu-toolbox/api-bridge/folders';
import type { ReadBeatmapDetails } from '@osu-toolbox/ui';
export type HistoryChoice = { source: number; plays: number; token: string };
export type HistoryStatus = { ready: boolean; choices: HistoryChoice[] };
export type ScanMode = 'incremental' | 'force' | 'resume';
export type Control = 'pause' | 'resume' | 'cancel';
export type ScanReport = {
  completed: number;
  skippedFolders?: number;
  errors: string[];
  cancelled: boolean;
  skipped: boolean;
  newScores: number;
  calculated: number;
  reused: number;
  unchanged: number;
  elapsedMs: number;
};
export type ScanTotals = Pick<
  ScanReport,
  'completed' | 'cancelled' | 'elapsedMs' | 'newScores' | 'unchanged' | 'calculated'
> & { skippedFolders: number; errors: number; finishedAt: number };

export type Progress = {
  lastScan?: ScanTotals | null;
  changed?: boolean;
  peerBusy?: boolean;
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

export type { PatternTag };
export interface PatternTags {
  version: string;
  communityVersion: string;
  items: PatternTag[];
  gaps?: PatternGap[];
  total: number;
  missing: number;
  abstained: number;
  converted?: number;
  reused: number;
  cancelled: boolean;
}

export interface Desktop {
  details: ReadBeatmapDetails;
  patterns?(
    analyze: boolean,
    progress: (processed: number, total: number) => void,
  ): Promise<PatternTags>;
  cancelPatterns?(): Promise<void>;
  sources(): Promise<Source[]>;
  storage(): Promise<HistoryStatus>;
  adopt(token: string): Promise<void>;
  snapshot(): Promise<ArrayBuffer>;
  scan(mode: ScanMode): Promise<ScanReport>;
  importFile?(): Promise<ScanReport | null>;
  control(action: Control | 'discard'): Promise<void>;
  progress(): Promise<Progress>;
  calculator(value: 'lazer'): Promise<void>;
  controlCalculator(action: Control): Promise<void>;
  prioritize(ids: string[]): Promise<void>;
  artwork(id: string): Promise<ArrayBuffer>;
  track(id: string): Promise<ArrayBuffer>;
  replays(ids: string[]): Promise<{ available: string[]; warning: boolean }>;
  check(id: string): Promise<RemoteReplay>;
  scoreLink(id: string, action?: 'copy' | 'open'): Promise<string>;
  exportReplay(id: string, online: boolean): Promise<boolean>;
  csv(csv: string): Promise<boolean>;
}
