import type { Downloader } from '@osu-toolbox/module-score-downloader/desktop';
import type { Explorer } from '@osu-toolbox/module-beatmap-explorer/desktop';
import { sampleMusic, type MusicLibrary } from '@osu-toolbox/module-score-explorer/music';
import { Channel, invoke, isTauri } from '@tauri-apps/api/core';
import type { Verifier } from '@osu-toolbox/module-mapset-verifier/desktop';
import type { Desktop, ScanReport } from '@osu-toolbox/module-score-explorer/desktop';
import { watchMusic, watchScores } from './updates';

export type { PatternTag, PatternTags } from '@osu-toolbox/module-score-explorer/desktop';
export { beatmapSync } from './beatmap-sync';
import type { Recommender } from '@osu-toolbox/module-pp-recommender/desktop';
export const recommender: Recommender | undefined = isTauri()
  ? {
      player: (username, mode) => invoke('pp_player', { username, mode }),
      pool: (mode, revisions) => invoke('pp_pool', { mode, revisions }),
      cancel: () => invoke('pp_cancel'),
      open: (id, set, revision, client) => invoke('pp_open_beatmap', { id, set, revision, client }),
      cover: (id) => bytes('beatmap_cover', { id }),
    }
  : undefined;
export { auditor } from './auditor';
export { installWindowFullscreen } from './fullscreen';

export function startScoreUpdates(musicChanged?: () => void) {
  if (!library) return;
  const musicWatch = musicChanged
    ? watchMusic(() => invoke<string | null>('music_revision'), musicChanged)
    : undefined;
  const stop = watchScores(
    (maintenance) => invoke<ScanReport | null>('score_update', { maintenance }),
    musicWatch?.check,
  );
  return () => {
    stop();
    musicWatch?.stop();
  };
}

// Folder paths are display-only. Use a native picker or an opaque detection ID for additions.
async function bytes(command: string, args?: Record<string, unknown>) {
  const data = await invoke<ArrayBuffer | number[]>(command, args);
  return data instanceof ArrayBuffer ? data : Uint8Array.from(data).buffer;
}

const details: Desktop['details'] = (revision) => invoke('beatmap_details', { revision });

export const library: Desktop | undefined = isTauri()
  ? {
      details,
      patterns: (analyze, progress) => {
        const events = new Channel<[number, number]>();
        events.onmessage = ([processed, total]) => progress(processed, total);
        return invoke('score_patterns', { analyze, events });
      },
      cancelPatterns: () => invoke('score_cancel_patterns'),
      sources: () => invoke('score_sources'),
      storage: () => invoke('score_storage'),
      adopt: (token) => invoke('score_adopt', { token }),
      snapshot: () => bytes('score_snapshot'),
      scan: (mode) => invoke('score_scan', { mode }),
      importFile: () => invoke('score_import_file'),
      control: (action) => invoke('score_scan_control', { action }),
      progress: () => invoke('score_progress'),
      calculator: (calculator) => invoke('score_calculator', { calculator }),
      controlCalculator: (action) => invoke('score_calculator_control', { action }),
      prioritize: (ids) => invoke('score_prioritize', { ids }),
      artwork: (id) => bytes('score_artwork', { id }),
      track: (id) => bytes('score_track', { id }),
      replays: (ids) => invoke('score_replays', { ids }),
      check: (id) => invoke('score_online_replay', { id }),
      scoreLink: (id, action) => invoke('score_link', { id, open: action === 'open' }),
      exportReplay: (id, online) => invoke('score_export_replay', { id, online }),
      csv: (csv) => invoke('score_save_csv', { csv }),
    }
  : undefined;

export const playstyle = library && {
  storage: library.storage,
  snapshot: library.snapshot,
  patterns: library.patterns!,
  cancelPatterns: library.cancelPatterns!,
  cancelAim: () => invoke<void>('playstyle_cancel'),
  pair: (id: string, client: string) =>
    invoke<import('@osu-toolbox/module-replay-viewer/desktop').Loaded>('playstyle_pair', {
      id,
      client,
    }),
  areas: () =>
    invoke<({ width: number; height: number; x: number; y: number; rotation: number } | null)[]>(
      'playstyle_area',
    ),
};

