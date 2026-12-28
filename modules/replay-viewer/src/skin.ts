import { sharedAvailable } from './gpu.ts';
import type { Skin, SkinFiles, InstalledSkin } from './model.ts';
import { assetName, isSkinSidecar, object, readLazer, readLegacy, string } from './skin-layout.ts';
import { base64Bytes, decodeSkinSound, isPreviewSample } from './skin-sounds.ts';
import { orderSkinFiles, pixelBudget, type SkinScene } from './skin-priority.ts';

export const builtins: Skin[] = [
  {
    name: 'Toolbox Default',
    colors: ['#64cde9', '#f588bc', '#9379e9', '#f9bb63'],
    flat: false,
    images: {},
    sounds: {},
  },
  { name: 'Minimal', colors: ['#f0f5ff', '#bac5d6'], flat: true, images: {}, sounds: {} },
  {
    name: 'Sunset',
    colors: ['#fd824d', '#ffa3cb', '#e2adff', '#fed17d'],
    flat: false,
    images: {},
    sounds: {},
  },
  { name: 'Mint', colors: ['#5ed9a2', '#65c6e9', '#a4e2cd'], flat: true, images: {}, sounds: {} },
];
const baseColors = {
  argon: ['#ff86be', '#7bccff', '#ffd681', '#b395fd'],
  'argon-pro': ['#f5b055', '#4cd3d5', '#f785ce', '#a486f5'],
  triangles: ['#70e7e8', '#fcd455', '#a683ff', '#f68596'],
  retro: ['#edb136', '#e85456', '#79ae60', '#57afdb'],
};
const imageTypes: Readonly<Record<string, string>> = {
  png: 'image/png',
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  webp: 'image/webp',
};

function baseKey(file: string) {
  return file.replace(/(?:@2x)?\.[^.\/]+$/, '');
}

type DecodedSource<T> = { contents: string; media: T };
type DecodedMedia = {
  images: Map<string, DecodedSource<HTMLImageElement>>;
  sounds: Map<string, DecodedSource<AudioBuffer>>;
};
const decodedMedia = new WeakMap<Skin, DecodedMedia>();

