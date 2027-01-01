import { invoke } from '@tauri-apps/api/core';
import type { Viewer } from '@osu-toolbox/module-replay-viewer/spectator';
import type { ResultMap, Source } from './pool';
import { imageFile } from './profiles';

type MapInfo = Pick<ResultMap, 'title' | 'artist' | 'difficulty' | 'revision'>;
export type LobbyMedia = {
  title: string;
  cover?: ImageBitmap;
  audio?: File;
};

const revision = /^[0-9a-f]{32}$/;

// A reported checksum identifies one revision. For an online difficulty ID,
// prefer an installation of the room client. Never guess between revisions.
async function installed(
  viewer: Viewer,
  map: number | string,
  client: string,
  stale: () => boolean,
): Promise<MapInfo | undefined> {
  if (typeof map === 'string') {
    if (!revision.test(map)) return;
    const result = await viewer.maps({
      hash: map,
      query: '',
      mode: null,
      origin: null,
      kind: null,
      offset: 0,
    });
    return result.items.find((entry) => entry.revision === map);
  }
  if (!Number.isInteger(map) || map <= 0 || map > 0xffffffff) return;
  const sources = await invoke<Source[]>('score_sources');
  for (const preferred of [true, false]) {
    let found: ResultMap | undefined;
    for (const source of sources) {
      if (stale()) return;
      if (!source.available || (source.kind === client) !== preferred) continue;
      const [row] = await invoke<ResultMap[]>('tournament_check', {
        source: source.id,
        ids: [map],
      });
      if (row?.beatmapId !== map || row.status === 'missing') continue;
      if (row.status === 'ambiguous' || (found && found.revision !== row.revision))
        throw Error('ambiguous');
      if (revision.test(row.revision)) found = row;
    }
    if (found) return found;
  }
}

async function coverFile(bytes: ArrayBuffer) {
  if (!bytes.byteLength || bytes.byteLength > 8 * 1024 * 1024) return;
  const header = new Uint8Array(bytes);
  const type =
    header[0] === 0x89
      ? 'image/png'
      : header[0] === 0xff
        ? 'image/jpeg'
        : header[0] === 0x52
          ? 'image/webp'
          : undefined;
  if (type) return imageFile(new File([bytes], 'cover', { type }));
}

export async function lobbyMedia(
  viewer: Viewer,
  map: number | string,
  client: string,
  stale: () => boolean,
): Promise<LobbyMedia | undefined> {
  const info = await installed(viewer, map, client, stale);
  if (!info || stale()) return;
  const { title, artist, difficulty, revision } = info;
  const cover = await viewer
    .media(revision, 'background')
    .then((bytes) => (stale() ? undefined : coverFile(bytes)))
    .catch(() => undefined);
  if (stale()) return;
  const bytes = await viewer.media(revision, 'audio').catch(() => undefined);
  if (stale()) return;
  const audio =
    bytes?.byteLength && bytes.byteLength <= 64 * 1024 * 1024
      ? new File([bytes], 'audio')
      : undefined;
  const song = [artist, title].filter(Boolean).join(' – ');
  return {
    title: (difficulty ? song + ' [' + difficulty + ']' : song).slice(0, 256),
    cover,
    audio,
  };
}
