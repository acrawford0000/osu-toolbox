export type Category = 'best' | 'pinned' | 'firsts';
export interface Score {
  username?: string;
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
  secondary?: string;
}
export type PlayRating = {
  stars: number;
  mode: number;
  mods: number;
  rate: number;
  difficultyAdjust?: Record<string, number> | null;
  base: { mode: number; cs: number; ar: number; od: number; hp: number };
};
export interface Downloader {
  leaderboard(id: number, mode: number): Promise<Score[]>;
  scores(username: string, mode: number, category: Category, offset: number): Promise<Page>;
  authorize(target: string, count: number, secondary?: string): Promise<string | null>;
  install(
    target: string,
    id: string,
    update: (stage: string) => void,
  ): Promise<{
    message: string;
    failed: boolean;
    partial?: boolean;
    retry?: 'stable' | 'lazer' | 'none' | null;
    pending: boolean;
    ready: boolean;
    recovered: boolean;
  }>;
  refresh(recovered: boolean): Promise<void>;
  folder(): Promise<Folder | null>;
  save(token: string, id: string): Promise<string>;
  map(checksum: string, scoreId: string): Promise<{ rating: PlayRating | null } | null>;
}

export const cover = (score: Score) =>
  score.beatmapsetId
    ? 'https://assets.ppy.sh/beatmaps/' + score.beatmapsetId + '/covers/cover.jpg'
    : undefined;
export const pp = (score: Score) => (score.pp == null ? '—' : score.pp.toFixed(1) + ' pp');
export const accuracy = (score: Score) => (score.accuracy * 100).toFixed(2) + '%';
export const mods = (score: Score) => score.mods.join(' ') || 'NM';
export const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Parse difficulty links locally. Never send a pasted URL to the network. */
export function difficulty(input: string) {
  const match =
    /^(?:https:\/\/osu\.ppy\.sh\/(?:b\/|beatmaps\/|beatmapsets\/\d+#(osu|taiko|fruits|catch|mania)\/))?(\d{1,10})\/?$/i.exec(
      input.trim(),
    );
  const id = Number(match?.[2]);
  if (!Number.isInteger(id) || id < 1 || id > 4294967295)
    throw Error(
      'Enter a beatmap difficulty ID or an osu! difficulty link, not a mapset ID or link.',
    );
  const modes: Record<string, string> = {
    osu: '0',
    taiko: '1',
    fruits: '2',
    catch: '2',
    mania: '3',
  };
  return { id, mode: modes[match?.[1]?.toLowerCase() ?? ''] };
}
