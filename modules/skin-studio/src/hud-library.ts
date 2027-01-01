import {
  createHudSampler,
  parseSkin,
  readLegacy,
  type Skin,
} from '@osu-toolbox/module-replay-viewer/studio';
import { assetName } from '@osu-toolbox/module-replay-viewer/skin-layout';
import { demo } from './preview';
import { isImage, readText } from './draft';
import type { Files } from './desktop';
import type { Entry } from './catalog';
import type { Layer } from './layout';

type Item = { entry?: Entry; layer?: Layer; file?: string };
export function canSample(item: Item) {
  if (item.entry?.scene === 'results') return false;
  if (item.file || (!item.layer && item.entry?.kind !== 'hud')) return false;
  if (item.layer?.name === 'SkinnableSprite') return !!item.layer.image;
  return !!item.layer || (!!item.entry?.addable && item.entry.id !== 'SkinnableSprite');
}

export function sampler(mode: number) {
  const map = demo(mode);
  // Vary the demo's timing for a legible density graph, keeping all events ordered.
  let time = 500;
  for (const [i, object] of map.objects.entries()) {
    object.end += time - object.time;
    object.time = time;
    time += Math.max(object.end - time + 50, [240, 425, 185, 320, 680, 150][Math.floor(i / 12)]!);
  }
  const draw = createHudSampler(map);
  return (canvas: HTMLCanvasElement, skin: Skin, item: Item, position: number) => {
    const { layer, entry } = item;
    const name = layer?.name ?? entry!.id;
    const settings =
      layer?.settings ??
      (name === 'TextElement'
        ? { text: 'Sample text' }
        : name === 'BeatmapAttributeText'
          ? { attribute: 5 }
          : {});
    return draw(
      canvas,
      skin,
      {
        name,
        settings,
        width: layer?.width ?? (name === 'BoxElement' ? 160 : undefined),
        height: layer?.height ?? (name === 'BoxElement' ? 48 : undefined),
        rotation: layer?.rotation ?? 0,
        scale: [layer?.scaleX ?? 1, layer?.scaleY ?? 1],
      },
      position,
    );
  };
}

// One projection for the current page. No audio, backgrounds, alternate
// layouts or other skins are decoded while browsing HUD components.
export async function hudSkin(
  files: Files,
  items: Item[],
  audio: AudioContext,
  previous?: { files: Files; skin: Skin },
) {
  const legacy = readLegacy(readText(files));
  const fonts = [legacy.scoreFont, legacy.comboFont].map((name) => assetName(name) + '-');
  const key = (file: string) => assetName(file).replace(/(?:@2x)?\.(?:png|jpe?g|webp)$/, '');
  const sprites = new Set(items.flatMap((r) => (r.layer?.image ? [key(r.layer.image)] : [])));
  const names = items.map((r) => r.layer?.name ?? r.entry?.id ?? '');
  const numbers = names.some((n) => /^Legacy.*(?:Accuracy|Score|Combo)Counter$/.test(n));
  const selected = Object.fromEntries(
    Object.entries(files).filter(([file]) => {
      if (/^(?:skin\.ini|skininfo\.json|mainhudcomponents\.json)$/i.test(file)) return true;
      if (!isImage(file)) return false;
      const stem = key(file);
      return (
        sprites.has(stem) ||
        (numbers && fonts.some((prefix) => stem.startsWith(prefix))) ||
        (names.includes('LegacyKeyCounterDisplay') && stem.startsWith('inputoverlay-')) ||
        (names.includes('LegacyHealthDisplay') && stem.startsWith('scorebar-'))
      );
    }),
  );
  const skin = await parseSkin(selected, audio, previous);
  skin.client = 'lazer';
  return { files: selected, skin };
}
