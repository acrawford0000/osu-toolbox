// Adapted from osu-score-explorer src/lib/model.ts (GPL-3.0). See THIRD_PARTY_NOTICES.md.

export type NearbyAward = {
  medal: string;
  username: string;
  playerId: number;
  earned: string;
  minutes: string;
  page: number;
};

type Client = 'stable' | 'lazer';

/** Wire format of osu_scores::Score. The dialog never returns a filesystem path. */
export interface Score {
  id: string;
  mapHash?: string;
  modsJson?: string;
  player: string;
  date: string;
  mode: 0 | 1 | 2 | 3;
  title: string;
  artist: string;
  titleRomanized: string | null;
  titleReading?: string;
  artistRomanized: string | null;
  difficulty: string;
  mapper: string;
  mods: number;
  modsDisplay: string;
  n300: number;
  n100: number;
  n50: number;
  nGeki: number;
  nKatu: number;
  misses: number;
  combo: number;
  maxCombo: number | null;
  rawScore: number;
  accuracy: number | null;
  fc: boolean;
  ss: boolean;
  stars: number | null;
  pp: number | null;
  fcPp: number | null;
  source: Client;
  sources: Client[];
  gameplayLazer: boolean;
  calculator: 'rosu' | 'lazer';
}