/** Shared by every app in this window. Reading a page never starts a scan. */
export const music: MusicLibrary = library
  ? {
      async folders() {
        const sources = await library.sources();
        return {
          total: sources.length,
          available: sources.filter((source) => source.available).length,
        };
      },
      copies: {
        list: () => copies('list'),
        read: (id, version) => copies('read', { id, version }),
        maps: (hashes, source) => copies('maps', { hashes, source }),
        create: (name, hashes) => copies('createFromHashes', { name, hashes }),
        save: (id, expected, name, hashes) => copies('save', { id, expected, name, hashes }),
      },
      collections: () => invoke('music_collections'),
      members: (id, revision) => bytes('music_members', { id, revision }),
      songs: (query) => invoke('music_songs', { query }),
      track: (id) => bytes('music_track', { id }),
      refreshCollections: () => invoke('music_refresh_collections'),
      refresh: () => invoke('music_refresh'),
      add: (kind, customSongs) => invoke('score_add_source', { kind, customSongs }),
    }
  : sampleMusic;

export interface BeatmapQuery {
  comparisons?: Parameters<Viewer['maps']>[0]['comparisons'];
  mode?: number | null;
  kind?: string | null;
  collection_revision?: string;
  search?: string;
  revision?: string;
  mapset?: string;
  installation?: string;
  collection?: string;
  offset?: number;
  limit?: number;
}

export interface Beatmap {
  titleReading?: string;
  titleRomanized?: string;
  mode: number | null;
  revision: string;
  title: string;
  artist: string;
  difficulty: string;
  mapper: string;
  installations: string[];
  hasAudio: boolean;
  hasBackground: boolean;
}

/** Bounded, path-free access for any desktop program. Reads never trigger a scan. */
export const beatmaps = library
  ? {
      search: (query: BeatmapQuery = {}) =>
        invoke<{ total: number; unknown: number; items: Beatmap[] }>('beatmap_search', { query }),
      refresh: () => music.refresh(),
    }
  : undefined;

export const explorer: Explorer | undefined = library
  ? {
      sources: async () =>
        (await library.sources()).map(({ id, kind, available }) => ({ id, kind, available })),
      collections: () => music.collections(),
      snapshot: () => bytes('beatmap_atlas'),
      details,
      matches: (token, query) => bytes('beatmap_matches', { token, query }),
      rows: (token, ids) => invoke('beatmap_rows', { token, ids }),
      siblings: (token, id, installation, offset) =>
        invoke('beatmap_set', { token, id, installation, offset }),
      cover: (id) => bytes('beatmap_cover', { id }),
      refresh: () => invoke('beatmap_refresh'),
      progress: () => invoke('beatmap_progress'),
      analyze: (progress, difficulty = false) => {
        const events = new Channel<[number, number]>();
        events.onmessage = ([done, total]) => progress(done, total);
        return invoke('beatmap_analyze', { events, difficulty });
      },
      cancel: () => invoke('beatmap_cancel'),
    }
  : undefined;

export const verifier: Verifier | undefined = library
  ? {
      sources: () => library.sources(),
      add: (kind, customSongs) =>
        invoke('score_add_source', { kind, customSongs, preserveExisting: !customSongs }),
      search: (installation, query, offset) =>
        invoke('verifier_search', { installation, query, offset }),
      artwork: (installation, id) => bytes('verifier_artwork', { installation, id }),
      check: (request, overrides) => invoke('verifier_run', { request, overrides }),
      cancel: () => invoke('verifier_cancel'),
      jump: (run, issue) => invoke('verifier_jump', { run, issue }),
      criterion: (id) => invoke('verifier_criterion', { id }),
    }
  : undefined;

import type { DropOffer, Viewer } from '@osu-toolbox/module-replay-viewer/desktop';
import { listen } from '@tauri-apps/api/event';

