export type Category = 'best' | 'pinned' | 'firsts';
export interface Score {
  id: string;
  beatmapId: number;
  beatmapsetId: number | null;
  checksum: string | null;
  artist: string;
  title: string;
  version: string;
  stars: number | null;
  mods: string[];
  accuracy: number;
  pp: number | null;
  rank: string;
  combo: number;
  misses: number | null;
  score: number;
  endedAt: string;
  hasReplay: boolean;
}
export interface Page {
  player: { id: number; username: string };
  scores: Score[];
  nextOffset: number | null;
}
export interface Folder {
  token: string;
  name: string;
  game?: boolean;
}
export interface Downloader {
  scores(username: string, mode: number, category: Category, offset: number): Promise<Page>;
  authorize(target: string, count: number): Promise<string | null>;
  install(target: string, id: string): Promise<string>;
  refresh(): Promise<void>;
  folder(): Promise<Folder | null>;
  save(token: string, id: string): Promise<string>;
  map(checksum: string): Promise<string | null>;
}

export const cover = (score: Score) =>
  score.beatmapsetId
    ? 'https://assets.ppy.sh/beatmaps/' + score.beatmapsetId + '/covers/cover.jpg'
    : undefined;
export const pp = (score: Score) => (score.pp == null ? '—' : score.pp.toFixed(1) + ' pp');
export const accuracy = (score: Score) => (score.accuracy * 100).toFixed(2) + '%';
export const mods = (score: Score) => score.mods.join(' ') || 'NM';
export const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
