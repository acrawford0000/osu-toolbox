import { decodeSkinText, encodeSkinText, skinPath, type SkinAssets } from './layout-text.ts';
import { inheritedDrawables } from './layout-defaults.ts';

export type LayoutScene = 'hud' | 'playfield' | 'song-select' | 'results';
export type LayoutScope = 'global' | 'osu' | 'taiko' | 'fruits' | 'mania';
type Json = Record<string, unknown>;

const scenes: Record<LayoutScene, string> = {
  hud: 'MainHUDComponents.json',
  playfield: 'Playfield.json',
  'song-select': 'SongSelect.json',
  results: 'Results.json',
};
const modes = ['osu', 'taiko', 'fruits', 'mania'] as const;
const anchorFlags = {
  TopLeft: 9,
  TopCentre: 17,
  TopRight: 33,
  CentreLeft: 10,
  Centre: 18,
  CentreRight: 34,
  BottomLeft: 12,
  BottomCentre: 20,
  BottomRight: 36,
};
type Anchor = keyof typeof anchorFlags;
export const anchors: Anchor[] = Object.keys(anchorFlags) as Anchor[];

export type Layer = {
  /** Raw visual settings for isolated rendering. Never write through to the source. */
  readonly settings?: Readonly<Json>;
  id: string;
  parentId?: string;
  group?: boolean;
  name: string;
  x: number;
  y: number;
  scale: number;
  scaleX: number;
  scaleY: number;
  rotation: number;
  anchor: string;
  origin: string;
  width?: number;
  height?: number;
  opacity: number;
  color: string;
  text: string;
  attribute?: number;
  template?: string;
  font: number;
  textWeight: number;
  typography: boolean;
  image?: string;
  scope: LayoutScope;
  fixed: boolean;
  inherited: boolean;
  movable: boolean;
  resizableWidth: boolean;
  resizableHeight: boolean;
  canEditColor: boolean;
  canEditOpacity: boolean;
};

type LayoutEdit = Partial<Layer> | 'delete' | 'up' | 'down' | 'duplicate';
type Placement = {
  scene?: LayoutScene;
  scope?: LayoutScope;
  x?: number;
  y?: number;
};

function scopeFor(mode: number): LayoutScope {
  return modes[mode] ?? 'osu';
}

function layoutScopes(mode: number, scene: LayoutScene): LayoutScope[] {
  return scene === 'song-select' || scene === 'results' ? ['global'] : ['global', scopeFor(mode)];
}

function modeIndex(scope: LayoutScope): number | undefined {
  return scope === 'global' ? undefined : modes.indexOf(scope);
}

function object(value: unknown): value is Json {
  return !!value && typeof value === 'object' && !Array.isArray(value);
}

function finite(value: unknown, fallback: number): number {
  return typeof value === 'number' && Number.isFinite(value) ? value : fallback;
}

function string(value: unknown, fallback = ''): string {
  return typeof value === 'string' ? value : fallback;
}

function clamp(value: unknown, fallback: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, finite(value, fallback)));
}

function vector(raw: unknown, fallback: number): [number, number] {
  const data = object(raw) ? raw : {};
  return [finite(data.X ?? data.x, fallback), finite(data.Y ?? data.y, fallback)];
}

function writeVector(raw: unknown, x: number, y: number): Json {
  const data = object(raw) ? { ...raw } : {};
  const first = Object.hasOwn(data, 'x') && !Object.hasOwn(data, 'X') ? 'x' : 'X';
  const second = Object.hasOwn(data, 'y') && !Object.hasOwn(data, 'Y') ? 'y' : 'Y';
  data[first] = x;
  data[second] = y;
  return data;
}

function anchorKey(value: unknown): Anchor {
  return (
    anchors.find((anchor) =>
      typeof value === 'number' ? anchorFlags[anchor] === value : anchor.toLowerCase() === value,
    ) ?? 'TopLeft'
  );
}

function anchorValue(value: unknown): number {
  return anchorFlags[anchorKey(typeof value === 'string' ? value.toLowerCase() : value)];
}

/** Get the fraction of the attached container where the anchor is placed. */
export function anchorPoint(anchor: string): [number, number] {
  const flags = anchorValue(anchor);
  return [flags & 32 ? 1 : flags & 16 ? 0.5 : 0, flags & 4 ? 1 : flags & 2 ? 0.5 : 0];
}

function drawableName(drawable: Json): string {
  return string(drawable.Type).split(',', 1)[0]?.split('.').at(-1) || 'Unknown element';
}

