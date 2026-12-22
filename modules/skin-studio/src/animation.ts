import { maxSkinBytes } from './skin-limits';
import type { Files } from './desktop';
import { patchIni, readText, setText } from './draft';
import { animationFrame } from './catalog-assets';
import {
  artworkSize,
  canvasForPixels,
  checkFiles,
  checkSize,
  decodedSize,
  encodePNG,
  pixels,
  premultipliedBlend,
  resizePNG,
  type Bitmap,
  type Size,
} from './artwork-pixels';
import { artworkExtension, updateArtworkReferences, type Move } from './artwork-references';

type Density = 1 | 2;
type Copies = { sd?: string; hd?: string };
export type AnimationFrame = Copies & { index: number };
export type AnimationGroup = {
  id: string;
  stem: string;
  frames: AnimationFrame[];
  static?: Copies;
  timing: 'global' | 'fixed' | 'object' | 'alternates';
  fixedFps?: number;
  filename(index: number, density: Density): string;
};

const hdSuffix = /@2x(?=\.[^.]+$)/i;
const joined = /(?:^|\/)(?:sliderb|pippidon(?:clear|fail|idle|kiai))$/i;
const fixed =
  /(?:^|\/)(?:(?:taiko-|mania-)?hit(?:0|50|100k?|200|300[kg]?)|sliderendmiss|slidertickmiss)$/i;
const objectTimed =
  /(?:^|\/)(?:sliderb|pippidon\w+|mania-note\w*|lighting[NL]|taiko(?:big|hit)circleoverlay)$/i;
const alternates = /(?:^|\/)comboburst(?:-fruits|-mania)?$/i;
const setting = /^\s*AnimationFramerate\s*:\s*(-?\d+)\s*(?:\/\/[^\r\n]*)?$/im;
const maxFrames = 240;

function framePath(stem: string, index: number, density: Density, ext = '.png') {
  return stem + (joined.test(stem) ? '' : '-') + index + (density === 2 ? '@2x' : '') + ext;
}

function staticPath(stem: string, density: Density, ext = '.png') {
  return stem + (density === 2 ? '@2x' : '') + ext;
}

function classify(file: string) {
  const documented = animationFrame(file);
  if (documented) {
    const stem = file.slice(0, documented.group.length);
    return { ...documented, stem, documented: true };
  }
  // Ordered frames from custom sprite families have the same dash convention.
  // Recognize them only if at least frames 0 and 1 are present.
  const custom = /^(.*?)-(\d{1,4})(?:@2x)?\.(?:png|jpe?g|webp)$/i.exec(file);
  return (
    custom && {
      group: custom[1]!.toLowerCase(),
      index: Number(custom[2]),
      stem: custom[1]!,
      documented: false,
    }
  );
}

function fontNames(files: Files) {
  const prefixes = new Set(['default', 'score', 'scoreentry', 'combo']);
  try {
    for (const match of readText(files).matchAll(
      /^[ \t]*(?:HitCircle|Score|Combo)Prefix[ \t]*:[ \t]*([^\r\n]+?)(?:[ \t]*\/\/[^\r\n]*)?$/gim,
    )) {
      prefixes.add(match[1]!.trim().replaceAll('\\', '/').toLowerCase());
    }
  } catch {
    // Browsing the file list can continue if an imported INI needs repair.
  }
  return prefixes;
}

function preferred(old: string | undefined, candidate: string) {
  return !old || (/\.png$/i.test(candidate) && !/\.png$/i.test(old));
}

