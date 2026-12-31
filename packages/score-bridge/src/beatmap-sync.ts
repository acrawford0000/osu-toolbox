import type { BeatmapSync } from '@osu-toolbox/module-beatmap-sync/desktop';
import { invoke, isTauri } from '@tauri-apps/api/core';

export const beatmapSync: BeatmapSync = {
  state: () => (isTauri() ? invoke('sync_state') : Promise.resolve({ token: '', sources: [] })),
  compare: (token, stable, lazer) => invoke('sync_compare', { token, stable, lazer }),
  check: (run, retry) => invoke('sync_check', { run, retry }),
  page: (query) => invoke('sync_page', { query }),
  progress: () => invoke('sync_progress'),
  cancel: () => invoke('sync_cancel'),
  refresh: () => invoke('beatmap_refresh'),
  refreshProgress: () => invoke('beatmap_progress'),
  cancelRefresh: () => invoke('beatmap_cancel'),
};