// Transport cancellation and native work generations belong to the owning app.
// Search data and parsers stay shared, even when both players are open.
function replayBridge(studio: boolean): Viewer {
  return {
    details: library?.details,
    cardDetails: isTauri()
      ? (revisions) => invoke('beatmap_card_details', { revisions })
      : undefined,
    playerFlag: isTauri()
      ? (target, action) => invoke('viewer_player_flag', { target, action })
      : undefined,
    closePopout: async (id, session) => {
      if (isTauri()) return invoke<void>('close_preview_window', { id, session });
    },
    popout: async (id, session) => {
      if (isTauri()) return invoke<void>('open_preview_window', { id, session });
      // Browsers request the client area in CSS pixels and may constrain it to the display.
      const scale = window.devicePixelRatio || 1;
      const features =
        id === 'scoreboard'
          ? `popup,width=${Math.round(1920 / scale)},height=${Math.round(1080 / scale)},resizable=no`
          : 'popup,width=980,height=700';
      if (!window.open('#preview-' + id + '-' + session, 'preview-' + id + '-' + session, features))
        throw Error('Allow popup windows to compare previews.');
    },
    collections: () => (library ? music.collections() : Promise.resolve([])),
    refreshMaps: () => music.refresh(),
    rankedStatus: isTauri() ? (hash) => invoke('viewer_ranked_status', { hash }) : undefined,
    healthCurve: (input) => invoke('viewer_health_curve', { input }),
    scoreCurve: (input) => invoke('viewer_score_curve', { input }),
    enterFullscreen: isTauri() && !studio ? enterReplayFullscreen : undefined,
    difficulty:
      isTauri() && !studio ? (request) => invoke('viewer_difficulty', { request }) : undefined,
    performance: (request) => invoke('viewer_performance', { request, studio }),
    beatmap: (hash) => invoke('viewer_beatmap', { studio, hash }),
    maps: ({ query, comparisons, kind, mode, collection, offset, hash, mapset, limit = 24 }) =>
      beatmaps
        ? beatmaps.search({
            search: query,
            comparisons,
            revision: hash ?? undefined,
            mapset,
            kind,
            mode,
            collection: collection?.[0],
            collection_revision: collection?.[1],
            offset,
            limit,
          })
        : Promise.resolve({ total: 0, items: [] }),
    open: (scoreId, client) =>
      invoke('viewer_open', { studio, scoreId: scoreId ?? null, client: client ?? null }),
    online: (link, scoreId) =>
      invoke('viewer_online', { studio, link: link ?? null, scoreId: scoreId ?? null }),
    cancel: () => invoke('viewer_cancel', { studio }),
    drop: (token) => invoke('viewer_drop', { studio, token }),
    listen: (callback) =>
      isTauri()
        ? listen<DropOffer>(studio ? 'studio-drop' : 'viewer-drop', (e) => callback(e.payload), {
            target: 'main',
          })
        : Promise.resolve(() => {}),
    dropActive: (active) =>
      isTauri() ? invoke('viewer_drop_active', { studio, active }) : Promise.resolve(),
    discard: (token) => invoke('viewer_discard', { token }),
    skinDrop: (token) => invoke('viewer_skin_drop', { token }),
    installed: () =>
      isTauri() ? invoke('viewer_installed_skins') : Promise.resolve({ skins: [], unavailable: 0 }),
    installedSkin: (id, art) => invoke('viewer_installed_skin', { id, art }),
    search: (filters) =>
      isTauri()
        ? invoke('viewer_search', { studio, filters })
        : Promise.resolve({ rows: [], next: null, unavailable: false }),
    skin: (folder) => invoke('viewer_skin', { folder }),
    locate: (hash, mode, mods) => invoke('viewer_locate', { studio, hash, mode, mods }),
    media: (hash, kind) => bytes('viewer_media', { hash, kind }),
    sameAudio: (first, second) => invoke('viewer_same_audio', { first, second }),
    waveform: (hash, duration, offset, alignment) =>
      invoke('viewer_waveform', { studio, hash, duration, offset, alignment }),
    attempts: (hash) =>
      isTauri() ? invoke('viewer_attempts', { hash: hash ?? null }) : Promise.resolve([]),
  };
}