/** Discover native zero-based frame rows and pair SD/@2x originals by index. */
export function animationGroups(files: Files): AnimationGroup[] {
  const fonts = fontNames(files);
  const groups = new Map<
    string,
    { stem: string; documented: boolean; frames: Map<number, AnimationFrame> }
  >();
  const poster = new Map<string, Copies>();
  for (const name of Object.keys(files)) {
    if (!artworkExtension.test(name)) continue;
    const tier = hdSuffix.test(name) ? 'hd' : 'sd';
    const key = name.replace(artworkExtension, '').replace(/@2x$/i, '').toLowerCase();
    const still = poster.get(key) ?? {};
    if (preferred(still[tier], name)) still[tier] = name;
    poster.set(key, still);
    const current = classify(name);
    if (!current || !Number.isSafeInteger(current.index) || fonts.has(current.group)) continue;
    const group = groups.get(current.group) ?? {
      stem: current.stem,
      documented: current.documented,
      frames: new Map<number, AnimationFrame>(),
    };
    const frame = group.frames.get(current.index) ?? { index: current.index };
    if (preferred(frame[tier], name)) frame[tier] = name;
    group.frames.set(current.index, frame);
    groups.set(current.group, group);
  }
  const result: AnimationGroup[] = [];
  for (const [id, value] of groups) {
    if (!value.documented && !(value.frames.has(0) && value.frames.has(1))) continue;
    const timing = fixed.test(id)
      ? 'fixed'
      : alternates.test(id)
        ? 'alternates'
        : objectTimed.test(id)
          ? 'object'
          : 'global';
    result.push({
      id,
      stem: value.stem,
      static: poster.get(id),
      timing,
      fixedFps: timing === 'fixed' ? 60 : undefined,
      frames: [...value.frames.values()].sort((a, b) => a.index - b.index),
      filename: (index, density) => framePath(value.stem, index, density),
    });
  }
  return result.sort((a, b) => a.id.localeCompare(b.id, undefined, { numeric: true }));
}

export function animationFps(files: Files): number | undefined {
  try {
    const match = setting.exec(readText(files));
    const fps = Number(match?.[1]);
    return fps > 0 && Number.isSafeInteger(fps) ? fps : undefined;
  } catch {
    return undefined;
  }
}

export function animationTiming(group: AnimationGroup, files: Files) {
  let fps: number | undefined;
  // A gap stops numbered playback even if other image files exist after it.
  const gap = group.frames.findIndex((frame, index) => frame.index !== index);
  const count = gap === -1 ? group.frames.length : gap;
  if (group.timing === 'fixed') fps = group.fixedFps;
  if (group.timing === 'global') fps = animationFps(files) ?? Math.max(1, count);
  return { fps, durationMs: fps && count ? (1000 * count) / fps : undefined, activeFrames: count };
}

/** This is a skin-wide setting. A value of -1 means play a full sequence in one second. */
export function setAnimationFps(files: Files, fps: number) {
  if (!Number.isInteger(fps) || (fps !== -1 && (fps < 1 || fps > 1000)))
    throw Error('Enter -1 for automatic timing, or a frame rate from 1 to 1000.');
  return setText(
    files,
    'skin.ini',
    patchIni(readText(files), 'General', 'AnimationFramerate', String(fps)),
  );
}

function getAnimation(files: Files, id: string) {
  const group = animationGroups(files).find((candidate) => candidate.id === id.toLowerCase());
  if (!group) throw Error('The animation no longer has any numbered images.');
  return group;
}

function frameMembers(files: Files, group: AnimationGroup) {
  const members: string[] = [];
  for (const file of Object.keys(files)) {
    if (classify(file)?.group === group.id) members.push(file);
  }
  return members;
}

function checkedMoves(files: Files, moves: Move[]) {
  const sources = new Set(moves.map(([source]) => source));
  const occupied = new Set(
    Object.keys(files)
      .filter((file) => !sources.has(file))
      .map((file) => file.toLowerCase()),
  );
  const next = { ...files };
  for (const source of sources) delete next[source];
  for (const [source, target] of moves) {
    if (occupied.has(target.toLowerCase()))
      throw Error('The animation would overwrite ' + target + '.');
    occupied.add(target.toLowerCase());
    next[target] = files[source]!;
  }
  return next;
}

function safeStem(name: string) {
  return (
    /^[a-z0-9_-][a-z0-9._ -]{0,79}$/i.test(name) &&
    !/[. ]$/.test(name) &&
    !/^(?:con|nul|prn|aux|com[1-9]|lpt[1-9])(?:\.|$)/i.test(name) &&
    !artworkExtension.test(name)
  );
}

