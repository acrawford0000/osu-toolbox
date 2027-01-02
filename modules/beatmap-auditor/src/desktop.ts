export const labels = {
  missing: 'Missing .osu',
  audio: 'Missing audio',
  matching: 'Matching copies',
  unchecked: 'Unchecked',
  changed: 'Changed',
};
export type Kind = keyof typeof labels;
export interface Copy {
  id: string;
  source: string;
  status: Exclude<Kind, 'matching'> | 'readable';
  affected?: string;
  song?: Pick<Finding, 'title' | 'titleReading' | 'titleRomanized'>;
  reason: string;
  checked: number;
}
export interface Finding {
  id: string;
  title: string;
  titleReading?: string;
  titleRomanized?: string;
  artist: string;
  asset?: string;
  difficulty: string;
  revision: string;
  kind: Kind;
  source: string;
  copies: Copy[];
  copyTotal: number;
  copyOffset: number;
}
export interface Summary {
  run: number;
  scope: string;
  checked: number;
  unchecked: number;
  time: number;
  unavailable: string[];
}
export interface Inventory {
  token: string;
  sources: string[];
  report: Summary | null;
}
export interface Page {
  items: Finding[];
  total: number;
}
export interface Query {
  run: number;
  offset: number;
  detail: string;
  copyOffset: number;
  limit: number;
  search: string;
  kind: string;
  source: string;
  sort: string;
}
export interface Auditor {
  state(): Promise<Inventory>;
  check(token: string, scope: string, target: string, run: number): Promise<Summary>;
  page(query: Query): Promise<Page>;
  progress(): Promise<[number, number]>;
  cancel(): Promise<void>;
  refresh(): Promise<{ warnings: number }>;
  refreshProgress(): Promise<[string, number, number] | null>;
  cancelRefresh(): Promise<void>;
}
