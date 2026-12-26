type Vec = [number, number];
export type Settings = Record<string, unknown>;
export const nativeTypefaces = ['Venera', 'Torus', 'Torus (alternate)', 'Inter'] as const;
export const nativeWeights = {
  300: 'Light',
  400: 'Regular',
  600: 'Semibold',
  700: 'Bold',
  900: 'Black',
} as const;

// Numeric order follows osu.Game.Skinning.Components.BeatmapAttribute.
// Both gameplay and song selection consume the same native template fields.
export const attributeLabels = [
  'Circle Size',
  'HP Drain',
  'Accuracy',
  'Approach Rate',
  'Star Rating',
  'Title',
  'Artist',
  'Difficulty',
  'Creator',
  'Length',
  'Ranked Status',
  'BPM',
  'Source',
  'Max PP',
] as const;
const attributeKeys = [
  'CircleSize',
  'HPDrain',
  'Accuracy',
  'ApproachRate',
  'StarRating',
  'Title',
  'Artist',
  'DifficultyName',
  'Creator',
  'Length',
  'RankedStatus',
  'BPM',
  'Source',
  'MaxPP',
];
export function beatmapText(attribute: number, template: string, values: readonly string[]) {
  return template.slice(0, 1024).replace(/\{(\w+)\}/g, (token, name: string) => {
    if (name === 'Label') return attributeLabels[attribute] ?? '';
    const index = name === 'Value' ? attribute : attributeKeys.indexOf(name);
    return index < 0 ? token : (values[index] ?? '—');
  });
}

export function skinFont(face: number, weight: number, size: number): string {
  const family =
    [
      'Venera, "Trebuchet MS", sans-serif',
      'Torus, "Trebuchet MS", sans-serif',
      'TorusAlt, Torus, "Trebuchet MS", sans-serif',
      '"Inter Variable", Inter, sans-serif',
    ][face] ?? 'system-ui';
  return weight + ' ' + size + 'px ' + family;
}
export type Drawable = {
  name: string;
  anchor: Vec;
  origin: Vec;
  offset: Vec;
  scale: Vec;
  rotation: number;
  width?: number;
  height?: number;
  settings: Settings;
  children: Drawable[];
};

/** Keep the editor's drag bounds and playback drawing in the same coordinate system. */
export function progressSize(
  name: string,
  width: number | undefined,
  settings: Settings,
  regionWidth: number,
) {
  if (name === 'LegacySongProgress') return { width: 31, height: 31 };
  if (name !== 'DefaultSongProgress' && name !== 'ArgonSongProgress') return;
  const time = settings.show_time !== false;
  return {
    width:
      settings.use_relative_size === false
        ? (width ?? 450)
        : Math.max(0, Math.min(width ?? 1, 2)) * regionWidth,
    height:
      name === 'ArgonSongProgress'
        ? 10 + (time ? 22 : 0)
        : 5 + (settings.show_graph !== false ? 30 : 0) + (time ? 20 : 0),
  };
}

export type LazerSkin = {
  hud: Drawable[][];
  hudVisible: boolean[];
  overlays: Drawable[][];
  base: 'classic' | 'argon' | 'argon-pro' | 'triangles' | 'retro' | 'unknown';
};

export type LegacySkin = {
  version: number;
  frameRate: number;
  hitCircleFont: string;
  hitCircleOverlap: number;
  overlayAboveNumber: boolean;
  cursorExpand: boolean;
  cursorRotate: boolean;
  cursorCentre?: boolean;
  cursorTrailRotate?: boolean;
  sliderBallFlip?: boolean;
  sliderBallTint: boolean;
  sliderBall?: string;
  layeredSounds: boolean;
  sliderBorder?: string;
  sliderTrack?: string;
  hyperDashFruit?: string;
  inputOverlayText?: string;
  songSelectActiveText?: string;
  songSelectInactiveText?: string;
  scoreFont: string;
  scoreOverlap: number;
  comboFont: string;
  comboOverlap: number;
  mania: ReadonlyMap<number, ReadonlyMap<string, string>>;
};

