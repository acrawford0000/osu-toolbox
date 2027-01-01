import type { Beatmap, MapChoice, Replay, Search, Viewer } from './model';
import { parsePlayedSearch } from '@osu-toolbox/score-queries';
import { alignment } from './alignment';
import { autoReplay } from './auto';
import { effectiveReplay, fixedGeometry } from './review';

export type DemoTrack = {
  choice: MapChoice;
  map: Beatmap;
  recording?: Replay;
  client?: string;
  unavailable?: boolean;
  shift: number;
  same: boolean;
};
const filters: Search = { query: '', origin: null, kind: null, mode: null, hash: null, offset: 0 };
const key = (s: string) => s.normalize('NFKC').trim().toLowerCase().replace(/\s+/g, ' ');

// Map search pages span all configured installations. Never infer the native
// ruleset from a score (converted standard charts also appear in history).
export async function discover(
  viewer: Viewer,
  query: string,
  valid: () => boolean,
  progress: (n: number, unknown: number) => void,
) {
  const songs = new Map<string, MapChoice[][]>();
  const revisions = new Set<string>();
  const check = () => {
    if (!valid()) throw Error('Search cancelled.');
  };
  let offset = 0;
  const parsed = parsePlayedSearch(query);
  // Numeric counts require a full scope scan. Keep automatic discovery
  // within one native catalog page instead of repeating it for every page.
  const limit = parsed.comparisons.length ? 100 : undefined;
  for (;;) {
    check();
    const page = await viewer.maps({ ...filters, ...parsed, offset, limit });
    check();
    if (limit && page.total > limit)
      throw Error(
        'More than 100 difficulties match. Add a song or artist to narrow the base search.',
      );
    for (const row of page.items) {
      if (
        row.mode === null ||
        !Number.isInteger(row.mode) ||
        row.mode < 0 ||
        row.mode > 3 ||
        !row.revision ||
        !row.title ||
        revisions.has(row.revision)
      )
        continue;
      revisions.add(row.revision);
      const id = JSON.stringify([key(row.artist), key(row.title)]);
      const group = songs.get(id) ?? [[], [], [], []];
      group[row.mode]!.push(row);
      songs.set(id, group);
    }
    offset += page.items.length;
    progress(offset, page.unknown ?? 0);
    if (!page.items.length || offset >= page.total) break;
  }
  const groups = [...songs.values()].filter((g) => g.every((rows) => rows.length));
  if (!groups.length)
    throw Error(
      offset
        ? 'No song has native difficulties in all four modes. Try another title or clear the search.'
        : parsed.comparisons.length
          ? 'No matching difficulties. Try widening the base comparisons or clearing the search.'
          : 'No local matches. Check game folders in Global Settings and refresh beatmaps in More filters.',
    );
  const cache = new Map<string, Beatmap | null>();
  async function chart(choice: MapChoice) {
    check();
    if (!cache.has(choice.revision)) {
      const map = await viewer.beatmap(choice.revision).catch(() => null);
      check();
      cache.set(choice.revision, map?.mode === choice.mode && map.objects.length ? map : null);
    }
    return cache.get(choice.revision);
  }
  // Try byte-identical sets first, even if a different encode appeared earlier.
  for (const exact of [true, false]) {
    for (const group of groups) {
      for (const first of group[0]!) {
        const anchor = await chart(first);
        if (!anchor) continue;
        const tracks: DemoTrack[] = [{ choice: first, map: anchor, shift: 0, same: true }];
        for (const choices of group.slice(1)) {
          let best: DemoTrack | undefined;
          for (const choice of choices) {
            check();
            const same = await viewer.sameAudio(first.revision, choice.revision).catch(() => false);
            if (!same && exact) continue;
            const map = await chart(choice);
            if (!map) continue;
            let shift = (anchor.offset ?? 0) - (map.offset ?? 0);
            if (!same) {
              const match = await alignment(
                viewer,
                [first.revision, choice.revision],
                [anchor, map],
                false,
                valid,
              );
              if (match.confidence !== 'matched') continue;
              shift = match.suggestion;
            }
            if (!Number.isFinite(shift)) continue;
            best = { choice, map, shift, same };
            if (same) break;
          }
          if (!best) break;
          tracks.push(best);
        }
        if (tracks.length !== 4) continue;
        for (const t of tracks) {
          check();
          const hash = t.choice.revision;
          let cursor = 0;
          let retries = 0;
          while (!t.recording) {
            check();
            const page = await viewer
              .search({ ...filters, mode: t.map.mode, hash, offset: cursor })
              .catch(() => null);
            check();
            if (!page) {
              t.unavailable = true;
              break;
            }
            if (page.unavailable) t.unavailable = true;
            for (const row of page.rows) {
              if (row.mode !== t.map.mode || row.hash.toLowerCase() !== hash.toLowerCase())
                continue;
              check();
              const data = await viewer.open(row.id, row.source).catch(() => null);
              if (!data) {
                t.unavailable = true;
                continue;
              }
              const replay = effectiveReplay(data.replay);
              if (
                replay.mode !== t.map.mode ||
                replay.hash.toLowerCase() !== hash.toLowerCase() ||
                !replay.frames.length ||
                !fixedGeometry(replay)
              )
                continue;
              t.recording = replay;
              t.client = row.source;
              break;
            }

            if (t.recording) break;
            if (page.next !== null && Number.isSafeInteger(page.next) && page.next > cursor) {
              cursor = page.next;
              continue;
            }
            if (!page.indexing) break;
            if (++retries > 8) {
              t.unavailable = true;
              break;
            }
            await new Promise((resolve) => setTimeout(resolve, 500));
            cursor = 0;
          }
        }
        check();
        return tracks;
      }
    }
  }
  throw Error(
    'Could not verify four playable native maps with matching audio or reliable offsets. Try a different song.',
  );
}
export function demoPlays(tracks: DemoTrack[], auto: boolean[]) {
  return tracks.map((t, i) => ({
    map: t.map,
    shift: t.shift,
    same: t.same,
    replay: t.recording && !auto[i] ? t.recording : autoReplay(t.map, t.choice.revision),
  }));
}
