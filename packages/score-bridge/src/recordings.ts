import { invoke, isTauri } from '@tauri-apps/api/core';
import type { Manager } from '@osu-toolbox/module-replay-manager/desktop';
import type { Loaded } from '@osu-toolbox/module-replay-viewer/desktop';

export const replayManager: Manager = {
  lists: (change) =>
    isTauri() || change
      ? invoke('replay_manager_lists', change ?? { revision: null, edit: null })
      : Promise.resolve({ revision: '0', lists: [] }),
  scan: (refresh = false, cursor) =>
    isTauri()
      ? invoke('replay_manager_inventory', { refresh, cursor: cursor ?? null })
      : Promise.resolve({
          rows: [],
          partial: false,
          unavailable: false,
          unavailableInstallations: [],
          indexing: false,
          favoriteCount: 0,
          revision: '0',
        }),
  cancel: () => (isTauri() ? invoke('replay_manager_cancel') : Promise.resolve()),
  favorite: (key, value, revision) => invoke('replay_manager_favorite', { key, value, revision }),
  async cover(hash) {
    const data = await invoke<ArrayBuffer | number[]>('viewer_media', { hash, kind: 'background' });
    return data instanceof ArrayBuffer ? data : Uint8Array.from(data).buffer;
  },
};

export function selectedRecording(key: string, copy: string) {
  return { recording: () => invoke<Loaded>('replay_manager_open', { key, copy }) };
}
