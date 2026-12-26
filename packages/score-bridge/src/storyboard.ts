import { invoke, isTauri } from '@tauri-apps/api/core';

// The native command determines the format. No filesystem paths or archive names cross IPC.
export const saveStoryboard = isTauri()
  ? (bytes: Uint8Array) => invoke<boolean>('storyboard_save', bytes)
  : undefined;
