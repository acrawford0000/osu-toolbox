// Feasibility study only. Map known first-party designs to a fresh HUD fragment.
// No filesystem access, imported overlay code, game data or sample scores.
import { designs } from '../src/counter.js';

const hud = 'osu.Game.Screens.Play.HUD.';
const boxType = 'osu.Game.Skinning.Components.BoxElement, osu.Game';
const native = {
  pp: hud + 'ArgonPerformancePointsCounter, osu.Game',
  accuracy: hud + 'ArgonAccuracyCounter, osu.Game',
  combo: hud + 'ArgonComboCounter, osu.Game',
};

export const candidates = ['needle', 'orbit', 'mono'];

// Coordinates are measured from the original canvas in counter.js. Convert
// left/top box positions and text centres to the same top-left HUD anchor.
export function study(id, left = 40, top = 100) {
  if (!candidates.includes(id)) throw new RangeError('No reviewed mapping for this design.');
  if (![left, top].every((n) => Number.isFinite(n) && Math.abs(n) <= 4096))
    throw new RangeError('Expected finite HUD offsets within ±4096.');
  const design = designs.find((d) => d.id === id);
  const global = [];
  const combo = [];
  const losses = [
    'lazer calculates the values. Results and rounding can differ from tosu.',
    'Argon controls the digits, labels and animation. Text fit is approximate.',
  ];
  function part(Type, x, y, Origin, scale, Settings) {
    return {
      Type,
      Anchor: 9,
      Origin,
      Position: { X: left + x, Y: top + y },
      Scale: { X: scale, Y: scale },
      Rotation: 0,
      UsesFixedAnchor: true,
      Settings,
      Children: [],
    };
  }
  function box(x, y, Width, Height, radius, accent_colour, opacity = 1) {
    global.push({
      ...part(boxType, x, y, 9, 1, {
        accent_colour,
        opacity,
        corner_radius: radius / Math.min(Width, Height),
      }),
      Width,
      Height,
    });
  }
  function metric(field, x, y, scale, show_label = false) {
    const target = field === 'combo' ? combo : global;
    target.push(part(native[field], x, y, 18, scale, { show_label, wireframe_opacity: 0 }));
  }
  switch (id) {
    case 'needle':
      box(0, 0, 347, 70, 14, '#10111b', 0.96);
      box(13, 14, 4, 42, 2, '#80f1d7');
      for (const x of [139, 258]) box(x, 16, 2, 38, 0, '#404251');
      metric('pp', 78, 35, 0.72, true);
      metric('accuracy', 199, 35, 0.52);
      metric('combo', 302, 35, 0.48);
      losses.push('The mint inline pp suffix becomes the native PP label.');
      break;
    case 'orbit':
      box(51, 15, 273, 104, 21, '#10111b', 0.96);
      box(1, 1, 132, 132, 66, '#171625');
      metric('pp', 67, 67, 0.8, true);
      metric('accuracy', 226, 45, 0.55, true);
      metric('combo', 226, 86, 0.54, true);
      losses.push('The changing accuracy arc is omitted. The numeric accuracy stays live.');
      break;
    case 'mono':
      metric('pp', 170, 50, 1.5, true);
      losses.push('The text shadow and inline suffix are omitted.');
      break;
  }
  // Schema v1 assigns combo to ruleset targets. Keep the four copies
  // independent so adjusting one mode cannot accidentally move another.
  const DrawableInfo = { global };
  if (combo.length) {
    for (const mode of ['osu', 'taiko', 'fruits', 'mania'])
      DrawableInfo[mode] = structuredClone(combo);
  }
  return { design, losses, fragment: { Version: 1, DrawableInfo } };
}
