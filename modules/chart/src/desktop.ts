export type Mode = 0 | 1 | 2 | 3;
export type Metric =
  | 'pp_raw'
  | 'pp_rank'
  | 'accuracy'
  | 'level'
  | 'playcount'
  | 'ranked_score'
  | 'total_score'
  | 'count_rank_ss'
  | 'count_rank_s'
  | 'count_rank_a'
  | 'count300'
  | 'count100'
  | 'count50';
export interface UserProfile {
  id: number;
  username: string;
  countryCode: string;
  country: string;
  avatarUrl: string | null;
  coverUrl: string | null;
}
export interface Player {
  key: number;
  name: string;
  profile: UserProfile | null;
  mode: Mode;
  visible: boolean;
  status: 'loading' | 'ready' | 'empty' | 'failed' | 'cancelled';
  snapshots: number;
  message: string | null;
}
export type Point = { timestamp: number; value: number | string };
export type Projection = { key: number; points: Point[] }[];
export interface Desktop {
  players(): Promise<Player[]>;
  add(name: string, mode: Mode, update: boolean): Promise<void>;
  mode(key: number, mode: Mode): Promise<void>;
  retry(key: number): Promise<void>;
  update(key: number): Promise<void>;
  remove(key: number): Promise<void>;
  visible(key: number, visible: boolean): Promise<void>;
  clear(): Promise<void>;
  comparison(metric: Metric): Promise<Projection>;
}