export async function parseSkin(
  files: SkinFiles,
  audio: AudioContext,
  previous?: { files: SkinFiles; skin: Skin },
  scene: SkinScene = 'hud',
): Promise<Skin> {
  const entries = Object.entries(files).map(
    ([file, contents]) => [assetName(file), contents] as const,
  );
  const normalized = new Map(entries);
  const getText = (key: string) => {
    const bytes = base64Bytes(normalized.get(key) ?? '');
    const encoding =
      bytes[0] === 255 && bytes[1] === 254
        ? 'utf-16le'
        : bytes[0] === 254 && bytes[1] === 255
          ? 'utf-16be'
          : 'utf-8';
    return new TextDecoder(encoding).decode(bytes);
  };
  const ini = getText('skin.ini');
  const warnings = new Set<string>();
  const failedSounds = new Map<string, string>();
  const json = (key: string): unknown => {
    const source = getText(key);
    if (!source) return undefined;
    try {
      return JSON.parse(source);
    } catch {
      warnings.add('Could not read ' + key + '.');
    }
  };
  const metadata = object(json('skininfo.json'));
  const validMetadata = !!(
    string(metadata.Name).trim() || string(metadata.InstantiationInfo).trim()
  );
  const hud = json('mainhudcomponents.json');
  const overlays = json('playfield.json');
  const validLayout = (value: unknown) =>
    Array.isArray(value) ||
    (!!object(value).DrawableInfo && Object.keys(object(object(value).DrawableInfo)).length > 0);
  // A legacy skin without saved layout files uses lazer's default legacy HUD.
  const lazer = readLazer(metadata, hud, overlays, warnings);
  if (normalized.has('viewer-limited')) {
    warnings.add('Some skin assets exceeded the viewer’s size limits.');
  }
  if (normalized.has('viewer-unreadable-sounds')) {
    warnings.add('The installed skin contains unsupported or damaged gameplay sounds.');
  }
  const name =
    string(metadata.Name, 96).trim() ||
    ini
      .match(/^\s*Name\s*:\s*(.+)/im)?.[1]
      ?.trim()
      .slice(0, 96) ||
    'Custom skin';
  const legacy = readLegacy(ini);
  const colors = [...ini.matchAll(/^\s*Combo(\d+)\s*:\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)/gim)]
    .sort((a, b) => Number(a[1]) - Number(b[1]))
    .slice(0, 8)
    .map(
      (m) =>
        '#' +
        m
          .slice(2, 5)
          .map((v) => Math.min(255, Number(v)).toString(16).padStart(2, '0'))
          .join(''),
    );
  const images: Skin['images'] = Object.create(null),
    sounds: Skin['sounds'] = Object.create(null);
  const density: NonNullable<Skin['density']> = Object.create(null);
  const animations: NonNullable<Skin['animations']> = Object.create(null);
  // Ping-pong slider animations often include the same PNG twice. Keep all
  // timeline slots, but let identical frames reuse the same tinted texture
  // in both the main renderer and the named frame list sent to each worker.
  const balls = new Map<string, HTMLImageElement>();
  const animationFrames = new Map<string, Map<number, HTMLImageElement>>();
  const prior = previous && decodedMedia.get(previous.skin);
  // Keep the identity of the decoded file (including its extension and @2x
  // suffix). The preview's logical key alone can't distinguish variants or
  // a lower-density fallback selected after a broken image.
  const media: DecodedMedia = { images: new Map(), sounds: new Map() };
  const menu =
    scene === 'song-select'
      ? json('songselect.json')
      : scene === 'results'
        ? json('results.json')
        : undefined;
  const ordered = orderSkinFiles(entries, legacy, hud, overlays, scene, menu);
  let pixels = 0;
  let audioValues = 0;
  const loadedAudio = new Set<AudioBuffer>();
  for (const { file, data: content, pixels: estimated } of ordered) {
    if (isSkinSidecar(file, content)) continue;
    const key = baseKey(file);
    const ext = file.split('.').at(-1)!;
    const type = Object.hasOwn(imageTypes, ext) ? imageTypes[ext] : undefined;
    if (type) {
      if (images[key]) continue;
      if (estimated > pixelBudget - pixels) {
        warnings.add('Some images exceeded the decoded pixel budget.');
        continue;
      }
      try {
        const cached = prior?.images.get(file);
        let image = cached?.contents === content ? cached.media : undefined;
        if (!image) {
          image = new Image();
          image.src = 'data:' + type + ';base64,' + content;
          await image.decode();
        }
        if (pixels + image.naturalWidth * image.naturalHeight > pixelBudget) {
          warnings.add('Some images exceeded the decoded pixel budget.');
          continue;
        }
        pixels += image.naturalWidth * image.naturalHeight;
        images[key] = image;
        density[key] = /@2x\.[^.]+$/.test(file) ? 2 : 1;
        media.images.set(file, { contents: content, media: image });
        const frame = /^(sliderb)(\d{1,4})$/.exec(key) ?? /^(.*)-(\d{1,4})$/.exec(key);
        if (frame) {
          const name = frame[1]!;
          if (!animationFrames.has(name)) animationFrames.set(name, new Map());
          let sprite = image;
          if (name === 'sliderb') {
            const id = type + '/' + density[key] + '/' + content;
            sprite = balls.get(id) ?? image;
            balls.set(id, sprite);
          }
          animationFrames.get(name)!.set(Number(frame[2]), sprite);
        }
      } catch {
        warnings.add('Some skin images could not be decoded.');
      }
    } else if (/\.(ogg|wav|mp3)$/.test(file) && isPreviewSample(key)) {
      if (sounds[key]) continue;
      try {
        const cached = prior?.sounds.get(file);
        const sound =
          cached?.contents === content && cached.media.sampleRate === audio.sampleRate
            ? cached.media
            : await decodeSkinSound(audio, content, { filename: file, gameplay: true });
        const values = loadedAudio.has(sound) ? 0 : sound.length * sound.numberOfChannels;
        if (
          sound.duration <= 5 &&
          sound.numberOfChannels <= 2 &&
          audioValues + values <= 4_000_000
        ) {
          sounds[key] = sound;
          audioValues += values;
          loadedAudio.add(sound);
          media.sounds.set(file, { contents: content, media: sound });
          failedSounds.delete(key);
        } else {
          warnings.add('Some sounds exceeded the decoded audio budget.');
        }
      } catch {
        failedSounds.set(key, file);
      }
    }
  }
  if (failedSounds.size) {
    const names = [...failedSounds.values()].slice(0, 4).join(', ');
    const extra = failedSounds.size > 4 ? ' and ' + (failedSounds.size - 4) + ' more' : '';
    warnings.add('Could not decode gameplay sounds: ' + names + extra + '.');
  }
  for (const [key, frames] of animationFrames) {
    if (!frames.has(0)) continue;
    const usable = [];
    for (let i = 0; frames.has(i); i++) usable.push(frames.get(i)!);
    animations[key] = usable;
  }
  if (
    !Object.keys(images).length &&
    !Object.keys(sounds).length &&
    !colors.length &&
    !validMetadata &&
    !validLayout(hud) &&
    !validLayout(overlays) &&
    !/^\s*\w+\s*:\s*\S/m.test(ini)
  )
    throw Error('This skin contains no usable assets or skin settings.');
  const base = lazer?.base;
  const fallback =
    base && base in baseColors ? baseColors[base as keyof typeof baseColors] : undefined;
  const skin: Skin = {
    name,
    ...(sharedAvailable
      ? {
          rendererFiles: Object.fromEntries(
            entries.filter(([key]) =>
              /\.(?:png|jpe?g|webp)$|^(?:skin\.ini|skininfo\.json)$/.test(key),
            ),
          ),
        }
      : {}),
    client: validMetadata ? 'lazer' : 'stable',
    sceneFiles: Object.fromEntries(
      entries.filter(([file]) => /^(songselect|results|skininfo)\.json$/i.test(file)),
    ),
    images,
    sounds,
    colors: colors.length ? colors : (fallback ?? builtins[0]!.colors),
    flat: base === 'triangles' || base === 'retro',
    density,
    animations,
    legacy,
    lazer,
    warnings: [...warnings],
  };
  decodedMedia.set(skin, media);
  return skin;
}

