// First-party mappings for Studio. Keep measurements in sync with counter.js.
// No filesystem access, imported overlay code, game data or sample scores.
import { designs, recipes } from './counter.js';

const hud = 'osu.Game.Screens.Play.HUD.';
const boxType = 'osu.Game.Skinning.Components.BoxElement, osu.Game';
const native = {
  pp: hud + 'ArgonPerformancePointsCounter, osu.Game',
  accuracy: hud + 'ArgonAccuracyCounter, osu.Game',
  combo: hud + 'ArgonComboCounter, osu.Game',
};

export const candidates = designs.map((d) => d.id);

// Coordinates are measured from the original canvas in counter.js. Convert
// left/top box positions and text centres to the same top-left HUD anchor.
export function study(id, left = 40, top = 100) {
  if (!designs.some((d) => d.id === id))
    throw new RangeError('No reviewed mapping for this design.');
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
    default: {
      const r = recipes.find((item) => item.id === id);
      if (!r) throw Error('Unknown palette.');
      box(0, 0, 360, 108, 10, r.color);
      box(0, 0, 360, 4, 1, r.text);
      metric('pp', 72, 54, 0.72, true);
      metric('accuracy', 186, 54, 0.47, true);
      metric('combo', 294, 54, 0.47, true);
      losses.push(
        'Native counters keep the three values and palette. Window borders, blossoms and animated triangles are omitted.',
      );
      break;
    }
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
    case 'delta':
      box(0, 12, 340, 87, 12, '#151728');
      box(0, 12, 340, 5, 2, '#b9b2ff');
      metric('pp', 170, 40, 0.79, true);
      metric('accuracy', 116, 78, 0.46);
      metric('combo', 230, 78, 0.46);
      losses.push('A lavender edge replaces the peaked top.');
      break;
    case 'ribbon':
      box(0, 0, 340, 62, 4, '#10111b', 0.96);
      box(4, 6, 5, 50, 2, '#f7d481');
      metric('pp', 76, 31, 0.68, true);
      metric('accuracy', 202, 31, 0.48);
      metric('combo', 295, 31, 0.44);
      losses.push(
        'A gold accent replaces the slanted ribbon. The changing accuracy bar is omitted.',
      );
      break;
    case 'split':
      box(0, 0, 127, 92, 16, '#394967');
      box(136, 0, 205, 92, 16, '#10111b', 0.96);
      metric('pp', 64, 46, 0.8, true);
      metric('accuracy', 191, 46, 0.45, true);
      metric('combo', 289, 46, 0.44, true);
      losses.push('The PP panel is darker so the native light digits stay visible.');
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

export function groups() {
  return designs.map(({ id }) => {
    const { design, losses, fragment } = study(id, 0, 0);
    if (!design) throw Error('Missing counter definition.');
    const { global, osu = [] } = fragment.DrawableInfo;
    return {
      id,
      name: design.name,
      width: design.width,
      height: design.height,
      losses,
      children: [...global, ...osu],
    };
  });
}
export const counterGroups = groups();
