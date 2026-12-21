import { assetName, object, type LegacySkin } from './skin-layout.ts';
import { base64Bytes } from './skin-sounds.ts';

export type SkinScene = 'hud' | 'playfield' | 'song-select' | 'results';
export const pixelBudget = 32_000_000;

// Replay Viewer receives a native projection. A Studio draft also contains
// every menu animation, alternate skin and unused file from the archive.
// Keep these stems in sync with managed/skins/assets.rs::gameplay.
const gameplay =
  /^(?:approachcircle|cursor|default-|followpoint|fruit-|hit(?:0|50|100|300)|hitcircle|inputoverlay-|lighting|mania-|particle|reversearrow|score-|scorebar-|slider|taiko|circle$|spinner-(?:circle|background|bottom|top|middle2?|glow|approachcircle)$)/;
const songSelect =
  /^(?:songselect-|menu-|selection-|mode-|scoreentry-|button-|ranking-\w+-small|star|rank-forum)/;
const mania =
  /^(?:noteimage|keyimage|stage(?:left|right|bottom|hint|light)|lighting[ln]|hit(?:0|50|100|200|300g?))/;

function reference(path: string) {
  return assetName(path)
    .replace(/^"|"$/g, '')
    .replace(/(?:@2x)?\.(?:png|jpe?g|webp)$/, '');
}

function spriteNames(...layouts: unknown[]) {
  const names = new Set<string>();
  function visit(value: unknown, depth: number) {
    if (!value || typeof value !== 'object' || depth > 32) return;
    const name = object(value).sprite_name;
    if (typeof name === 'string') names.add(reference(name));
    for (const child of Object.values(value)) visit(child, depth + 1);
  }
  for (const layout of layouts) visit(layout, 0);
  return names;
}

// Read just the PNG IHDR for planning. Never trust it to admit a texture.
// Every decoded image, including cached, JPEG and WebP art, is checked again.
function pngPixels(data: string) {
  if (!data.startsWith('iVBORw0KGgoAAAANSUhEUg') || data.length < 32) return 0;
  try {
    const bytes = base64Bytes(data.slice(0, 32));
    const header = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    return header.getUint32(16) * header.getUint32(20);
  } catch {
    return 0;
  }
}

type Family = { normal: number; best: number; hd: boolean };
type Entry = readonly [string, string];

/** Order the decoder's private list only. Draft storage and export retain
 * all files, original spelling and both densities. */
export function orderSkinFiles(
  entries: Entry[],
  legacy: LegacySkin,
  hud: unknown,
  playfield: unknown,
  scene: SkinScene,
  menu: unknown,
) {
  const explicit = spriteNames(hud, playfield);
  const menuSprites = spriteNames(menu);
  const fonts = [legacy.hitCircleFont, legacy.comboFont, legacy.scoreFont].map(
    (prefix) => prefix + '-',
  );
  for (const settings of legacy.mania.values()) {
    for (const [key, path] of settings) if (mania.test(key)) explicit.add(reference(path));
  }
  function priority(key: string, family: string) {
    const root = !key.includes('/');
    if (menuSprites.has(key) || menuSprites.has(family)) return 0;
    if (scene === 'song-select' && root && songSelect.test(key)) return 0;
    if (scene === 'results' && root && key.startsWith('ranking-')) return 0;
    if (
      (root && gameplay.test(key)) ||
      explicit.has(key) ||
      explicit.has(family) ||
      fonts.some((prefix) => key.startsWith(prefix))
    )
      return 1;
    return 2;
  }

  // Match the viewer's family reservation when HD animations compete with
  // other gameplay textures. Reserve a complete lower-density copy first.
  const groups = new Map<string, Family>();
  const variants = new Map<string, { family: Family; normal?: number; double?: number }>();
  const files = entries.map(([file, data]) => {
    const key = reference(file);
    const name = key.replace(/^(sliderb)\d+$|-\d+$/, '$1');
    const rank = /\.(?:png|jpe?g|webp)$/.test(file) ? priority(key, name) : 2;
    const hd = /@2x\.[^./]+$/.test(file);
    const png = file.endsWith('.png');
    const pixels = png ? pngPixels(data) : 0;
    let family = groups.get(name);
    if (rank < 2) {
      if (!family) groups.set(name, (family = { normal: 0, best: 0, hd: true }));
      if (png) {
        const variant = variants.get(key) ?? { family };
        variant[hd ? 'double' : 'normal'] = pixels;
        variants.set(key, variant);
      }
    }
    return { file, data, rank, hd, png, family, pixels };
  });
  for (const { family, normal, double } of variants.values()) {
    family.normal += normal ?? double ?? 0;
    family.best += double ?? normal ?? 0;
  }
  let spare = pixelBudget;
  for (const family of groups.values()) spare -= Math.min(family.normal, family.best);
  for (const family of [...groups.values()].sort((a, b) => a.best - b.best)) {
    const upgrade = Math.max(0, family.best - family.normal);
    family.hd = !upgrade || upgrade <= spare;
    if (family.hd) spare -= upgrade;
  }
  const preferred = (item: (typeof files)[number]) => Number(item.hd === (item.family?.hd ?? true));
  return files.sort(
    (a, b) =>
      a.rank - b.rank ||
      (a.family?.best ?? 0) - (b.family?.best ?? 0) ||
      preferred(b) - preferred(a) ||
      Number(b.png) - Number(a.png),
  );
}
