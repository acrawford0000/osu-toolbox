import { invoke, isTauri } from '@tauri-apps/api/core';
import type { Copy, Mapping, Preview, Snapshot } from '@osu-toolbox/module-mapping-tools/desktop';

const run = <T>(request: Record<string, unknown>) => invoke<T>('mapping_tools', { request });
const head = ({ id, version }: Copy) => ({ id, expected: version });

async function selected(file: File) {
  if (!file.name.toLowerCase().endsWith('.osu') || file.size > 8 << 20)
    throw new Error('Choose a saved .osu file up to 8 MiB.');
  // Keep the BOM as a character so a round trip through IPC preserves the file.
  const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
  const bytes = await file.arrayBuffer();
  try {
    return { name: file.name, text: decoder.decode(bytes) };
  } catch {
    throw new Error('Choose a UTF-8 encoded .osu file.');
  }
}

export const mapping: Mapping | undefined = isTauri()
  ? {
      list: () => run<Copy[]>({ op: 'list' }),
      validate: async (file) => run<void>({ op: 'validate', ...(await selected(file)) }),
      open: async (file) =>
        run<Snapshot>(file ? { op: 'open', ...(await selected(file)) } : { op: 'example' }),
      read: (id, version) => run<Snapshot>({ op: 'read', id, version }),
      preview: (copy, offset) => run<Preview>({ op: 'preview', ...head(copy), offset }),
      apply: (copy, { offset, token }) =>
        run<Snapshot>({ op: 'apply', ...head(copy), offset, token }),
      restore: (copy, version) => run<Snapshot>({ op: 'restore', ...head(copy), version }),
      remove: (copy) => run<void>({ op: 'remove', ...head(copy) }),
      cancel: () => invoke<void>('mapping_cancel'),
    }
  : undefined;