function colorValue(raw: unknown): string {
  const value = string(raw).trim();
  if (/^#[0-9a-f]{6}(?:[0-9a-f]{2})?$/i.test(value)) return value;
  const channels = value.split(',').map((channel) => channel.trim());
  if (
    (channels.length === 3 || channels.length === 4) &&
    channels.every((channel) => /^\d{1,3}$/.test(channel) && Number(channel) <= 255)
  )
    return '#' + channels.map((channel) => Number(channel).toString(16).padStart(2, '0')).join('');
  return '#ffffff';
}

function readMetadata(files: SkinAssets): unknown {
  const key = skinPath(files, 'skininfo.json');
  if (!key) return undefined;
  try {
    return JSON.parse(decodeSkinText(files[key]!));
  } catch {
    return undefined;
  }
}

function readLayout(files: SkinAssets, scene: LayoutScene) {
  const key = skinPath(files, scenes[scene]) ?? scenes[scene];
  const encoded = files[key];
  if (encoded === undefined) return { key, root: { Version: 1 }, entries: {} as Json };
  try {
    // Version zero was stored as an unwrapped array. Preserve its version so
    // lazer can still migrate old global combo counters to ruleset scopes.
    const value: unknown = JSON.parse(decodeSkinText(encoded));
    if (Array.isArray(value))
      return { key, root: { Version: 0 }, entries: { global: value } as Json };
    if (object(value) && object(value.DrawableInfo))
      return { key, root: value, entries: value.DrawableInfo };
  } catch {
    // Use the same repair prompt for malformed JSON or unsupported encoding.
  }
  throw Error('This skin layout could not be read. Repair or replace its JSON before editing.');
}

function source(entries: Json, scope: LayoutScope): string {
  if (scope === 'fruits' && !Object.hasOwn(entries, scope) && Array.isArray(entries.catch))
    return 'catch';
  return scope;
}

function sequence(
  files: SkinAssets,
  scene: LayoutScene,
  entries: Json,
  scope: LayoutScope,
): {
  draws: unknown[];
  inherited: boolean;
} {
  const raw = entries[source(entries, scope)];
  if (Array.isArray(raw)) return { draws: raw, inherited: false };
  return {
    draws: scene === 'hud' ? inheritedDrawables(readMetadata(files), modeIndex(scope)) : [],
    inherited: true,
  };
}

function saveLayout(
  files: SkinAssets,
  data: ReturnType<typeof readLayout>,
  scope: LayoutScope,
  draws: unknown[],
) {
  const key = source(data.entries, scope);
  return writeLayout(files, data, { ...data.entries, [key]: draws });
}

function writeLayout(files: SkinAssets, data: ReturnType<typeof readLayout>, entries: Json) {
  const result = { ...data.root, DrawableInfo: entries };
  return {
    ...files,
    [data.key]: encodeSkinText(JSON.stringify(result, null, 2) + '\n', files[data.key]),
  };
}

/** Read native element transforms while keeping original records in the draft. */
export function layers(files: SkinAssets, mode: number, scene: LayoutScene = 'hud'): Layer[] {
  let data: ReturnType<typeof readLayout>;
  try {
    data = readLayout(files, scene);
  } catch {
    return [];
  }
  const result: Layer[] = [];
  function collect(
    draws: unknown[],
    scope: LayoutScope,
    inherited: boolean,
    prefix: string,
    depth: number,
    parentId?: string,
  ) {
    if (depth > 12) return;
    for (const [i, value] of draws.entries()) {
      if (result.length >= 4096) return;
      if (!object(value)) continue;
      const name =
        value.Type === counterType ? string(value.CounterName) + ' PP' : drawableName(value);
      const id = prefix + i;
      const settings = object(value.Settings) ? value.Settings : {};
      const [x, y] = vector(value.Position, 0);
      const [scaleX, scaleY] = vector(value.Scale, 1);
      result.push({
        id,
        name,
        settings,
        x,
        y,
        scale: scaleX,
        scaleX,
        scaleY,
        rotation: finite(value.Rotation, 0),
        anchor: anchorKey(
          typeof value.Anchor === 'string' ? value.Anchor.toLowerCase() : value.Anchor,
        ),
        origin: anchorKey(
          typeof value.Origin === 'string' ? value.Origin.toLowerCase() : value.Origin,
        ),
        width: finite(value.Width, 0) || undefined,
        height: finite(value.Height, 0) || undefined,
        opacity: clamp(settings.opacity, 1, 0.01, 1),
        color: colorValue(settings.text_colour ?? settings.accent_colour),
        text: string(settings.text),
        ...(name === 'BeatmapAttributeText'
          ? {
              attribute: Math.trunc(clamp(settings.attribute, 4, 0, 13)),
              template:
                typeof settings.template === 'string'
                  ? settings.template.slice(0, 1024)
                  : '{Label}: {Value}',
            }
          : {}),
        font: clamp(settings.font, 1, 0, 3),
        textWeight: clamp(settings.text_weight, 400, 300, 900),
        typography: fontAdjustable.has(name),
        image: string(settings.sprite_name) || undefined,
        fixed: value.UsesFixedAnchor === true,
        movable: name !== 'ArgonResultsFooter',
        group: isGroup(value),
        resizableWidth: !isGroup(value) && canResizeWidth(name, value),
        resizableHeight: !isGroup(value) && canResizeHeight(name, value),
        canEditColor: Object.hasOwn(colorSettings, name),
        canEditOpacity: opacitySettings.has(name),
        scope,
        inherited,
        parentId,
      });
      if (Array.isArray(value.Children))
        collect(value.Children, scope, inherited, id + '.', depth + 1, id);
    }
  }
  for (const scope of layoutScopes(mode, scene)) {
    const dataScope = sequence(files, scene, data.entries, scope);
    collect(dataScope.draws, scope, dataScope.inherited, scope + ':', 0);
  }
  return result;
}

const colorSettings: Record<string, string> = {
  BoxElement: 'accent_colour',
  ArgonWedgePiece: 'accent_colour',
  DefaultSongProgress: 'accent_colour',
  ArgonSongProgress: 'accent_colour',
  TextElement: 'text_colour',
  BeatmapAttributeText: 'text_colour',
};
const opacitySettings = new Set(['BoxElement', 'SkinnableSprite']);
const fontAdjustable = new Set(['TextElement', 'BeatmapAttributeText', 'ScoreAttributeText']);

function canResizeWidth(name: string, value: Json): boolean {
  // Relative progress and health widths are fractions of a parent. Resize by scale
  // rather than writing a pixel count over the source fraction.
  if (
    (name.endsWith('SongProgress') ||
      name === 'DefaultHealthDisplay' ||
      name === 'ArgonHealthDisplay') &&
    (!object(value.Settings) || value.Settings.use_relative_size !== false)
  )
    return false;
  if (
    name === 'SkinnableSprite' ||
    name.endsWith('Text') ||
    name === 'TextElement' ||
    name === 'PlayerName'
  )
    return false;
  return (
    ['BoxElement', 'ArgonWedgePiece', 'ArgonHealthDisplay'].includes(name) ||
    typeof value.Width === 'number'
  );
}

function canResizeHeight(name: string, value: Json): boolean {
  if (
    name === 'SkinnableSprite' ||
    name.endsWith('Text') ||
    name === 'TextElement' ||
    name === 'ArgonHealthDisplay' ||
    name === 'DefaultHealthDisplay' ||
    name.endsWith('SongProgress')
  )
    return false;
  return ['BoxElement', 'ArgonWedgePiece'].includes(name) || typeof value.Height === 'number';
}

function applyPatch(raw: Json, patch: Partial<Layer>): Json {
  const result = { ...raw };
  const name = drawableName(raw);
  if (name !== 'ArgonResultsFooter') {
    if (patch.x !== undefined || patch.y !== undefined) {
      const [x, y] = vector(raw.Position, 0);
      result.Position = writeVector(
        raw.Position,
        patch.x === undefined ? x : clamp(patch.x, x, -4096, 4096),
        patch.y === undefined ? y : clamp(patch.y, y, -4096, 4096),
      );
    }
    if (patch.scale !== undefined || patch.scaleX !== undefined || patch.scaleY !== undefined) {
      const [x, y] = vector(raw.Scale, 1);
      const nextX = patch.scaleX ?? patch.scale;
      const nextY = patch.scaleY ?? patch.scale;
      result.Scale = writeVector(
        raw.Scale,
        nextX === undefined ? x : clamp(nextX, x, -100, 100),
        nextY === undefined ? y : clamp(nextY, y, -100, 100),
      );
    }
    if (patch.rotation !== undefined) result.Rotation = clamp(patch.rotation, 0, -360, 360);
    if (Object.hasOwn(patch, 'width') && canResizeWidth(name, raw))
      result.Width = patch.width === undefined ? null : clamp(patch.width, 1, 1, 4096);
    if (Object.hasOwn(patch, 'height') && canResizeHeight(name, raw))
      result.Height = patch.height === undefined ? null : clamp(patch.height, 1, 1, 4096);
  }
  if (patch.anchor !== undefined) result.Anchor = anchorValue(patch.anchor);
  if (patch.origin !== undefined) result.Origin = anchorValue(patch.origin);
  if (patch.fixed !== undefined) result.UsesFixedAnchor = patch.fixed;
  const settings = object(raw.Settings) ? { ...raw.Settings } : {};
  if (patch.opacity !== undefined && opacitySettings.has(name))
    settings.opacity = clamp(patch.opacity, 1, 0.01, 1);
  const colorName = Object.hasOwn(colorSettings, name) ? colorSettings[name] : undefined;
  if (patch.color !== undefined && colorName) settings[colorName] = colorValue(patch.color);
  if (name === 'BeatmapAttributeText') {
    if (patch.attribute !== undefined)
      settings.attribute = Math.trunc(clamp(patch.attribute, 4, 0, 13));
    if (patch.template !== undefined) settings.template = patch.template.slice(0, 1024);
  }
  if (patch.text !== undefined && name === 'TextElement') settings.text = patch.text.slice(0, 1024);
  if (fontAdjustable.has(name)) {
    if (patch.font !== undefined) settings.font = Math.round(clamp(patch.font, 1, 0, 3));
    if (patch.textWeight !== undefined) {
      const face = settings.font ?? 1;
      const weight = patch.textWeight;
      settings.text_weight = (face === 0 ? [300, 700, 900] : [300, 400, 600, 700]).includes(weight)
        ? weight
        : face === 0
          ? 700
          : 400;
    }
  }
  if (patch.image !== undefined && name === 'SkinnableSprite')
    settings.sprite_name = patch.image.slice(0, 1024);
  if (Object.keys(settings).length > 0 || Object.hasOwn(raw, 'Settings'))
    result.Settings = settings;
  return result;
}

function edit(
  draws: unknown[],
  indices: number[],
  patch: LayoutEdit,
  depth = 0,
): unknown[] | undefined {
  const index = indices[depth];
  if (index === undefined) return;
  const entry = draws[index];
  if (!object(entry)) return;
  const result = draws.slice();
  if (indices.length > depth + 1) {
    if (!Array.isArray(entry.Children)) return;
    const children = edit(entry.Children, indices, patch, depth + 1);
    if (!children) return;
    result[index] = { ...entry, Children: children };
  } else if (patch === 'delete') result.splice(index, 1);
  else if (patch === 'duplicate') result.splice(index + 1, 0, entry);
  else if (patch === 'up' || patch === 'down') {
    const neighbor = index + (patch === 'up' ? -1 : 1);
    if (neighbor < 0 || neighbor >= draws.length) return;
    [result[neighbor], result[index]] = [entry, result[neighbor]];
  } else result[index] = applyPatch(entry, patch);
  return result;
}

function layerAddress(
  mode: number,
  id: string,
): { scope: LayoutScope; indices: number[] } | undefined {
  const match = /^(global|osu|taiko|fruits|mania):(\d+(?:\.\d+)*)$/.exec(id);
  if (!match || (match[1] !== 'global' && match[1] !== scopeFor(mode))) return;
  const indices = match[2]!.split('.').map(Number);
  if (indices.length <= 13) return { scope: match[1] as LayoutScope, indices };
}

/** Edit a single element or move it within its attachment. Untouched scopes and
 * unknown properties stay in the serialized document. */
export function changeLayer(
  files: SkinAssets,
  mode: number,
  id: string,
  patch: LayoutEdit,
  scene: LayoutScene = 'hud',
): SkinAssets {
  const data = readLayout(files, scene);
  const address = layerAddress(mode, id);
  if (!address) return files;
  const { scope, indices } = address;
  const { draws } = sequence(files, scene, data.entries, scope);
  const result = edit(draws, indices, patch);
  return result ? saveLayout(files, data, scope, result) : files;
}

const spriteType = 'osu.Game.Skinning.SkinnableSprite, osu.Game';
const typePattern =
  /^osu\.Game(?:\.[A-Za-z0-9_]+)+, osu\.Game(?:\.Rulesets\.(?:Osu|Mania|Catch|Taiko))?$/;

/** Insert a catalog element or a user image into a native layout. */
export function addLayer(
  files: SkinAssets,
  mode: number,
  name: string,
  type?: string,
  image?: string,
  placement: LayoutScene | Placement = {},
): SkinAssets {
  const options = typeof placement === 'string' ? { scene: placement } : placement;
  const scene = options.scene ?? 'hud';
  const scope = options.scope ?? (scene === 'playfield' ? scopeFor(mode) : 'global');
  if (scope !== 'global' && scope !== scopeFor(mode))
    throw Error('Choose this layer’s game mode first.');
  const candidate = type ?? (name === 'SkinnableSprite' || image ? spriteType : undefined);
  if (!candidate || !typePattern.test(candidate))
    throw Error('Choose a supported lazer element from the library.');
  if (!candidate.startsWith('osu.Game.Skinning.SkinnableSprite,') && image)
    throw Error('Images use the skinnable sprite element.');
  // Scene-specific ruleset elements require their own mode container.
  const ruleset = candidate.split(', ')[1]?.split('.').at(-1);
  const onlyMode = ['Osu', 'Taiko', 'Catch', 'Mania'].indexOf(ruleset ?? '');
  if (onlyMode >= 0 && scope !== scopeFor(onlyMode))
    throw Error('This element requires its game mode’s layer.');
  const data = readLayout(files, scene);
  const { draws } = sequence(files, scene, data.entries, scope);
  if (draws.length >= 2048) throw Error('This skin layer contains too many elements.');
  const value = drawable(candidate);
  const patch: Partial<Layer> = { x: options.x ?? 0, y: options.y ?? 0 };
  if (image !== undefined) patch.image = image;
  if (name === 'BoxElement') {
    patch.width = 160;
    patch.height = 48;
  }
  return saveLayout(files, data, scope, [...draws, applyPatch(value, patch)]);
}

function drawable(type: string): Json {
  return {
    Type: type,
    Position: { X: 0, Y: 0 },
    Rotation: 0,
    Scale: { X: 1, Y: 1 },
    Anchor: 18,
    Origin: 18,
    UsesFixedAnchor: true,
    Settings: {},
    Children: [],
  };
}

export const hudGroups = ['Player Info', 'Current Map Info'] as const;
type Group = (typeof hudGroups)[number];

export type CounterGroup = {
  id: string;
  name: string;
  width: number;
  height: number;
  children: Record<string, unknown>[];
  losses: string[];
};

// The reader already understands the SkinnableContainer suffix. Keep the
// Studio-specific namespace until export so users can reposition one unit.
const counterType = 'Studio.PPCounter.SkinnableContainer';
const comboType = 'osu.Game.Screens.Play.HUD.ArgonComboCounter, osu.Game';
function validateCounterScopes(data: ReturnType<typeof readLayout>) {
  if (data.root.Version !== undefined && data.root.Version !== 0 && data.root.Version !== 1)
    throw Error('Unsupported HUD version.');
  for (const key of ['global', ...modes, 'catch']) {
    if (Object.hasOwn(data.entries, key) && !Array.isArray(data.entries[key]))
      throw Error('Repair the ' + key + ' HUD before adding a counter.');
  }
}

// readLazer shares a single component budget across HUD, rulesets and playfield.
// Check both representations because export expands each combo into four layers.
function checkCounterBudget(files: SkinAssets) {
  let remaining = 2048;
  function count(values: unknown, depth = 0) {
    if (!Array.isArray(values)) return;
    for (const item of values) {
      if (--remaining < 0 || depth > 12)
        throw Error('This layout contains too many elements to add a counter.');
      if (object(item)) count(item.Children, depth + 1);
    }
  }
  for (const scene of ['hud', 'playfield'] as const) {
    const { entries } = readLayout(files, scene);
    count(entries.global);
    for (const mode of modes) count(entries[source(entries, mode)]);
  }
}

export function addCounterGroup(files: SkinAssets, group: CounterGroup) {
  const data = readLayout(files, 'hud');
  validateCounterScopes(data);
  const { draws } = sequence(files, 'hud', data.entries, 'global');
  const count = draws.filter((d) => object(d) && d.Type === counterType).length;
  const parent = {
    ...drawable(counterType),
    CounterName: group.name,
    CounterId: group.id,
    Anchor: 9,
    Origin: 9,
    Position: { X: 40 + (count % 5) * 28, Y: 100 + (count % 5) * 36 },
    Width: group.width,
    Height: group.height,
    Children: group.children,
  };
  const next = saveLayout(files, data, 'global', [...draws, parent]);
  checkCounterBudget(next);
  checkCounterBudget(exportHud(next));
  return {
    files: next,
    id: 'global:' + draws.length,
  };
}

function isGroup(value: Json) {
  return (
    value.Type === counterType ||
    value.Type === 'Studio.PlayerInfo' ||
    value.Type === 'Studio.CurrentMapInfo'
  );
}

/** A Studio-only transform keeps the native children editable as a unit. */
export function addGroup(files: SkinAssets, title: Group) {
  const data = readLayout(files, 'hud');
  if (Object.hasOwn(data.entries, 'global') && !Array.isArray(data.entries.global))
    throw Error('Repair the global HUD before adding a group.');
  const { draws } = sequence(files, 'hud', data.entries, 'global');
  const player = title === 'Player Info';
  const type = player ? 'Studio.PlayerInfo' : 'Studio.CurrentMapInfo';
  const width = player ? 340 : 440;
  const height = player ? 64 : 118;
  const n = draws.filter((d) => object(d) && d.Type === type).length;
  const item = (name: string, x: number, y: number, scale = 1, patch: Partial<Layer> = {}) => {
    const ns = name.endsWith('Flag') ? 'Screens.Play.HUD' : 'Skinning.Components';
    const base = drawable('osu.Game.' + ns + '.' + name + ', osu.Game');
    if (name === 'PlayerName') base.Width = 218;
    if (name === 'PlayerTeamFlag') {
      base.Width = 48;
      base.Height = 24;
    }
    if (name === 'BeatmapAttributeText') {
      const fullRow = patch.attribute === 5 || patch.attribute === 7;
      base.Width = Math.floor((fullRow ? width - 32 : 126) / scale);
    }
    return applyPatch(base, {
      anchor: 'TopLeft',
      origin: 'TopLeft',
      x,
      y,
      scale,
      ...patch,
    });
  };
  const field = (attribute: number, template: string, x: number, y: number, scale = 0.7) =>
    item('BeatmapAttributeText', x, y, scale, {
      attribute,
      template,
      textWeight: attribute === 5 ? 700 : 400,
    });
  const children = [
    item('BoxElement', 0, 0, 1, { width, height, color: '#0b1424', opacity: 0.86 }),
    ...(player
      ? [
          item('PlayerFlag', 14, 17),
          item('PlayerName', 68, 18, 0.9),
          item('PlayerTeamFlag', 276, 20),
        ]
      : [
          field(5, '{Title}', 16, 10, 0.88),
          field(7, '{DifficultyName}', 16, 46),
          field(4, '★ {StarRating}', 16, 82),
          field(9, '{Length}', 162, 82),
          field(2, 'OD {Accuracy}', 298, 82),
        ]),
  ];
  if (draws.length + children.length + 1 > 2048)
    throw Error('This HUD contains too many elements.');
  const group = {
    ...applyPatch(drawable(type), {
      anchor: 'TopLeft',
      origin: 'TopLeft',
      x: 24 + (n % 5) * 24,
      y: (player ? 102 : 190) + (n % 5) * 24,
    }),
    Width: width,
    Height: height,
    Children: children,
  };
  return {
    files: saveLayout(files, data, 'global', [...draws, group]),
    id: 'global:' + draws.length,
  };
}

// Lazer constructs individual components. Bake the group's transform into each
// child in paint order, leaving unrelated native containers and scopes alone.
export function exportHud(files: SkinAssets) {
  let data: ReturnType<typeof readLayout>;
  try {
    data = readLayout(files, 'hud');
  } catch {
    return files;
  }
  const draws = data.entries.global;
  if (!Array.isArray(draws) || !draws.some((d) => object(d) && isGroup(d))) return files;
  const scoped: Json[] = [];
  const result = draws.flatMap((group) => {
    if (!object(group) || !isGroup(group)) return [group];
    if (!Array.isArray(group.Children)) throw Error('Repair the HUD group before exporting.');
    const [x, y] = vector(group.Position, 0);
    const [sx, sy] = vector(group.Scale, 1);
    const [ox, oy] = anchorPoint(anchorKey(group.Origin));
    const rotation = finite(group.Rotation, 0);
    const radians = (rotation * Math.PI) / 180;
    return group.Children.flatMap((child: Json) => {
      const [ax, ay] = anchorPoint(anchorKey(child.Anchor));
      const [cx, cy] = vector(child.Position, 0);
      const [scaleX, scaleY] = vector(child.Scale, 1);
      const dx = (cx + (ax - ox) * finite(group.Width, 0)) * sx;
      const dy = (cy + (ay - oy) * finite(group.Height, 0)) * sy;
      // Lazer auto-sizes these two text components. Their width only limits
      // preview text in Studio, and is not a native resize setting.
      const native = { ...child };
      if (['PlayerName', 'BeatmapAttributeText'].includes(drawableName(child))) delete native.Width;
      const layer = {
        ...native,
        Anchor: group.Anchor,
        UsesFixedAnchor: group.UsesFixedAnchor,
        Position: {
          X: x + dx * Math.cos(radians) - dy * Math.sin(radians),
          Y: y + dx * Math.sin(radians) + dy * Math.cos(radians),
        },
        Scale: { X: scaleX * sx, Y: scaleY * sy },
        Rotation: rotation + finite(child.Rotation, 0),
      };
      // In v0 lazer migrates global combo counters itself. In v1 they
      // belong to each mode, even though Studio edits just one child.
      if (group.Type === counterType && child.Type === comboType && data.root.Version === 1) {
        scoped.push(layer);
        return [];
      }
      return [layer];
    });
  });
  if (!scoped.length) return saveLayout(files, data, 'global', result);
  validateCounterScopes(data);
  const entries: Json = { ...data.entries, global: result };
  for (const mode of modes) {
    const key = source(data.entries, mode);
    const { draws: existing } = sequence(files, 'hud', data.entries, mode);
    entries[key] = [...existing, ...scoped];
  }
  return writeLayout(files, data, entries);
}

function layerBranch(draws: unknown[], indices: number[], depth = 0): Json | undefined {
  const layer = draws[indices[depth]!];
  if (!object(layer)) return;
  if (depth + 1 === indices.length) return layer;
  // Copy only the selected branch. The ancestors carry the local coordinates
  // and transforms needed to place an element inside a native container.
  if (!Array.isArray(layer.Children)) return;
  const child = layerBranch(layer.Children, indices, depth + 1);
  if (child) return { ...layer, Children: [child] };
}

function mapSpriteReferences(groups: unknown[][], map: (name: string) => string) {
  let count = 0;
  function visit(node: Json, depth: number): Json {
    if (++count > 4096 || depth > 12) throw Error('This layer contains too many nested elements.');
    const settings = node.Settings;
    const image = object(settings) ? string(settings.sprite_name) : '';
    const next = image.trim() && map(image);
    const result =
      next && next !== image
        ? { ...node, Settings: { ...(settings as Json), sprite_name: next } }
        : node;
    if (!Array.isArray(node.Children)) return result;
    const previous = node.Children;
    const children = previous.map((child) => (object(child) ? visit(child, depth + 1) : child));
    return children.some((child, i) => child !== previous[i])
      ? { ...result, Children: children }
      : result;
  }
  return groups.map((group) => group.map((layer) => (object(layer) ? visit(layer, 0) : layer)));
}

const spriteSuffix = /\.(?:png|jpe?g|webp)$/i;
const pathKey = (name: string) => name.replaceAll('\\', '/').normalize().toLowerCase();
const spriteStem = (name: string) => pathKey(name).replace(spriteSuffix, '').replace(/@2x$/i, '');

function spritesByName(files: SkinAssets) {
  const groups = new Map<string, string[]>();
  const register = (stem: string, file: string) => {
    const group = groups.get(stem);
    if (group) group.push(file);
    else groups.set(stem, [file]);
  };
  for (const file of Object.keys(files)) {
    if (!spriteSuffix.test(file)) continue;
    const stem = spriteStem(file);
    register(stem, file);
    // Native sprite animation uses a base name plus numbered frames. Keep
    // both the static texture and all SD/HD frames available to the copy.
    const sequence = /^(.*)-\d{1,4}$/.exec(stem);
    if (sequence) register(sequence[1]!, file);
  }
  return groups;
}

function claimedPaths(names: Iterable<string>) {
  const paths = new Map<string, { name: string; file: boolean }>();
  for (const name of names) {
    paths.set(pathKey(name), { name, file: true });
    for (let i = name.indexOf('/'); i !== -1; i = name.indexOf('/', i + 1)) {
      const parent = name.slice(0, i);
      const key = pathKey(parent);
      if (!paths.has(key)) paths.set(key, { name: parent, file: false });
    }
  }
  return paths;
}

function pathClashes(
  name: string,
  data: string,
  existing: SkinAssets,
  paths: ReturnType<typeof claimedPaths>,
): boolean {
  const claim = paths.get(pathKey(name));
  if (claim && (!claim.file || claim.name !== name || existing[claim.name] !== data)) return true;
  for (let i = name.indexOf('/'); i !== -1; i = name.indexOf('/', i + 1)) {
    const parent = name.slice(0, i);
    const current = paths.get(pathKey(parent));
    if (current && (current.file || current.name !== parent)) return true;
  }
  return false;
}

/** Copy a native HUD layer with its original drawable settings and image variants. */
export function copyLayer(
  files: SkinAssets,
  donor: SkinAssets,
  mode: number,
  id: string,
): SkinAssets {
  const address = layerAddress(mode, id);
  if (!address) throw Error('Choose a layer in this game mode first.');
  const { scope, indices } = address;
  const source = readLayout(donor, 'hud');
  const layer = layerBranch(sequence(donor, 'hud', source.entries, scope).draws, indices);
  if (!layer) throw Error('This layer is no longer available in the source skin.');
  const target = readLayout(files, 'hud');
  const { draws } = sequence(files, 'hud', target.entries, scope);
  if (draws.length >= 2048) throw Error('This skin layer contains too many elements.');

  const { merged, copies } = copyDrawables(files, donor, [[layer]]);
  return saveLayout(merged, target, scope, [...draws, ...copies[0]!]);
}

// Resolve every scope together so shared sprite families get the same name
// even if the collision is discovered in the last nested group.
function copyDrawables(files: SkinAssets, donor: SkinAssets, groups: unknown[][]) {
  const incomingSprites = spritesByName(donor);
  const existingSprites = spritesByName(files);
  const existingPaths = claimedPaths(Object.keys(files));
  const assets = new Set<string>();
  const references = new Set<string>();
  let needsFolder = false;
  mapSpriteReferences(groups, (reference) => {
    const stem = spriteStem(reference.trim());
    const incoming = incomingSprites.get(stem);
    const existing = existingSprites.get(stem);
    if (!incoming) {
      // Lazer may inherit this name from a base skin. Avoid silently binding
      // the copied element to unrelated artwork already in the destination.
      if (existing?.length)
        throw Error('This layer references an image missing from the source skin.');
      return reference;
    }
    if (references.has(reference)) return reference;
    references.add(reference);
    for (const file of incoming) {
      if (
        file.split('/').some((part) => !part || part.endsWith('.') || part.endsWith(' ')) ||
        /[<>:"\\|?*\u0000-\u001f\u007f]/u.test(file)
      )
        throw Error('This layer references an image with an invalid file name.');
      if (pathClashes(file, donor[file]!, files, existingPaths)) needsFolder = true;
      assets.add(file);
    }
    // An unrelated existing HD or animated variant could take precedence over
    // a newly copied SD file. Isolate the whole family in that case.
    if (existing?.some((file) => !incoming.includes(file))) needsFolder = true;
    return reference;
  });
  let prefix = '';
  if (needsFolder) {
    for (let suffix = 1; ; suffix++) {
      prefix = 'Studio Art ' + suffix + '/';
      if (!existingPaths.has('studio art ' + suffix)) break;
      // Reapplying the same layout should reuse its isolated art. An extra
      // animation frame or density in that folder makes it a different family.
      if (
        [...assets].every((file) => files[prefix + file] === donor[file]) &&
        [...references].every((name) =>
          existingSprites
            .get(spriteStem(prefix + name.trim()))
            ?.every((file) => assets.has(file.slice(prefix.length))),
        )
      )
        break;
    }
  }
  const copiedPaths = claimedPaths(assets);
  const merged = { ...files };
  for (const file of assets) {
    if (pathClashes(file, donor[file]!, donor, copiedPaths))
      throw Error('The source layout contains conflicting image paths. Rename the files first.');
    if ((prefix + file).length > 1024) throw Error('This layer’s image path is too long to copy.');
    merged[prefix + file] = donor[file]!;
  }
  const copies = prefix
    ? mapSpriteReferences(groups, (reference) =>
        references.has(reference) ? prefix + reference.trim().replaceAll('\\', '/') : reference,
      )
    : groups;
  return { merged, copies };
}

/** Freeze the visible native scopes, including inherited HUD elements, without
 * carrying over the source skin's metadata, other layouts or unrelated art. */
export function captureLayout(files: SkinAssets, mode: number, scene: LayoutScene): SkinAssets {
  if (!modes[mode]) throw Error('Choose a supported game mode.');
  const data = readLayout(files, scene);
  const scopes = layoutScopes(mode, scene);
  const groups = scopes.map((scope) => {
    const raw = data.entries[source(data.entries, scope)];
    if (raw !== undefined && !Array.isArray(raw))
      throw Error('Repair the selected layout before saving a preset.');
    return sequence(files, scene, data.entries, scope).draws;
  });
  if (groups.every((group) => !group.length)) throw Error('Add a layer before saving a layout.');
  const { merged, copies } = copyDrawables({}, files, groups);
  const entries = Object.fromEntries(scopes.map((scope, i) => [scope, copies[i]]));
  const preset = { key: scenes[scene], root: { Version: data.root.Version ?? 1 }, entries };
  return writeLayout(merged, preset, entries);
}

/** Replace only the chosen scene's global and applicable mode scopes. */
export function applyLayout(
  files: SkinAssets,
  presetFiles: SkinAssets,
  mode: number,
  scene: LayoutScene,
): SkinAssets {
  if (!modes[mode]) throw Error('Choose a supported game mode.');
  const preset = readLayout(presetFiles, scene);
  const target = readLayout(files, scene);
  const scopes = layoutScopes(mode, scene);
  const groups = scopes.map((scope) => {
    const group = preset.entries[source(preset.entries, scope)];
    if (!Array.isArray(group)) throw Error('Choose a layout for this scene and game mode.');
    return group;
  });
  const { merged, copies } = copyDrawables(files, presetFiles, groups);
  const entries = { ...target.entries };
  for (const [i, scope] of scopes.entries()) entries[source(target.entries, scope)] = copies[i];
  return writeLayout(merged, target, entries);
}

/** Preview an absent HUD scope without replacing the draft's implicit layout. */
export function previewLayout(files: SkinAssets, mode: number): SkinAssets {
  let projection = files;
  for (const scope of ['global', scopeFor(mode)] as const) {
    try {
      const data = readLayout(projection, 'hud');
      // Keep the shared renderer's legacy layout migration in charge when it
      // encounters a version-zero list.
      if (data.root.Version === 0) return files;
      const candidate = sequence(projection, 'hud', data.entries, scope);
      if (candidate.inherited) projection = saveLayout(projection, data, scope, candidate.draws);
    } catch {
      return files;
    }
  }
  return projection;
}

/** The legacy art base is also a native editable lazer skin. */
export function newLazer(name: string): SkinAssets {
  const title =
    name
      .replace(/[\r\n\u0000-\u001f]/g, ' ')
      .trim()
      .slice(0, 128) || 'New skin';
  return {
    'skin.ini': encodeSkinText('[General]\nName: ' + title + '\nAuthor: \nVersion: latest\n'),
    'skininfo.json': encodeSkinText(
      JSON.stringify(
        {
          Name: title,
          Creator: '',
          InstantiationInfo: 'osu.Game.Skinning.LegacySkin, osu.Game',
        },
        null,
        2,
      ) + '\n',
    ),
  };
}
