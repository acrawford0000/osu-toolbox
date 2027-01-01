import type { IconName } from './components/Icon.svelte';
import { matchWords } from './search';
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
  summary?: string;
  caption: string;
  icon: IconName;
  illustration: ToolIllustration;
  group: string;
}

export function matchHomeApp(query: string) {
  const matches = matchWords(query);
  return (app: HomeApp) =>
    matches([app.title, app.group, app.caption, app.description, app.summary].join(' '));
}

export const defaultShortcuts = [
  'score-explorer',
  'replay-viewer',
  'skin-studio',
  'mapset-verifier',
];
