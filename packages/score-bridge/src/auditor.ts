import type { Auditor } from '@osu-toolbox/module-beatmap-auditor/desktop';
import { invoke, isTauri } from '@tauri-apps/api/core';

export const auditor: Auditor | undefined = isTauri()
  ? {
      state: () => invoke('auditor_state'),
      check: (token, scope, target, run) => invoke('auditor_check', { token, scope, target, run }),
      page: (query) => invoke('auditor_page', { query }),
      progress: () => invoke('auditor_progress'),
      cancel: () => invoke('auditor_cancel'),
      refresh: () => invoke('beatmap_refresh'),
      refreshProgress: () => invoke('beatmap_progress'),
      cancelRefresh: () => invoke('beatmap_cancel'),
    }
  : undefined;
