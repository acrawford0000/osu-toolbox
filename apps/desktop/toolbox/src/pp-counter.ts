import { invoke, isTauri } from '@tauri-apps/api/core';
import type {
  Host,
  Output,
  Operation,
  Snapshot,
  LibraryState,
} from '@osu-toolbox/module-pp-counter/host';

let popup: Window | null = null;
let selected: Output | null = null;
function demo(action: Operation) {
  if (action.kind === 'show') {
    const child = window.open('#pp-output-' + action.id, '_blank', 'popup,width=360,height=160');
    if (!child) throw Error('Allow pop-ups for this Toolbox preview and try again.');
    popup?.close();
    popup = child;
    selected = { id: action.id, pinned: false };
  }
  if (!popup || popup.closed) return null;
  switch (action.kind) {
    case 'move':
      popup.focus();
      break;
    case 'step':
      popup.moveBy(action.x * 10, action.y * 10);
      break;
    case 'close':
      popup.close();
      return null;
    case 'reset':
      popup.moveTo(80, 80);
      break;
  }
  return selected;
}
const external = {
  releases: 'https://github.com/tosuapp/tosu/releases/latest',
  tosuGallery: 'https://github.com/tosuapp/counters/tree/master/counters',
  streamGallery: 'https://github.com/Piotrekol/StreamCompanion-overlays/tree/master/overlays',
  jkps: 'https://github.com/Tonetfal/JKPS/releases/latest',
  themes: 'https://github.com/Tonetfal/JKPS/blob/main/Wiki/Themes.md',
};
export const ppHost: Host = {
  native: isTauri(),
  catalog: (action) => invoke('counter_catalog', { action }),
  library: (provider, action, id) =>
    invoke<LibraryState | null>('pp_library', { provider, action, id }),
  preview: (provider, id) => invoke<string>('pp_preview', { provider, id }),
  ready: () => invoke<boolean>('pp_ready'),
  status: () => invoke<Snapshot>('pp_status'),
  latest: () => invoke<string>('pp_latest'),
  open: async (link) => {
    if (isTauri()) return invoke('pp_open', { link });
    if (link !== 'dashboard') window.open(external[link], '_blank', 'noopener,noreferrer');
  },
  action: (action) => invoke('pp_companion_action', { action }),
  output: async (action) =>
    isTauri() ? invoke<Output | null>('pp_window', { action }) : demo(action),
  gesture: (gesture) => invoke('pp_gesture', { gesture }),
};