/** Select a frame by map time so pausing and seeking give the same result. */
export function animated(skin: Skin, name: string, elapsed = 0, repeat = true) {
  const frames = skin.animations?.[name];
  if (!frames?.length) return skin.images[name];
  const rate = skin.legacy?.frameRate || frames.length;
  const frame = Math.floor((Math.max(0, elapsed) * rate) / 1000);
  return frames[repeat ? frame % frames.length : Math.min(frame, frames.length - 1)];
}

export function skinImage(skin: Skin, name: string) {
  const key = baseKey(assetName(name));
  const resolved = skin.images[key] ? key : key.split('/').at(-1)!;
  const image = skin.images[resolved];
  if (!image) return;
  const density = skin.density?.[resolved] ?? 1;
  return { image, width: image.naturalWidth / density, height: image.naturalHeight / density };
}

export type SavedSkin = { files: SkinFiles; installed?: InstalledSkin };
export function saveSkin(saved?: SavedSkin, mode?: number): Promise<SavedSkin | undefined> {
  const slot = mode === undefined ? 'current' : 'mode-' + mode;
  return new Promise((resolve, reject) => {
    const open = indexedDB.open('toolbox-replay-skin', 1);
    open.onupgradeneeded = () => open.result.createObjectStore('skins');
    open.onerror = () => reject(open.error);
    open.onsuccess = () => {
      const db = open.result;
      const tx = db.transaction('skins', saved ? 'readwrite' : 'readonly');
      const store = tx.objectStore('skins');
      const request = saved ? store.put(saved, slot) : store.get(slot);
      tx.oncomplete = () => {
        db.close();
        // Older slots contain only a flat file-name -> base64 dictionary.
        const entry = saved ?? request.result;
        resolve(entry && typeof entry.files !== 'object' ? { files: entry } : entry);
      };
      tx.onabort = () => {
        db.close();
        reject(tx.error);
      };
    };
  });
}
