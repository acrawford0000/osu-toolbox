import { hudDefaults, readLazer } from '@osu-toolbox/module-replay-viewer/skin-layout';

const skinning = 'osu.Game.Skinning.';
const playHud = 'osu.Game.Screens.Play.HUD.';
const typeNames: Record<string, string> = {
  LegacyScoreCounter: skinning + 'LegacyScoreCounter',
  LegacyAccuracyCounter: skinning + 'LegacyAccuracyCounter',
  LegacySongProgress: skinning + 'LegacySongProgress',
  LegacyHealthDisplay: skinning + 'LegacyHealthDisplay',
  LegacyDefaultComboCounter: skinning + 'LegacyDefaultComboCounter',
  LegacyKeyCounterDisplay: skinning + 'LegacyKeyCounterDisplay',
  ArgonWedgePiece: playHud + 'ArgonWedgePiece',
  ArgonScoreCounter: playHud + 'ArgonScoreCounter',
  ArgonHealthDisplay: playHud + 'ArgonHealthDisplay',
  BoxElement: skinning + 'Components.BoxElement',
  ArgonAccuracyCounter: playHud + 'ArgonAccuracyCounter',
  ArgonSongProgress: playHud + 'ArgonSongProgress',
  ArgonKeyCounterDisplay: 'osu.Game.Screens.Play.ArgonKeyCounterDisplay',
  ArgonComboCounter: playHud + 'ArgonComboCounter',
  ArgonPerformancePointsCounter: playHud + 'ArgonPerformancePointsCounter',
  BarHitErrorMeter: playHud + 'HitErrorMeters.BarHitErrorMeter',
  LegacyBarHitErrorMeter: playHud + 'HitErrorMeters.LegacyBarHitErrorMeter',
  ColourHitErrorMeter: playHud + 'HitErrorMeters.ColourHitErrorMeter',
  DefaultComboCounter: playHud + 'DefaultComboCounter',
  DefaultScoreCounter: playHud + 'DefaultScoreCounter',
  DefaultAccuracyCounter: playHud + 'DefaultAccuracyCounter',
  DefaultHealthDisplay: playHud + 'DefaultHealthDisplay',
  DefaultSongProgress: playHud + 'DefaultSongProgress',
  DefaultKeyCounterDisplay: playHud + 'DefaultKeyCounterDisplay',
  TrianglesPerformancePointsCounter: skinning + 'Triangles.TrianglesPerformancePointsCounter',
  DrawableGameplayLeaderboard: playHud + 'DrawableGameplayLeaderboard',
  SpectatorList: playHud + 'SpectatorList',
};

function flags([x, y]: [number, number]) {
  return (x === 0 ? 8 : x === 0.5 ? 16 : 32) | (y === 0 ? 1 : y === 0.5 ? 2 : 4);
}

type NativeExtras = {
  type?: string;
  origin?: number;
  scale?: [number, number];
};

function part(name: string, anchor: number, x = 0, y = 0, extras: NativeExtras = {}) {
  const [sx, sy] = extras.scale ?? [1, 1];
  return {
    Type: extras.type ?? typeNames[name] + ', osu.Game',
    Anchor: anchor,
    Origin: extras.origin ?? anchor,
    Position: { X: x, Y: y },
    Scale: { X: sx, Y: sy },
    UsesFixedAnchor: true,
    Settings: {},
    Children: [],
  };
}

// The native container also includes telemetry drawables whose data are absent
// from Replay Viewer. Preserve those instances when a user starts customizing.
function contextual(base: ReturnType<typeof readLazer>['base'], mode?: number) {
  const argon = base === 'argon' || base === 'argon-pro';
  const triangles = base === 'triangles' || base === 'unknown';
  if (mode === undefined)
    return argon ? [part('ArgonPerformancePointsCounter', 33, -20, 64, { scale: [0.8, 0.8] })] : [];
  const scoreboard = part('DrawableGameplayLeaderboard', 10, argon ? 36 : 10);
  const spectators = part('SpectatorList', 12, argon ? 36 : 10, argon ? -130 : -10);
  if (triangles)
    return [
      part('DrawableGameplayLeaderboard', 9, 40, 60),
      part('SpectatorList', 12, 10, -83),
      part('BarHitErrorMeter', 10),
      part('BarHitErrorMeter', 34, 0, 0, { scale: [-1, 1], origin: 10 }),
    ];
  return [
    scoreboard,
    spectators,
    ...(!argon && mode === 3
      ? [
          part('LegacyManiaComboCounter', 17, 0, 0, {
            type: 'osu.Game.Rulesets.Mania.Skinning.Legacy.LegacyManiaComboCounter, osu.Game.Rulesets.Mania',
            origin: 18,
          }),
        ]
      : []),
  ];
}

function trianglesHud() {
  return [
    part('DefaultComboCounter', 17, 125, 35, { origin: 9 }),
    part('DefaultScoreCounter', 17, 0, 30),
    part('DefaultAccuracyCounter', 17, -125, 35, { origin: 33 }),
    part('DefaultHealthDisplay', 9),
    part('DefaultSongProgress', 20),
    part('DefaultKeyCounterDisplay', 36, -10, -83),
    part('TrianglesPerformancePointsCounter', 17, 0, 72),
  ];
}

/** Materialize the same default transforms shown by the shared preview. Only
 * the edited container is materialized. Other modes keep their native fallbacks. */
export function inheritedDrawables(metadata: unknown, mode?: number) {
  const { base } = readLazer(metadata, undefined, undefined, new Set());
  if (base === 'triangles' || base === 'unknown')
    return mode === undefined ? trianglesHud() : contextual(base, mode);
  const drawables = hudDefaults(base, mode).map((drawable) => {
    const [x, y] = drawable.offset;
    return {
      Type: typeNames[drawable.name] + ', osu.Game',
      Position: { X: x, Y: y },
      Rotation: drawable.rotation,
      Scale: { X: drawable.scale[0], Y: drawable.scale[1] },
      Width: drawable.width,
      Height: drawable.height,
      Anchor: flags(drawable.anchor),
      Origin: flags(drawable.origin),
      UsesFixedAnchor: true,
      Settings: { ...drawable.settings },
      Children: [],
    };
  });
  return [...drawables, ...contextual(base, mode)];
}
