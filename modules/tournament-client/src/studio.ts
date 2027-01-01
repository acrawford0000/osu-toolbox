import type { Board, Pair } from './match';
import type { Telemetry } from './telemetry';

export type SceneName = 'Gameplay' | 'Lobby' | 'Mappool' | 'Teams' | 'Title' | 'Post-game';

export function canPresent(scene: SceneName, board: Board) {
  if (scene === 'Post-game') return !!board.lastResult;
  return scene === 'Title' || board.phase === 'Live';
}

export function allowsLayer(scene: SceneName, key: string) {
  if (scene === 'Post-game') return key === 'header' || key === 'result';
  return key !== 'result' && (key !== 'players' || scene === 'Gameplay' || scene === 'Lobby');
}
export type Box = {
  x: number;
  y: number;
  width: number;
  height: number;
  hidden?: boolean;
  locked?: boolean;
};
export type MapCard = {
  slot?: string;
  beatmapId?: number;
  rulesetId?: number;
  revision?: string;
  id: string;
  group: string;
  title: string;
  stats: string;
  state: string;
  cover?: ImageBitmap;
};
export type Gradient = {
  enabled: boolean;
  from: string;
  to: string;
  direction: string;
  opacity: number;
  animate: boolean;
};
export const directions = [
  'Right',
  'Down right',
  'Down',
  'Down left',
  'Left',
  'Up left',
  'Up',
  'Up right',
];
export function gradients(): Pair<Gradient> {
  return [
    {
      enabled: false,
      from: '#332362',
      to: '#054661',
      direction: 'Down right',
      opacity: 0.95,
      animate: false,
    },
    {
      enabled: false,
      from: '#f53b93',
      to: '#111831',
      direction: 'Up',
      opacity: 0.38,
      animate: false,
    },
  ];
}
// Local font stacks only. No paths, web fonts or user-provided CSS.
export const typefaces: Record<string, string> = {
  'Segoe UI': '"Segoe UI", sans-serif',
  Arial: 'Arial, Helvetica, sans-serif',
  Georgia: 'Georgia, "Times New Roman", serif',
  Consolas: 'Consolas, "Liberation Mono", monospace',
};
export const defaultFace = 'Segoe UI';

export type Branding = {
  face: string;
  bold: boolean;
  gradients: Pair<Gradient>;
  title: string;
  round: string;
  logo?: ImageBitmap;
  background?: ImageBitmap;
  flags: Pair<ImageBitmap | undefined>;
  colors: Pair<string>;
  dim: number;
  motion: string;
  showNames: boolean;
  showPP: boolean;
};
export type Studio = Branding & {
  scene: SceneName;
  headline?: string;
  subtitle?: string;
  seeds: Pair<string>;
  boxes: Record<string, Box>;
  totals: Pair<number> | null;
  chat: string[];
  song: string;
  stats: string;
  cover?: ImageBitmap;
  pool: MapCard[];
  data?: Telemetry;
};
export const names: Record<string, string> = {
  headline: 'Announcement',
  result: 'Map result',
  rosters: 'Team lineups',
  header: 'Team banner',
  players: 'Player grid',
  lead: 'Lead bar',
  song: 'Song card',
  chat: 'Lobby chat',
  pool: 'Mappool',
};
export const scenes: SceneName[] = ['Gameplay', 'Lobby', 'Teams', 'Mappool', 'Post-game'];
export const motions = ['Still', 'Lines', 'Circles', 'Honeycomb'];
export const groupNames = ['Classic', 'Velocity', 'Drift', 'Hive'];
export type Library = Record<string, Record<string, ReturnType<typeof makeLayouts>>>;
export const choices = (list: string[]) => list.map((value) => ({ value, label: value }));
export const groups = ['NM', 'HD', 'HR', 'DT', 'FM', 'TB'];
export function defaults(scene: SceneName): Record<string, Box> {
  const box = (y: number, height: number, x = 0, width = 1) => ({ x, y, width, height });
  if (scene === 'Title') return { headline: box(0.22, 0.45, 0.1, 0.8) };
  const header = box(0, 0.1);
  if (scene === 'Post-game') return { header, result: box(0.16, 0.77, 0.07, 0.86) };
  if (scene === 'Teams') return { header, rosters: box(0.1, 0.9) };
  if (scene === 'Mappool') return { header, pool: box(0.1, 0.9) };
  const players = box(0.1, 0.65);
  if (scene === 'Lobby')
    return { header, players, chat: box(0.75, 0.25, 0, 0.5), song: box(0.75, 0.25, 0.5, 0.5) };
  return { header, players, lead: box(0.75, 0.15), song: box(0.9, 0.1) };
}
export function blankStudio(): Studio {
  return {
    scene: 'Gameplay',
    face: defaultFace,
    bold: false,
    gradients: gradients(),
    title: '',
    round: '',
    flags: [undefined, undefined],
    colors: ['', ''],
    dim: 0.4,
    motion: motions[0]!,
    seeds: ['', ''],
    showNames: true,
    showPP: true,
    boxes: defaults('Gameplay'),
    totals: null,
    chat: [],
    song: '',
    stats: '',
    pool: [],
  };
}
export type Layouts = Record<string, Record<string, Box>> &
  Record<Exclude<SceneName, 'Title'>, Record<string, Box>>;
