export type Report = { installed: boolean; owned: boolean; external: boolean; multiple: boolean };
export type Theme = { name: string; color: string; text: string };
export type Snapshot = {
  installed: string[];
  customStatic: boolean;
  tosu: Report;
  jkps: Report;
  windows: boolean;
  dashboard: { ready: boolean; conflict: boolean; version: string | null; offered: string | null };
  themes: Theme[];
  activeTheme: number | null;
};
type Program = 'tosu' | 'jkps';
export type Link = 'dashboard' | 'releases' | 'tosuGallery' | 'streamGallery' | 'jkps' | 'themes';
export type Action =
  | { kind: 'locate'; program: Program }
  | { kind: 'launch'; program: Program; theme: number }
  | { kind: 'theme' | 'closeJkps' }
  | { kind: 'preset'; id: string }
  | { kind: 'staticFolder' | 'defaultStatic' }
  | { kind: 'publish' | 'show'; id: string };
export type Output = { id: string; pinned: boolean };
export type Operation =
  | { kind: 'show'; id: string }
  | { kind: 'pin'; value: boolean }
  | { kind: 'step'; x: number; y: number }
  | { kind: 'move' | 'reset' | 'close' | 'status' };
export type Provider = 'tosu' | 'stream';
export type LibraryAction = 'choose' | 'download' | 'reveal' | 'archive' | 'refresh' | 'cancel';
export type InstallState = 'available' | 'downloaded' | 'conflict' | 'bundled';
export type LibraryState = { chosen: boolean; statuses: Record<string, InstallState> };
export type Recipe = { id: string; name: string; style: string; color: string; text: string };
export type Host = {
  catalog: (action: 'local' | 'update' | 'open') => Promise<{ items: Recipe[]; status: string }>;
  library: (provider: Provider, action: LibraryAction, id: string) => Promise<LibraryState | null>;
  preview: (provider: Provider, id: string) => Promise<string>;
  native: boolean;
  ready: () => Promise<boolean>;
  status: () => Promise<Snapshot>;
  latest: () => Promise<string>;
  open: (link: Link) => Promise<void>;
  action: (action: Action) => Promise<number | null>;
  output: (action: Operation) => Promise<Output | null>;
  gesture: (gesture: string) => Promise<void>;
};
