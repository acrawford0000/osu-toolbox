import { invoke, isTauri } from '@tauri-apps/api/core';
import type { Score } from '@osu-toolbox/module-score-explorer/model';

// Browser previews have a sample. Only the native picker grants access to a file.
export const library = isTauri()
  ? {
      open: () => invoke<Score[] | null>('choose_scores'),
      cancel: () => invoke<void>('cancel_scores'),
    }
  : undefined;