export function makeLayouts(): Layouts {
  return {
    Teams: defaults('Teams'),
    Lobby: defaults('Lobby'),
    Gameplay: defaults('Gameplay'),
    Mappool: defaults('Mappool'),
    'Post-game': defaults('Post-game'),
  };
}
export function bounded(box: Box): Box {
  const width = Math.min(1, Math.max(0.05, box.width));
  const height = Math.min(1, Math.max(0.05, box.height));
  return {
    ...box,
    width,
    height,
    x: Math.min(1 - width, Math.max(0, box.x)),
    y: Math.min(1 - height, Math.max(0, box.y)),
  };
}
export function shift(box: Box, dx: number, dy: number, snap: boolean, sizing = false) {
  const grid = (n: number) => (snap ? Math.round(n * 20) / 20 : n);
  const x = (dx * 9) / 16;
  if (sizing)
    return bounded({
      ...box,
      width: Math.min(1 - box.x, grid(box.width + x)),
      height: Math.min(1 - box.y, grid(box.height + dy)),
    });
  return bounded({ ...box, x: grid(box.x + x), y: grid(box.y + dy) });
}

export function readyStudio(
  source: Studio,
  boxes: Record<string, Box>,
  data: Telemetry | undefined,
  showChat: boolean,
  autoSong: boolean,
): Studio {
  if (source.scene === 'Post-game') {
    // Results use the confirmed scoreboard only. Keep optional desk layers and
    // any active or previously authorized telemetry out of the composition.
    return {
      ...source,
      boxes: Object.fromEntries(
        Object.entries(boxes).filter(([key]) => allowsLayer(source.scene, key)),
      ),
      totals: null,
      data: undefined,
      song: '',
      stats: '',
      cover: undefined,
      pool: [],
      chat: [],
    };
  }
  return {
    ...source,
    boxes,
    totals: data ? data.totals : source.totals,
    data,
    chat: showChat && data ? data.chat : source.chat,
    ...(autoSong && data?.song ? { song: data.song, stats: data.stats, cover: undefined } : {}),
  };
}
// Freeze the public composition, retaining opaque bitmap handles and no captured video.
export function copyStudio(src: Studio): Studio {
  return {
    ...src,
    gradients: src.gradients.map((g) => ({ ...g })) as Pair<Gradient>,
    seeds: [...src.seeds],
    flags: [...src.flags],
    colors: [...src.colors],
    pool: src.pool.map((m) => ({ ...m })),
    boxes: Object.fromEntries(Object.entries(src.boxes).map(([key, b]) => [key, { ...b }])),
    chat: [...src.chat],
    totals: src.totals ? [...src.totals] : null,
    data: undefined,
  };
}
export function sample(group: string, count: string) {
  const layouts = makeLayouts();
  const variant = groupNames.indexOf(group);
  const n = Number(count);
  const inset = [0, 0.025, 0.045, 0.025][variant] ?? 0;
  const top = [0.1, 0.12, 0.14, 0.105][variant] ?? 0.1;
  const lead = [0.75, 0.77, 0.72, 0.76][variant] ?? 0.75;
  const height = [0.15, 0.13, 0.15, 0.12][variant] ?? 0.15;
  const roomy = n === 1 || n === 3;
  const margin = inset + (variant && roomy ? 0.025 : 0);
  function strip(y: number, h: number, x = 0, width = 1 - 2 * x) {
    return { x, y, width, height: h };
  }
  if (variant) {
    for (const screen of Object.values(layouts)) screen.header = strip(0, top - 0.01, inset);
    layouts.Teams.rosters = strip(top, 0.98 - top, margin);
    layouts.Mappool.pool = strip(top, 0.98 - top, inset);
    layouts.Gameplay.players = strip(top, lead - top - 0.01, margin);
    layouts.Gameplay.lead = strip(lead, height, variant === 1 ? 0 : inset);
    layouts.Gameplay.song = strip(lead + height, 1 - lead - height, inset);
    layouts.Lobby.players = strip(top, 0.71 - top, margin);
    const split = variant === 2 ? 0.57 : 0.44;
    layouts.Lobby.chat = strip(0.725, 0.25, inset, split - inset - 0.005);
    layouts.Lobby.song = strip(0.725, 0.25, split + 0.005, 1 - split - inset - 0.005);
  }
  // A centered anchor over two team-mates, with the fifth centered below a 2x2.
  if (n === 3 || n === 5) {
    for (const screen of [layouts.Gameplay, layouts.Lobby]) {
      for (const team of [0, 1]) {
        const single = n === 3 && variant !== 1 ? 0 : n - 1;
        for (let i = 0; i < n; i++) {
          const row = n === 3 && single === 0 ? (i === 0 ? 0 : 1) : Math.floor(i / 2);
          const x = i === single ? 0.25 : ((i - (single === 0 ? 1 : 0)) % 2) * 0.5;
          const h = 1 / Math.ceil(n / 2);
          screen['slot-' + team + '-' + i] = strip(h * row, h, x, 0.5);
        }
      }
    }
  }
  return layouts;
}
export function sampleLibrary(): Library {
  return Object.fromEntries(
    groupNames.map((group) => [
      group,
      Object.fromEntries(['1', '2', '3', '4', '5'].map((count) => [count, sample(group, count)])),
    ]),
  );
}