/** Rename within the original folder. Built-in families keep their special form while
 * a custom name uses the standard dash-separated frame convention.
 */
export function renameAnimation(files: Files, id: string, name: string) {
  const group = getAnimation(files, id);
  const requested = name.trim();
  if (!safeStem(requested))
    throw Error('Use a safe animation name without a path or image extension.');
  const stem = group.stem.slice(0, group.stem.lastIndexOf('/') + 1) + requested;
  const moves: Move[] = frameMembers(files, group).map((file) => [
    file,
    framePath(
      stem,
      classify(file)!.index,
      hdSuffix.test(file) ? 2 : 1,
      artworkExtension.exec(file)![0],
    ),
  ]);
  for (const path of Object.keys(files)) {
    if (
      artworkExtension.test(path) &&
      path.replace(artworkExtension, '').replace(/@2x$/i, '').toLowerCase() === group.id
    )
      moves.push([
        path,
        staticPath(stem, hdSuffix.test(path) ? 2 : 1, artworkExtension.exec(path)![0]),
      ]);
  }
  const renamed = checkedMoves(files, moves);
  return updateArtworkReferences(renamed, moves, [[group.stem, stem]]);
}

/** Keep one selected frame with its native SD and @2x representations. */
export function staticAnimation(files: Files, id: string, index: number) {
  const group = getAnimation(files, id);
  const frame = group.frames.find((source) => source.index === index);
  if (!frame) throw Error('Choose a frame that is present in the animation.');
  const next = { ...files };
  const moves: Move[] = [];
  const sd = frame.sd ? staticPath(group.stem, 1, artworkExtension.exec(frame.sd)![0]) : undefined;
  const hd = frame.hd ? staticPath(group.stem, 2, artworkExtension.exec(frame.hd)![0]) : undefined;
  for (const name of Object.keys(next)) {
    const base = name.toLowerCase().replace(artworkExtension, '').replace(/@2x$/i, '');
    if (!artworkExtension.test(name) || !(base === group.id || classify(name)?.group === group.id))
      continue;
    delete next[name];
    const target = (hdSuffix.test(name) ? (hd ?? sd) : (sd ?? hd))!;
    moves.push([name, target]);
  }
  if (sd) next[sd] = files[frame.sd!]!;
  if (hd) next[hd] = files[frame.hd!]!;
  const result = updateArtworkReferences(next, moves);
  checkFiles(result);
  return result;
}

type Retime = {
  frames?: number;
  interpolation: 'hold' | 'smooth';
  fps?: number;
  durationMs?: number;
};

export function retimeFrames(request: Retime, timing: ReturnType<typeof animationTiming>) {
  let count = request.frames;
  if (count === undefined) {
    const fps = request.fps ?? timing.fps;
    if (
      !fps ||
      !Number.isFinite(fps) ||
      fps <= 0 ||
      !request.durationMs ||
      !Number.isFinite(request.durationMs) ||
      request.durationMs <= 0
    )
      throw Error('Choose the frame count or provide a duration and a positive frame rate.');
    count = Math.max(1, Math.round((request.durationMs * fps) / 1000));
  }
  if (!Number.isInteger(count) || count < 1 || count > maxFrames)
    throw Error('Use between 1 and ' + maxFrames + ' frames.');
  return count;
}

function physical(files: Files, frame: AnimationFrame, density: Density) {
  const direct = density === 2 ? frame.hd : frame.sd;
  const file = direct ?? frame.sd ?? frame.hd!;
  const size = artworkSize(file, files[file]!);
  if (!direct) {
    const ratio = density === 2 ? 2 : 0.5;
    size.width = Math.max(1, Math.round(size.width * ratio));
    size.height = Math.max(1, Math.round(size.height * ratio));
  }
  return { file, size, original: !!direct };
}