export { replayManager, selectedRecording } from './recordings';
export const viewer = replayBridge(false);
export const studioViewer = replayBridge(true);

import { enterReplayFullscreen, nativeFullscreen } from './fullscreen';
import type { StudioBridge } from '@osu-toolbox/module-skin-studio/desktop';
export const studio: StudioBridge | undefined = isTauri()
  ? {
      fullscreen: nativeFullscreen,
      open: (id, folder = false) => invoke('studio_import', { id, folder }),
      catalog: (ids) => invoke('studio_catalog', { ids }),
      members: (id, names) => invoke('studio_members', { id, names }),
      sample: async () => (await invoke<string | null>('studio_sample_color')) ?? undefined,
      assets: () => invoke('studio_assets'),
      openImage: (raster) => invoke('studio_open_image', raster),
      export: (name, files) => invoke('studio_export', { name, files }),
      drop: (token) => invoke('studio_drop', { token }),
    }
  : undefined;

export const downloader: Downloader | undefined = isTauri()
  ? {
      leaderboard: (id, mode) => invoke('downloader_leaderboard', { id, mode }),
      scores: (username, mode, category, offset) =>
        invoke('downloader_scores', { username, mode, category, offset }),
      authorize: (target, count, secondary) =>
        invoke('downloader_authorize', { target, count, secondary }),
      install: (target, id, update) => {
        const progress = new Channel<string>();
        progress.onmessage = update;
        return invoke('downloader_import', { target, id, progress });
      },
      refresh: async (recovered) => {
        const result = await invoke<ScanReport | null>('score_update', { maintenance: false });
        if (!result) throw Error('Choose a saved history in Score Explorer.');
        if (result.errors.length) throw Error('Check scan errors in Score Explorer.');
        window.dispatchEvent(new Event('toolbox-scores-updated'));
        if (recovered) await invoke('beatmap_refresh');
      },
      folder: () => invoke('downloader_folder'),
      save: (token, id) => invoke('downloader_save', { token, id }),
      map: (checksum, scoreId) => invoke('downloader_map', { checksum, scoreId }),
    }
  : undefined;

function copies<T>(op: string, fields: Record<string, unknown> = {}) {
  return invoke<T>('collection_manager', { request: { op, ...fields } });
}
export const collectionManager:
  import('@osu-toolbox/module-collection-manager/desktop').Manager | undefined =
  explorer && beatmaps
    ? {
        sources: explorer.sources,
        collections: explorer.collections,
        refresh: explorer.refresh,
        cancel: explorer.cancel,
        progress: explorer.progress,
        cover: explorer.cover,
        search: beatmaps.search,
        list: () => copies('list'),
        history: (id) => copies('history', { id }),
        read: (id, version) => copies('read', { id, version }),
        page: (id, revision, offset) => copies('page', { id, revision, offset }),
        maps: (hashes, source) => copies('maps', { hashes, source }),
        downloadMaps: (hashes) => copies('downloadMaps', { hashes }),
        downloadProgress: () => copies('downloadProgress'),
        cancelDownload: () => copies('cancelDownload'),
        checkIds: (source, ids) => invoke('tournament_check', { source, ids }),
        create: (id, revision, name) => copies('create', { id, revision, name }),
        createFromHashes: (name, hashes) => copies('createFromHashes', { name, hashes }),
        previewOsdb: () => copies('previewOsdb'),
        exportOsdb: (id, version) => copies('exportOsdb', { id, version }),
        cancelOsdb: () => copies('cancelOsdb'),
        save: (id, expected, name, hashes) => copies('save', { id, expected, name, hashes }),
        restore: (id, expected, version) => copies('restore', { id, expected, version }),
        guard: (dirty) => copies('guard', { dirty }),
      }
    : undefined;
