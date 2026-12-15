import type { Desktop } from '@osu-toolbox/module-chart/desktop';
import { invoke, isTauri } from '@tauri-apps/api/core';

// One full-resolution comparison per change. Cursor movement never calls the host.
export const chart: Desktop | undefined = isTauri()
  ? {
      players: () => invoke('chart_players'),
      add: (name, mode, update) => invoke('chart_add', { name, mode, update }),
      mode: (key, mode) => invoke('chart_mode', { key, mode }),
      retry: (key) => invoke('chart_retry', { key }),
      update: (key) => invoke('chart_update', { key }),
      remove: (key) => invoke('chart_remove', { key }),
      visible: (key, visible) => invoke('chart_visible', { key, visible }),
      clear: () => invoke('chart_clear'),
      comparison: (metric) => invoke('chart_comparison', { metric }),
    }
  : undefined;