function centered(input: Bitmap, { width, height }: Size) {
  if (input.width === width && input.height === height) return input.pixels;
  const pixels = new Uint8ClampedArray(width * height * 4);
  const x = Math.floor((width - input.width) / 2);
  const y = Math.floor((height - input.height) / 2);
  const row = input.width * 4;
  for (let k = 0; k < input.height; k++)
    pixels.set(input.pixels.subarray(k * row, (k + 1) * row), ((y + k) * width + x) * 4);
  return pixels;
}

/** Retime the selected font-independent animation. Leaves the global FPS alone. */
export async function retimeAnimation(files: Files, id: string, request: Retime) {
  const group = getAnimation(files, id);
  if (group.timing === 'alternates')
    throw Error('Combo bursts are alternate images with no animation clock.');
  const count = retimeFrames(request, animationTiming(group, files));
  if (/pippidon/i.test(group.stem) && count > 7)
    throw Error('Stable reads at most seven frames for a Pippidon animation.');
  const sources = new Map<Density, ReturnType<typeof physical>[]>();
  if (group.frames.some((frame) => frame.sd))
    sources.set(
      1,
      group.frames.map((frame) => physical(files, frame, 1)),
    );
  if (group.frames.some((frame) => frame.hd))
    sources.set(
      2,
      group.frames.map((frame) => physical(files, frame, 2)),
    );
  const next = { ...files };
  const removed = frameMembers(files, group);
  for (const file of removed) delete next[file];
  const occupied = new Set(Object.keys(next).map((key) => key.toLowerCase()));
  const length = group.frames.length;
  let work = 0,
    generated = 0;
  for (const [density, sequence] of sources) {
    const cache = new Map<number, Bitmap>();
    async function load(index: number) {
      const shown = cache.get(index);
      if (shown) return shown;
      const { file, size } = sequence[index]!;
      const loaded = await pixels(file, files[file]!, size);
      if (cache.size >= 2) cache.delete(cache.keys().next().value!);
      cache.set(index, loaded);
      return loaded;
    }
    for (let i = 0; i < count; i++) {
      const smooth = request.interpolation === 'smooth';
      const time = smooth ? (i * (length - 1)) / Math.max(count - 1, 1) : (i * length) / count;
      const a = Math.floor(time);
      const fraction = smooth ? time - a : 0;
      const left = sequence[a]!;
      let encoded: string;
      const target = group.filename(i, density);
      if (occupied.has(target.toLowerCase()))
        throw Error('The generated frame would replace ' + target + '.');
      occupied.add(target.toLowerCase());
      if (fraction < 1e-8) {
        work += left.size.width * left.size.height;
        if (work > 72_000_000)
          throw Error('Use fewer frames or reduce the artwork dimensions first.');
        encoded =
          left.original && /\.png$/i.test(left.file)
            ? files[left.file]!
            : await resizePNG(left.file, files[left.file]!, left.size);
      } else {
        const right = sequence[a + 1]!;
        const width = Math.max(left.size.width, right.size.width);
        const height = Math.max(left.size.height, right.size.height);
        checkSize(width, height);
        work += width * height;
        if (work > 72_000_000)
          throw Error('Use fewer frames or reduce the artwork dimensions first.');
        const imageA = await load(a),
          imageB = await load(a + 1);
        const blend = premultipliedBlend(
          centered(imageA, { width, height }),
          centered(imageB, { width, height }),
          fraction,
        );
        encoded = await encodePNG(canvasForPixels(blend, width, height));
      }
      generated += decodedSize(encoded);
      if (generated > maxSkinBytes)
        throw Error('The generated animation exceeds the skin export size limit.');
      next[target] = encoded;
    }
  }
  const ordinal = new Map(group.frames.map((frame, index) => [frame.index, index] as const));
  const moves: Move[] = removed.map((file) => {
    const position = ordinal.get(classify(file)!.index) ?? 0;
    const index = Math.round((position * (count - 1)) / Math.max(length - 1, 1));
    return [file, group.filename(index, hdSuffix.test(file) ? 2 : 1)];
  });
  const result = updateArtworkReferences(next, moves);
  checkFiles(result);
  return result;
}
