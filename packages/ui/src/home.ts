import type { IconName } from './components/Icon.svelte';
export type ToolIllustration =
  | 'scores'
  | 'skills'
  | 'download'
  | 'lyrics'
  | 'tournament'
  | 'chart'
  | 'timing'
  | 'atlas'
  | 'replay'
  | 'studio'
  | 'collections'
  | 'medals'
  | 'recordings'
  | 'audit';
export interface HomeApp {
  id: string;
  href: string;
  title: string;
  description: string;
  caption: string;
  icon: IconName;
  illustration: ToolIllustration;
  group: string;
}
export const defaultShortcuts = [
  'score-explorer',
  'replay-viewer',
  'skin-studio',
  'mapset-verifier',
];