const knownDrawables = new Set([
  'SkinnableSprite',
  'TextElement',
  'BeatmapAttributeText',
  'PlayerName',
  'PlayerAvatar',
  'PlayerFlag',
  'PlayerTeamFlag',
  'PlayerInfo',
  'CurrentMapInfo',
  'LegacyHealthDisplay',
  'DefaultHealthDisplay',
  'ArgonHealthDisplay',
  'ArgonWedgePiece',
  'BoxElement',
  'SkinnableContainer',
  'DefaultSkinComponentsContainer',
  'LegacyRankDisplay',
  'DefaultRankDisplay',
  'LegacyAccuracyCounter',
  'DefaultAccuracyCounter',
  'ArgonAccuracyCounter',
  'TrianglesAccuracyCounter',
  'LegacyDefaultComboCounter',
  'LegacyComboCounter',
  'LegacyCatchComboCounter',
  'LegacyManiaComboCounter',
  'DefaultComboCounter',
  'ArgonComboCounter',
  'TrianglesComboCounter',
  'LegacyScoreCounter',
  'DefaultScoreCounter',
  'ArgonScoreCounter',
  'TrianglesScoreCounter',
  'LegacySongProgress',
  'DefaultSongProgress',
  'ArgonSongProgress',
  'TrianglesSongProgress',
  'SongProgress',
  'BarHitErrorMeter',
  'LegacyBarHitErrorMeter',
  'ColourHitErrorMeter',
  'ArgonUnstableRateCounter',
  'TrianglesUnstableRateCounter',
  'DefaultUnstableRateCounter',
  'UnstableRateCounter',
  'LegacyKeyCounterDisplay',
  'DefaultKeyCounterDisplay',
  'KeyCounterDisplay',
  'ArgonKeyCounterDisplay',
  'ArgonJudgementCounterDisplay',
  'JudgementCounterDisplay',
  'ArgonPerformancePointsCounter',
  'TrianglesPerformancePointsCounter',
  'BPMCounter',
  'ClicksPerSecondCounter',
]);

export function object(value: unknown): Settings {
  return value && typeof value === 'object' && !Array.isArray(value) ? (value as Settings) : {};
}

export function finite(value: unknown, fallback = 0, maximum = 4096) {
  return typeof value === 'number' && Number.isFinite(value)
    ? Math.max(-maximum, Math.min(maximum, value))
    : fallback;
}

export function string(value: unknown, limit = 240) {
  return typeof value === 'string' ? value.slice(0, limit) : '';
}

// AppleDouble sidecars carry Finder metadata even when their names end in
// .wav or .png. Require both the filename convention and the file signature.
export function isSkinSidecar(file: string, encoded: string) {
  return /(?:^|[/\\])\._/.test(file) && encoded.startsWith('AAUWBwAC');
}

export function assetName(value: string) {
  return value.replaceAll('\\', '/').trim().toLowerCase();
}

