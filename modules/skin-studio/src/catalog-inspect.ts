import { animationFrame, audioSuffix, imageSuffix } from './catalog-assets';

export type Issue = { file: string; message: string; fatal: boolean };
type Inspector = (file: string, message: string, fatal?: boolean) => void;
type SkinFiles = Record<string, string>;
type Dimensions = readonly [width: number, height: number];

const controls = /[<>:"\\|?*\u0000-\u001f\u007f]/u;
const windowsDevice = /^(?:con|prn|aux|nul|com[1-9¹²³]|lpt[1-9¹²³])(?:\.|$)/iu;
const layoutFilename = /^(?:mainhudcomponents|playfield|songselect|results)\.json$/u;
const imageExtensions = [
  '',
  '.png',
  '.jpg',
  '.jpeg',
  '@2x.png',
  '@2x.jpg',
  '@2x.jpeg',
  '-0.png',
  '-0@2x.png',
];

function safePath(path: string): boolean {
  if (path.length > 1024 || controls.test(path)) return false;
  return path
    .split('/')
    .every(
      (part) =>
        part.length > 0 &&
        part.length <= 255 &&
        !part.endsWith(' ') &&
        !part.endsWith('.') &&
        !windowsDevice.test(part.trimEnd()),
    );
}

function matchingImage(files: Map<string, string>, value: string): boolean {
  const key = value.replaceAll('\\', '/').toLowerCase();
  const stem = key.replace(imageSuffix, '');
  return imageExtensions.some((suffix) => files.has(stem + suffix));
}

// Inspect only a small prefix for images. Preflight does not create a decoded
// image cache or allocate memory proportional to each texture's pixel count.
function size(encoded: string, isPng: boolean): Dimensions | undefined {
  try {
    const data = atob(encoded.slice(0, isPng ? 32 : 64 * 1024));
    const byte = (at: number) => data.charCodeAt(at);
    const u16 = (at: number) => byte(at) * 256 + byte(at + 1);
    if (isPng) {
      if (!data.startsWith('\x89PNG\r\n\x1a\n') || data.slice(12, 16) !== 'IHDR') return;
      const u32 = (at: number) => u16(at) * 65536 + u16(at + 2);
      const w = u32(16),
        h = u32(20);
      return w && h ? [w, h] : undefined;
    }
    if (u16(0) !== 0xffd8) return;
    for (let i = 2; i + 8 < data.length;) {
      if (byte(i++) !== 0xff) return;
      while (byte(i) === 0xff) i++;
      const marker = byte(i++);
      if (marker === 0xda || marker === 0xd9) return;
      const length = u16(i);
      if (length < 2) return;
      if (
        [0xc0, 0xc1, 0xc2, 0xc3, 0xc5, 0xc6, 0xc7, 0xc9, 0xca, 0xcb, 0xcd, 0xce, 0xcf].includes(
          marker,
        )
      ) {
        const h = u16(i + 3),
          w = u16(i + 5);
        return w && h ? [w, h] : undefined;
      }
      i += length;
    }
  } catch {
    // Invalid header or truncated base64.
  }
}

function decodeText(encoded: string) {
  if (encoded.length > 6 * 1024 * 1024) throw Error('Configuration is too large to check.');
  const bytes = Uint8Array.from(atob(encoded), (x) => x.charCodeAt(0));
  const charset =
    bytes[0] === 0xff && bytes[1] === 0xfe
      ? 'utf-16le'
      : bytes[0] === 0xfe && bytes[1] === 0xff
        ? 'utf-16be'
        : 'utf-8';
  return new TextDecoder(charset, { fatal: true }).decode(bytes);
}

function checkLayout(data: string, file: string, files: Map<string, string>, issue: Inspector) {
  let value: unknown;
  try {
    value = JSON.parse(data);
  } catch {
    issue(file, 'Layout contains invalid JSON.');
    return;
  }
  const pending = [value];
  // Walk unknown containers as well so nested user sprites are checked. The
  // work limit is independent of user nesting and array sizes.
  let examined = 0;
  while (pending.length && examined++ < 30_000) {
    const node = pending.pop();
    if (!node || typeof node !== 'object') continue;
    const properties = node as Record<string, unknown>;
    if (
      typeof properties.Type === 'string' &&
      /(?:^|\.)SkinnableSprite(?:,|$)/u.test(properties.Type)
    ) {
      const settings = properties.Settings as Record<string, unknown> | null;
      const ref = settings?.sprite_name;
      if (typeof ref === 'string' && ref.trim() && !matchingImage(files, ref.trim())) {
        issue(file, `Referenced image ${ref.slice(0, 120)} is missing.`);
      }
    }
    for (const item of Object.values(node)) {
      if (item && typeof item === 'object') pending.push(item);
    }
  }
  if (pending.length) issue(file, 'Some layout references exceeded the inspection limit.');
}

function checkIni(data: string, file: string, files: Map<string, string>, issue: Inspector) {
  let section = '';
  for (const line of data.split(/\r\n|[\n\r]/u)) {
    const trimmed = line.trim();
    const header = /^\[([^\]]+)\]$/u.exec(trimmed);
    if (header) section = header[1]!.toLowerCase();
    const property = /^([a-z0-9]+)\s*:\s*(.*)$/iu.exec(trimmed);
    if (!property) continue;
    const key = property[1]!;
    const value = property[2]!
      .split(/\s+\/\//u, 1)[0]!
      .trim()
      .replace(/^"(.*)"$/u, '$1');
    if (!value) continue;
    if (section === 'mania' && /^(?:KeyImage|NoteImage)\d+[HLDTS]?$/iu.test(key)) {
      if (!matchingImage(files, value))
        issue(file, `${key} references a missing image, ${value.slice(0, 120)}.`);
    }
    if (section === 'fonts' && /^(?:HitCircle|Score|Combo)Prefix$/iu.test(key)) {
      const builtIn = /^(?:default|score|combo)$/iu.test(value);
      if (!builtIn && !matchingImage(files, value + '-0')) {
        issue(file, `${key} uses ${value.slice(0, 120)} but its zero glyph is missing.`);
      }
    }
  }
}

function checkNames(files: SkinFiles, issue: Inspector) {
  const byCanonicalName = new Map<string, string>();
  const directoryNames = new Map<string, string>();
  for (const file of Object.keys(files)) {
    if (!safePath(file)) {
      issue(file, 'Use a relative archive path with valid cross-platform names.', true);
      continue;
    }
    const path = file.normalize('NFC').toLowerCase();
    const other = byCanonicalName.get(path);
    if (other)
      issue(file, `File name conflicts with ${other} on a case-insensitive installation.`, true);
    else byCanonicalName.set(path, file);
    for (let slash = file.indexOf('/'); slash > 0; slash = file.indexOf('/', slash + 1)) {
      const folder = file.slice(0, slash);
      const key = folder.normalize('NFC').toLowerCase();
      const original = directoryNames.get(key);
      if (!original) directoryNames.set(key, folder);
      else if (original !== folder) issue(file, `Directory name conflicts with ${original}.`, true);
    }
  }
  for (const [key, file] of byCanonicalName) {
    if (directoryNames.has(key))
      issue(file, 'The same name is used as a file and a directory.', true);
  }
  return byCanonicalName;
}

function checkAssets(files: SkinFiles, names: Map<string, string>, issue: Inspector) {
  const frames = new Map<string, Set<number>>();
  const images = new Map<string, Dimensions>();
  const audioFiles = new Map<string, string[]>();
  for (const [path, file] of names) {
    if (imageSuffix.test(path)) {
      const isPng = path.endsWith('.png');
      const info = size(files[file]!, isPng);
      if (info) images.set(path, info);
      else if (isPng) issue(file, 'Could not read dimensions from the PNG header.');
      const frame = animationFrame(path);
      if (frame && Number.isSafeInteger(frame.index)) {
        const density = /@2x\.[^.]+$/u.test(path) ? '@2x' : '';
        const group = frame.group + density;
        const seen = frames.get(group) ?? new Set<number>();
        seen.add(frame.index);
        frames.set(group, seen);
      }
    } else if (audioSuffix.test(path)) {
      const stem = path.replace(audioSuffix, '');
      const alternatives = audioFiles.get(stem) ?? [];
      alternatives.push(file);
      audioFiles.set(stem, alternatives);
    }
  }
  for (const [group, indexes] of frames) {
    const sorted = [...indexes].sort((a, b) => a - b);
    const missing = sorted.findIndex((index, i) => index !== i);
    if (missing !== -1) {
      issue(group, `Frame ${missing} is missing. Later numbered frames may be skipped.`);
    }
  }
  for (const [path, dims] of images) {
    const density = /@2x(?=\.[^.]+$)/u;
    if (!density.test(path)) continue;
    const sd = images.get(path.replace(density, ''));
    if (sd && (sd[0] * 2 !== dims[0] || sd[1] * 2 !== dims[1])) {
      issue(names.get(path)!, '@2x dimensions should be twice the standard-density dimensions.');
    }
  }
  for (const alternatives of audioFiles.values()) {
    if (alternatives.length > 1) {
      const order = (path: string) =>
        path.toLowerCase().endsWith('.wav') ? 0 : path.toLowerCase().endsWith('.mp3') ? 1 : 2;
      alternatives.sort((a, b) => order(a) - order(b));
      issue(
        alternatives[0]!,
        `Several audio formats are present. Stable plays ${alternatives[0]} first.`,
      );
    }
  }
}

/** Examines editable assets without mutating source files or rendering textures. */
export async function inspect(files: SkinFiles): Promise<Issue[]> {
  const warnings: Issue[] = [],
    failures: Issue[] = [];
  let omitted = 0;
  const issue: Inspector = (file, message, fatal = false) => {
    const group = fatal ? failures : warnings;
    if (group.length < 250) group.push({ file, message, fatal });
    else omitted++;
  };
  const names = checkNames(files, issue);
  checkAssets(files, names, issue);
  for (const [path, file] of names) {
    if (path !== 'skin.ini' && !layoutFilename.test(path)) continue;
    try {
      const data = decodeText(files[file]!);
      if (path === 'skin.ini') checkIni(data, file, names, issue);
      else checkLayout(data, file, names, issue);
    } catch {
      issue(file, 'Could not read this configuration file for inspection.');
    }
  }
  const results = [...failures, ...warnings];
  if (omitted)
    results.push({
      file: '',
      message: `${omitted} additional findings were omitted.`,
      fatal: false,
    });
  return results;
}
