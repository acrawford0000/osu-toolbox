import type { Files } from './desktop';
import { artworkSize, checkFiles, decodedSize, resizePNG } from './artwork-pixels';
import {
  artworkExtension,
  pngName,
  updateArtworkReferences,
  type Move,
} from './artwork-references';

type DensityAsset = {
  name: string;
  sd?: string;
  bytes: number;
};
export type HDStats = {
  pairs: number;
  orphaned: number;
  bytes: number;
  pairedBytes: number;
  orphanedBytes: number;
  assets: DensityAsset[];
};
const highDensity = /@2x(?=\.[^.]+$)/i;

function rank(file: string) {
  return /\.png$/i.test(file) ? 0 : /\.(?:jpg|jpeg)$/i.test(file) ? 1 : 2;
}

export function hdStats(files: Files): HDStats {
  const images = Object.keys(files).filter((file) => artworkExtension.test(file));
  const sd = new Map<string, string>();
  for (const file of images) {
    if (highDensity.test(file)) continue;
    const key = file.toLowerCase().replace(artworkExtension, '');
    const previous = sd.get(key);
    if (previous === undefined || rank(file) < rank(previous)) sd.set(key, file);
  }
  const assets = images
    .filter((file) => highDensity.test(file))
    .map((file) => ({
      name: file,
      sd: sd.get(file.toLowerCase().replace(highDensity, '').replace(artworkExtension, '')),
      bytes: decodedSize(files[file]!),
    }));
  let pairs = 0,
    pairedBytes = 0,
    orphanedBytes = 0;
  for (const asset of assets) {
    if (asset.sd) {
      pairs++;
      pairedBytes += asset.bytes;
    } else orphanedBytes += asset.bytes;
  }
  return {
    pairs,
    orphaned: assets.length - pairs,
    bytes: pairedBytes + orphanedBytes,
    pairedBytes,
    orphanedBytes,
    assets,
  };
}

async function reduceHD(files: Files, options: { removePairs: boolean; downsample: boolean }) {
  const next = { ...files };
  const moves: Move[] = [];
  const assets = hdStats(files).assets.sort((a, b) => rank(a.name) - rank(b.name));
  const derived = new Map<string, string>();
  let outputPixels = 0;
  for (const { name, sd } of assets) {
    if (sd && !options.removePairs) continue;
    if (!sd && !options.downsample) continue;
    let replacement = sd;
    if (!replacement) {
      const target = pngName(name.replace(highDensity, ''));
      const canonical = target.toLowerCase();
      replacement = derived.get(canonical);
      if (!replacement) {
        const original = artworkSize(name, files[name]!);
        const width = Math.max(1, Math.round(original.width / 2));
        const height = Math.max(1, Math.round(original.height / 2));
        outputPixels += width * height;
        if (outputPixels > 48_000_000) throw Error('Downsample a smaller set of images at once.');
        next[target] = await resizePNG(name, files[name]!, { width, height });
        derived.set(canonical, target);
        replacement = target;
      }
    }
    delete next[name];
    moves.push([name, replacement]);
  }
  const result = updateArtworkReferences(next, moves);
  checkFiles(result);
  return result;
}

/** Delete redundant @2x copies. With downsample enabled, convert unpaired copies to SD too. */
export function removeHD(files: Files, { downsample }: { downsample: boolean }) {
  return reduceHD(files, { removePairs: true, downsample });
}

/** Retain paired copies and convert only @2x art with no SD equivalent. */
export function downsampleOrphanHD(files: Files) {
  return reduceHD(files, { removePairs: false, downsample: true });
}
