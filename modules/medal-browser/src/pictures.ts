import { invoke } from '@tauri-apps/api/core';
import type { Medal } from './types';

export type Pictures = Record<number, { name: string; src: string; saved: boolean } | undefined>;

// Never send search terms, player names, or the earned/remaining selection to the artwork worker.
// Cache hits do not wait for the network, including when the first picture is missing.
export async function fillPictures(medals: Medal[], pictures: Pictures, signal: AbortSignal) {
  const missing: Medal[] = [];
  const pending: Promise<void>[] = [];
  let attempts = 0;
  let failures = 0;
  let misses = 0;
  let network = 0;
  async function read(medal: Medal, download: boolean) {
    const image = await invoke<Pictures[number]>('medal_picture', { id: medal.id, download });
    if (
      !image?.src.startsWith('data:image/png;base64,') ||
      !medal.picture ||
      image.name !== medal.picture ||
      signal.aborted
    )
      return false;
    pictures[medal.id] = image;
    return true;
  }
  async function fetchNext() {
    network++;
    try {
      while (!signal.aborted && failures < 3 && attempts < 400) {
        const next = missing.shift();
        if (!next) return;
        attempts++;
        try {
          // An isolated missing PNG is not a transport outage. Continue to later IDs.
          if (!(await read(next, true))) misses++;
          failures = 0;
        } catch {
          failures++;
          misses++;
        }
      }
    } finally {
      network--;
    }
  }
  for (const medal of medals) {
    if (signal.aborted) break;
    if (!medal.picture || pictures[medal.id]?.name === medal.picture) continue;
    if (await read(medal, false).catch(() => false)) continue;
    missing.push(medal);
    if (network < 2 && failures < 3 && attempts < 400) pending.push(fetchNext());
  }
  await Promise.all(pending);
  return misses + missing.length;
}