export function cssColor(input: unknown): string | undefined {
  const value = string(input, 40);
  if (/^#[0-9a-f]{6}(?:[0-9a-f]{2})?$/i.test(value)) return value;
  const parts = value.split(',').map((part) => part.trim());
  if (parts.length < 3 || parts.length > 4 || !parts.every((part) => /^\d{1,3}$/.test(part)))
    return;
  return (
    '#' + parts.map((part) => Math.min(255, Number(part)).toString(16).padStart(2, '0')).join('')
  );
}

export function readLegacy(ini: string): LegacySkin {
  const general = new Map<string, string>();
  const mania = new Map<number, ReadonlyMap<string, string>>();
  let section = new Map<string, string>();
  let type = '';

  function save() {
    if (type === 'mania') {
      const keys = Number(section.get('keys'));
      if (Number.isInteger(keys) && keys > 0 && keys <= 18) mania.set(keys, section);
    }
  }
  for (const line of ini.split(/\r?\n/)) {
    const header = /^\s*\[([^\]]+)\]/.exec(line);
    if (header) {
      save();
      type = header[1]!.toLowerCase();
      section = type === 'mania' ? new Map() : general;
      continue;
    }
    const setting = /^\s*([\w]+)\s*:\s*(.*?)\s*(?:\s\/\/.*)?$/.exec(line);
    if (setting) section.set(setting[1]!.toLowerCase(), setting[2]!);
  }
  save();
  const version = Number(general.get('version') ?? '1');
  const rate = Number(general.get('animationframerate'));
  const overlap = Number(general.get('hitcircleoverlap') ?? '-2');
  return {
    version: Number.isFinite(version) ? version : 2.7,
    frameRate: rate > 0 && rate <= 240 ? rate : 0,
    hitCircleFont: assetName(general.get('hitcircleprefix') || 'default'),
    hitCircleOverlap: finite(overlap, -2, 512),
    overlayAboveNumber:
      (general.get('hitcircleoverlayabovenumber') ?? general.get('hitcircleoverlayabovenumer')) !==
      '0',
    cursorExpand: general.get('cursorexpand') !== '0',
    cursorRotate: general.get('cursorrotate') !== '0',
    cursorCentre: general.get('cursorcentre') !== '0',
    cursorTrailRotate: general.get('cursortrailrotate') !== '0',
    sliderBallFlip: general.get('sliderballflip') !== '0',
    sliderBallTint: general.get('allowsliderballtint') === '1',
    sliderBall: cssColor(general.get('sliderball')),
    layeredSounds: general.get('layeredhitsounds') !== '0',
    sliderBorder: cssColor(general.get('sliderborder')),
    sliderTrack: cssColor(general.get('slidertrackoverride')),
    hyperDashFruit: cssColor(general.get('hyperdashfruit')),
    inputOverlayText: cssColor(general.get('inputoverlaytext')),
    songSelectActiveText: cssColor(general.get('songselectactivetext')),
    songSelectInactiveText: cssColor(general.get('songselectinactivetext')),
    scoreFont: assetName(general.get('scoreprefix') || 'score'),
    scoreOverlap: finite(Number(general.get('scoreoverlap') ?? 0), 0, 128),
    comboFont: assetName(general.get('comboprefix') || 'score'),
    comboOverlap: finite(Number(general.get('combooverlap') ?? 0), 0, 128),
    mania,
  };
}

function anchor(value: unknown): Vec {
  if (typeof value === 'string') {
    const name = value.toLowerCase();
    return [
      name.includes('right') ? 1 : name.includes('left') ? 0 : 0.5,
      name.includes('bottom') ? 1 : name.includes('top') ? 0 : 0.5,
    ];
  }
  const flags = finite(value);
  const x = flags & 56;
  const y = flags & 7;
  return [x === 32 ? 1 : x === 16 ? 0.5 : 0, y === 4 ? 1 : y === 2 ? 0.5 : 0];
}

function vector(value: unknown, fallback = 0, maximum = 4096): Vec {
  const p = object(value);
  return [finite(p.x ?? p.X, fallback, maximum), finite(p.y ?? p.Y, fallback, maximum)];
}

const topLeft: Vec = [0, 0];
const topRight: Vec = [1, 0];
const bottomLeft: Vec = [0, 1];
const bottomRight: Vec = [1, 1];
const topCentre: Vec = [0.5, 0];
const bottomCentre: Vec = [0.5, 1];

function part(name: string, at: Vec, overrides: Partial<Drawable> = {}): Drawable {
  return {
    name,
    anchor: at,
    origin: at,
    offset: [0, 0],
    scale: [1, 1],
    settings: {},
    children: [],
    rotation: 0,
    ...overrides,
  };
}

// Constructors and positioning in LegacySkin.GetDrawableComponent and the
// respective ruleset legacy transformers. Only gameplay HUD components are used.
const classicMain = [
  part('LegacyScoreCounter', topRight, { scale: [0.96, 0.96] }),
  part('LegacyAccuracyCounter', topRight, { offset: [0, 38], scale: [0.576, 0.576] }),
  part('LegacySongProgress', topRight, { offset: [-108, 55], origin: [1, 0.5] }),
  part('LegacyHealthDisplay', topLeft),
];