export type Screen = {
  id: string;
  name: string;
  kind: SceneName;
  headline: string;
  subtitle: string;
  branding?: Branding;
  tint?: Partial<Record<0 | 1, Gradient>>;
};
export type Book = { selected: string; screens: Screen[] };
export function makeBook(selected: string = 'Gameplay'): Book {
  return {
    selected,
    screens: [
      ...scenes.map((kind) => ({ id: kind, kind, name: kind, headline: '', subtitle: '' })),
      { id: 'soon', kind: 'Title', name: 'Starting Soon', headline: 'Starting soon', subtitle: '' },
      { id: 'host', kind: 'Title', name: 'Announcer', headline: 'Meet your hosts', subtitle: '' },
    ],
  };
}
export function cloneBranding(b: Branding): Branding {
  const { title, round, logo, background, dim, motion, showNames, showPP } = b;
  return {
    title,
    round,
    logo,
    background,
    dim,
    motion,
    showNames,
    showPP,
    face: b.face,
    bold: b.bold,
    gradients: [{ ...b.gradients[0] }, { ...b.gradients[1] }],
    colors: [...b.colors],
    flags: [...b.flags],
  };
}
export function template(screen: Screen, group: string, size: string) {
  if (screen.kind !== 'Title') return sample(group, size)[screen.kind];
  const boxes = defaults('Title');
  if (screen.id === 'host') {
    boxes.header = defaults('Lobby').header!;
    boxes.headline = { x: 0.05, y: 0.18, width: 0.9, height: 0.4 };
    boxes.song = { x: 0.05, y: 0.68, width: 0.42, height: 0.24 };
    boxes.chat = { x: 0.5, y: 0.68, width: 0.45, height: 0.24, hidden: true };
  }
  return boxes;
}
export const extras: Record<string, Box> = {
  ...defaults('Teams'),
  ...defaults('Mappool'),
  ...defaults('Gameplay'),
  ...defaults('Title'),
  ...defaults('Post-game'),
  chat: { x: 0.05, y: 0.7, width: 0.45, height: 0.25 },
};
export function cloneBoxes(boxes: Record<string, Box>) {
  return Object.fromEntries(Object.entries(boxes).map(([id, box]) => [id, { ...box }]));
}
export function visible(boxes: Record<string, Box>, key: string) {
  return !!boxes[key] && !boxes[key]?.hidden;
}
export function colorsFor(screen: Screen, style: Branding): Pair<Gradient> {
  return [screen.tint?.[0] ?? style.gradients[0], screen.tint?.[1] ?? style.gradients[1]];
}
