import { artwork, sounds } from './catalog-assets';
import { hudCatalog } from './catalog-hud';

export type Scene = 'gameplay' | 'song-select' | 'results' | 'menu';

export type Entry = {
  id: string;
  label: string;
  group: string;
  kind: 'image' | 'sound' | 'hud';
  /** Empty means shared across modes. */
  modes: number[];
  description: string;
  scene?: Scene;
  client?: 'stable' | 'lazer';
  /** Fully qualified lazer type name and assembly as serialized in layouts. */
  type?: string;
  /** Studio can add and preview this layout component. */
  addable?: boolean;
  /** Optional configured or inherited counterpart. */
  fallback?: string;
  source?: string;
};

export { family } from './catalog-assets';
export { hudCatalog } from './catalog-hud';
export { inspect, type Issue } from './catalog-inspect';

export const catalog: Entry[] = [...artwork, ...sounds, ...hudCatalog];