const argonMain = [
  part('ArgonWedgePiece', topLeft, { offset: [-50, 15], width: 380, height: 72 }),
  part('ArgonWedgePiece', topLeft, { offset: [-46, 20], width: 380, height: 72 }),
  part('ArgonScoreCounter', topLeft, { origin: topRight, offset: [250, 50] }),
  part('ArgonHealthDisplay', topLeft, {
    offset: [50, 20],
    width: 300,
    settings: { bar_height: 30, use_relative_size: false },
  }),
  part('BoxElement', topLeft, {
    offset: [0, 30],
    origin: [0, 0.5],
    width: 45,
    height: 3,
    settings: { corner_radius: 0.5 },
  }),
  part('ArgonAccuracyCounter', topRight, { offset: [-20, 20] }),
  part('ArgonSongProgress', bottomCentre, { offset: [0, -10], scale: [0.9, 1] }),
  part('ArgonKeyCounterDisplay', bottomRight, { offset: [-36, -66] }),
];

// Standalone Toolbox artwork has its own legible HUD. Imported skins use
// their native layout or base defaults, even when those layouts are empty.
const toolboxMain = [
  part('ToolboxPlaybackInfo', topLeft, { offset: [22, 21] }),
  part('ToolboxScoreCounter', topRight, { offset: [-22, 18] }),
  part('ToolboxAccuracyCounter', topRight, { offset: [-22, 59] }),
  part('ToolboxComboCounter', bottomLeft, { offset: [22, -16] }),
];

const toolboxTiming = [
  part('ToolboxBarHitErrorMeter', bottomCentre, {
    origin: [0, 0.5],
    rotation: -90,
    offset: [0, -12],
    width: 20,
    height: 320,
    settings: { label_style: 0 },
  }),
  part('ToolboxUnstableRateCounter', bottomCentre, { offset: [0, -36] }),
];

const toolboxCatch = part('ColourHitErrorMeter', bottomCentre, {
  origin: [0, 0.5],
  rotation: -90,
  offset: [0, -12],
  settings: { judgement_count: 20, judgement_spacing: 3 },
});

const toolboxHud = [
  [...toolboxMain, ...toolboxTiming],
  [...toolboxMain, ...toolboxTiming],
  [...toolboxMain, toolboxCatch],
  [...toolboxMain, ...toolboxTiming],
];

export function playbackHud(layout: LazerSkin | undefined, mode: number) {
  return layout === undefined ? toolboxHud[mode] : layout.hud[mode];
}

const trianglesMain = [
  part('DefaultScoreCounter', topCentre, { offset: [0, 30] }),
  part('DefaultAccuracyCounter', topCentre, { offset: [-125, 35], origin: topRight }),
  part('DefaultComboCounter', topCentre, { offset: [125, 35], origin: topLeft }),
  part('DefaultHealthDisplay', topLeft),
  part('DefaultSongProgress', bottomCentre),
  part('DefaultKeyCounterDisplay', bottomRight, { offset: [-10, -83] }),
];

export function hudDefaults(base: LazerSkin['base'], mode?: number) {
  const argon = base === 'argon' || base === 'argon-pro';
  const triangles = base === 'triangles';
  if (mode === undefined) return argon ? argonMain : triangles ? trianglesMain : classicMain;
  const sideMeters = [
    part('BarHitErrorMeter', [0, 0.5]),
    part('BarHitErrorMeter', [1, 0.5], { origin: [0, 0.5], scale: [-1, 1] }),
  ];
  // Catch records positioning at object time rather than a keypress offset.
  const catchMeter = part('ColourHitErrorMeter', bottomCentre, {
    origin: [0, 0.5],
    rotation: -90,
    scale: [1.7, 1.7],
    settings: { judgement_count: 28, judgement_spacing: 1.25, judgement_shape: 1 },
  });
  const meters = mode === 2 ? [catchMeter] : sideMeters;
  if (argon) {
    return [
      part('ArgonComboCounter', bottomLeft, { offset: [36, -66], scale: [1.3, 1.3] }),
      ...meters,
    ];
  }
  if (triangles) return meters;
  const timing =
    mode === 2
      ? catchMeter
      : part('LegacyBarHitErrorMeter', bottomCentre, { origin: [0, 0.5], rotation: -90 });
  if (mode === 3) return [timing];
  return [
    ...(mode === 2 ? [] : [part('LegacyDefaultComboCounter', bottomLeft, { scale: [1.28, 1.28] })]),
    ...(mode === 0 || mode === 2
      ? [part('LegacyKeyCounterDisplay', [1, 0.5], { origin: topRight, offset: [0, -64] })]
      : []),
    timing,
  ];
}

