import type { Loaded } from '@osu-toolbox/module-replay-viewer/desktop';
import type { PatternEntry } from '@osu-toolbox/score-queries';
import type { Area } from './aim';
export type Desktop = {
  storage: () => Promise<{ ready: boolean; choices: unknown[] }>;
  snapshot: () => Promise<ArrayBuffer>;
  patterns: (
    analyze: boolean,
    progress: (done: number, total: number) => void,
  ) => Promise<{ items: PatternEntry[]; cancelled: boolean }>;
  cancelPatterns: () => Promise<void>;
  cancelAim: () => Promise<void>;
  pair: (id: string, client: string) => Promise<Loaded>;
  areas: () => Promise<(Area | null)[]>;
};