export function readLazer(
  metadata: unknown,
  hud: unknown,
  playfield: unknown,
  warnings: Set<string>,
): LazerSkin {
  const baseName = string(object(metadata).InstantiationInfo).split(',', 1)[0]?.split('.').at(-1);
  const bases: Record<string, LazerSkin['base']> = {
    LegacySkin: 'classic',
    DefaultLegacySkin: 'classic',
    ArgonSkin: 'argon',
    ArgonProSkin: 'argon-pro',
    TrianglesSkin: 'triangles',
    DefaultSkin: 'triangles',
    RetroSkin: 'retro',
  };
  const base =
    baseName && Object.hasOwn(bases, baseName)
      ? bases[baseName]!
      : baseName
        ? 'unknown'
        : 'classic';
  if (base === 'unknown') warnings.add('This lazer base skin uses Toolbox fallback visuals.');
  let count = 0;
  function components(raw: unknown, depth: number): Drawable[] {
    if (!Array.isArray(raw)) return [];
    const result: Drawable[] = [];
    for (const entry of raw) {
      if (++count > 2048 || depth > 12) {
        warnings.add('This layout exceeds the supported component depth or count.');
        break;
      }
      const d = object(entry);
      const name = string(d.Type).split(',', 1)[0]?.split('.').at(-1) ?? '';
      const children = components(d.Children, depth + 1);
      const supported = knownDrawables.has(name);
      if (!supported) {
        if (name && name !== 'SpectatorList' && name !== 'DrawableGameplayLeaderboard')
          warnings.add('Unsupported lazer component · ' + name);
        if (!children.length) continue;
      }
      result.push({
        name: supported ? name : 'SkinnableContainer',
        anchor: anchor(d.Anchor),
        origin: anchor(d.Origin),
        offset: vector(d.Position),
        scale: vector(d.Scale, 1, 100),
        rotation: finite(d.Rotation),
        width: finite(d.Width) > 0 ? finite(d.Width) : undefined,
        height: finite(d.Height) > 0 ? finite(d.Height) : undefined,
        settings: object(d.Settings),
        children,
      });
    }
    return result;
  }

  function layouts(input: unknown, isHud: boolean) {
    const data = object(input);
    const version = finite(data.Version);
    if (version > 1)
      warnings.add('This skin uses a newer lazer layout version. Known components still load.');
    const targets = Array.isArray(input) ? { global: input } : object(data.DrawableInfo);
    const explicitGlobal = Array.isArray(targets.global);
    let global = explicitGlobal ? components(targets.global, 0) : isHud ? hudDefaults(base) : [];
    const migrated =
      isHud && explicitGlobal && version < 1
        ? global.filter((d) =>
            [
              'LegacyComboCounter',
              'LegacyDefaultComboCounter',
              'DefaultComboCounter',
              'ArgonComboCounter',
            ].includes(d.name),
          )
        : [];
    if (migrated.length) global = global.filter((d) => !migrated.includes(d));
    return ['osu', 'taiko', 'fruits', 'mania'].map((mode, index) => {
      const scoped = targets[mode] ?? (mode === 'fruits' ? targets.catch : undefined);
      const hasScope = Array.isArray(scoped);
      const entries = hasScope
        ? components(scoped, 0)
        : isHud && !migrated.length
          ? hudDefaults(base, index)
          : [];
      return [...global, ...entries, ...migrated];
    });
  }
  return {
    base,
    hud: layouts(hud, true),
    hudVisible: [true, true, true, true],
    overlays: layouts(playfield, false),
  };
}
