import { savedMap } from './pool';
import type { Pair } from './match';
import {
  blankStudio,
  directions,
  defaultFace,
  typefaces,
  gradients,
  makeBook,
  names,
  type Branding,
  type Gradient,
  type Book,
  type Box,
  bounded,
  groupNames,
  groups,
  makeLayouts,
  motions,
  sampleLibrary,
  scenes,
  type Library,
  type MapCard,
  type Studio,
} from './studio';

type Layouts = ReturnType<typeof makeLayouts>;
export type Profile = {
  studio: Studio;
  book: Book;
  layouts: Layouts;
  library: Library;
  group: string;
  count: string;
  roster: Pair<string[]>;
  styles?: Record<string, string>;
};

// Keep the encoded artwork as long as a preview or the public scene retains its bitmap.
const artwork = new WeakMap<ImageBitmap, Blob>();

function bitmap(blob: Blob): Promise<ImageBitmap>;
function bitmap(blob?: Blob): Promise<ImageBitmap | undefined>;
async function bitmap(blob?: Blob) {
  if (blob === undefined) return;
  if (!(blob instanceof Blob) || blob.type !== 'image/png' || blob.size > 16 * 1024 * 1024)
    throw Error('Invalid saved artwork.');
  const image = await createImageBitmap(blob);
  artwork.set(image, blob);
  return image;
}

export async function imageFile(file: File, wide = false): Promise<ImageBitmap> {
  if (!['image/png', 'image/jpeg', 'image/webp'].includes(file.type) || file.size > 8 * 1024 * 1024)
    throw Error('Choose a PNG, JPEG or WebP up to 8 MiB.');
  const image = new Image();
  const url = URL.createObjectURL(file);
  try {
    await new Promise<void>((resolve, reject) => {
      image.onload = () => resolve();
      image.onerror = () => reject(Error('Could not read this image.'));
      image.src = url;
    });
    const { naturalWidth: width, naturalHeight: height } = image;
    if (!width || !height || width * height > 16_777_216)
      throw Error('Choose an image up to 16 megapixels.');
    const scale = Math.min(1, (wide ? 1920 : 640) / Math.max(width, height));
    const canvas = document.createElement('canvas');
    canvas.width = Math.max(1, Math.round(width * scale));
    canvas.height = Math.max(1, Math.round(height * scale));
    const ctx = canvas.getContext('2d');
    if (!ctx) throw Error('Image processing is unavailable.');
    ctx.drawImage(image, 0, 0, canvas.width, canvas.height);
    // Persist only the scaled pixels, without the original filename or metadata.
    const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve));
    if (!blob) throw Error('Could not prepare this image.');
    return bitmap(blob);
  } finally {
    URL.revokeObjectURL(url);
  }
}

export function asset(image?: ImageBitmap) {
  if (!image) return;
  const blob = artwork.get(image);
  if (!blob) throw Error('Choose the missing artwork again before saving.');
  return blob;
}

function copyLayouts(source: Layouts, legacy = false) {
  const layouts = makeLayouts();
  for (const scene of scenes) {
    // Older layouts have no post-game layer. makeLayouts already supplied it.
    if (scene === 'Post-game' && !Object.hasOwn(source, scene)) continue;
    if (legacy && scene === 'Teams' && !source.Teams) continue;
    if (!source[scene]) throw Error('Missing scene.');
  }
  for (const [id, boxes] of Object.entries(source)) {
    if (!validId(id)) throw Error('Invalid scene id.');
    const copy: Record<string, Box> = {};
    for (const [key, { x, y, width, height, hidden, locked }] of Object.entries(boxes)) {
      if (!Object.hasOwn(names, key) && !/^slot-[01]-\d{1,4}$/.test(key)) continue;
      if (
        ![x, y, width, height].every(Number.isFinite) ||
        [hidden, locked].some((v) => v !== undefined && typeof v !== 'boolean')
      )
        throw Error('Invalid layer position.');
      copy[key] = bounded({ x, y, width, height, hidden: !!hidden, locked: !!locked });
    }
    layouts[id] = copy;
  }
  return layouts;
}

function pair(value: unknown) {
  return Array.isArray(value) && value.length === 2;
}

function isCount(value: string) {
  return typeof value === 'string' && /^(?:[1-8]|custom)$/.test(value);
}

function copyRoster(roster: Pair<string[]>, count: string): Pair<string[]> {
  if (!pair(roster)) throw Error('Invalid team roster.');
  function names(team: string[]) {
    if (
      !Array.isArray(team) ||
      !team.length ||
      team.length > 10_000 ||
      (count !== 'custom' && team.length !== Number(count))
    )
      throw Error('Invalid team size.');
    for (const name of team)
      if (typeof name !== 'string' || name.length > 40) throw Error('Invalid player name.');
    return [...team];
  }
  return [names(roster[0]), names(roster[1])];
}

function copyLibrary(
  { group, count, library, roster, styles }: Omit<Profile, 'studio' | 'layouts' | 'book'>,
  active?: Layouts,
) {
  if (
    !groupNames.includes(group) ||
    !isCount(count) ||
    !library ||
    typeof library !== 'object' ||
    Array.isArray(library)
  )
    throw Error('Invalid layout selection.');
  const copy: Library = {};
  for (const name of groupNames) {
    const entries = library[name] ?? {};
    if (typeof entries !== 'object' || Array.isArray(entries)) throw Error('Invalid layout group.');
    const target: Record<string, Layouts> = {};
    copy[name] = target;
    for (const [size, value] of Object.entries(entries)) {
      if (!isCount(size)) throw Error('Invalid layout size.');
      if (active && name === group && size === count) continue;
      target[size] = copyLayouts(value);
    }
  }
  if (active) copy[group]![count] = copyLayouts(active);
  if (!copy[group]![count]) throw Error('Missing active layout.');
  const savedStyles: Record<string, string> = {};
  for (const name of groupNames) {
    const value = styles?.[name];
    if (value && motions.includes(value)) savedStyles[name] = value;
  }
  return { group, count, roster: copyRoster(roster, count), library: copy, styles: savedStyles };
}

function validatePool(pool: Omit<MapCard, 'cover'>[]) {
  if (!Array.isArray(pool) || pool.length > 32) throw Error('Invalid mappool.');
  const ids = new Set<string>();
  const used = new Set<string>();
  for (const { id, group, title, stats, state, slot, beatmapId, rulesetId, revision } of pool) {
    if (slot !== undefined) {
      if (
        typeof slot !== 'string' ||
        !slot.startsWith(group) ||
        !/^(NM|HD|HR|DT|FM|TB)[1-9]\d?$/.test(slot) ||
        used.has(slot)
      )
        throw Error('Invalid pool slot.');
      used.add(slot);
    }
    if (
      (beatmapId !== undefined &&
        (!Number.isInteger(beatmapId) || beatmapId <= 0 || beatmapId > 2147483647)) ||
      (rulesetId !== undefined &&
        (!Number.isInteger(rulesetId) || rulesetId < 0 || rulesetId > 3)) ||
      (revision !== undefined &&
        (!beatmapId || typeof revision !== 'string' || !/^[a-f0-9]{32}$/i.test(revision)))
    )
      throw Error('Invalid pool difficulty.');
    if (
      !id ||
      ids.has(id) ||
      !groups.includes(group) ||
      ![id, title, stats].every((field) => typeof field === 'string') ||
      !['Available', 'Pick 1', 'Pick 2', 'Ban 1', 'Ban 2', 'Played'].includes(state)
    )
      throw Error('Invalid mappool card.');
    ids.add(id);
  }
}

// Only manual settings belong in storage. Whitelist them in both directions.
type Settings = Pick<
  Studio,
  | 'scene'
  | 'title'
  | 'round'
  | 'dim'
  | 'showNames'
  | 'showPP'
  | 'song'
  | 'stats'
  | 'colors'
  | 'motion'
  | 'face'
  | 'bold'
  | 'seeds'
>;
function settings(source: Settings): Settings {
  const {
    scene,
    title,
    round,
    dim,
    showNames,
    showPP,
    song,
    stats,
    colors,
    motion,
    seeds,
    face = defaultFace,
    bold = false,
  } = source;
  if (
    (!scenes.includes(scene) && scene !== 'Title') ||
    !motions.includes(motion) ||
    typeof face !== 'string' ||
    !Object.hasOwn(typefaces, face) ||
    typeof bold !== 'boolean' ||
    !Number.isFinite(dim) ||
    dim < 0 ||
    dim > 1 ||
    typeof showNames !== 'boolean' ||
    typeof showPP !== 'boolean' ||
    !pair(colors) ||
    !pair(seeds) ||
    ![title, round, song, stats, ...colors, ...seeds].every((value) => typeof value === 'string') ||
    !colors.every((color) => color === '' || /^#[0-9a-f]{6}$/i.test(color))
  )
    throw Error('Invalid stream settings.');
  return {
    scene,
    title,
    round,
    dim,
    motion,
    face,
    bold,
    seeds: [seeds[0], seeds[1]],
    showNames,
    showPP,
    song,
    stats,
    colors: [colors[0], colors[1]],
  };
}

function validId(id: string) {
  return (
    typeof id === 'string' &&
    (makeBook().screens.some((s) => s.id === id) || /^custom-[a-f0-9-]{36}$/.test(id))
  );
}
export function gradient(g: Gradient): Gradient {
  const { from, to, direction, enabled, animate, opacity } = g;
  if (
    ![from, to].every((c) => typeof c === 'string' && /^#[0-9a-f]{6}$/i.test(c)) ||
    !directions.includes(direction) ||
    typeof enabled !== 'boolean' ||
    typeof animate !== 'boolean' ||
    !Number.isFinite(opacity) ||
    opacity < 0 ||
    opacity > 1
  )
    throw Error('Invalid gradient.');
  return { from, to, direction, enabled, animate, opacity };
}
function pairOfGradients(g: Pair<Gradient> = gradients()): Pair<Gradient> {
  return [gradient(g[0]), gradient(g[1])];
}
function styleSettings(b: Omit<Branding, 'logo' | 'flags' | 'background'>) {
  const { title, round, colors, showNames, showPP, dim, motion, face, bold } = settings({
    ...blankStudio(),
    ...b,
    scene: 'Title',
  });
  return {
    title,
    round,
    colors,
    showNames,
    showPP,
    dim,
    motion,
    face,
    bold,
    gradients: pairOfGradients(b.gradients),
  };
}
function encodeStyle(b: Branding) {
  return {
    ...styleSettings(b),
    logo: asset(b.logo),
    background: asset(b.background),
    flags: b.flags.map(asset),
  };
}
function screenFields({
  id,
  kind,
  name,
  headline,
  subtitle,
  tint,
}: Omit<Book['screens'][number], 'branding'>) {
  const builtin = makeBook().screens.find((s) => s.id === id);
  if (
    !validId(id) ||
    (builtin && builtin.kind !== kind) ||
    (!scenes.includes(kind) && kind !== 'Title') ||
    ![name, headline, subtitle].every((f) => typeof f === 'string' && f.length <= 180) ||
    !name.trim() ||
    name.length > 40
  )
    throw Error('Invalid scene.');
  return {
    id,
    kind,
    name,
    headline,
    subtitle,
    tint: {
      0: tint?.[0] && gradient(tint[0]),
      1: tint?.[1] && gradient(tint[1]),
    },
  };
}
function encodeBook(book: Book) {
  return {
    selected: book.selected,
    screens: book.screens.map((s) => ({
      ...screenFields(s),
      branding: s.branding && encodeStyle(s.branding),
    })),
  };
}
async function decodeBook(
  value: ReturnType<typeof encodeBook> | undefined,
  kind: Studio['scene'],
): Promise<Book> {
  if (!value) return makeBook(kind);
  const { selected } = value;
  const screens = [...value.screens];
  const result = makeBook().screens.find((s) => s.kind === 'Post-game')!;
  if (!screens.some((s) => s.id === result.id)) {
    if (screens.some((s) => s.name === result.name)) result.name = 'Post-game results';
    screens.push({ ...screenFields(result), branding: undefined });
  }
  const ids = new Set(screens.map((s) => s.id));
  if (
    ids.size !== screens.length ||
    makeBook().screens.some((s) => !ids.has(s.id)) ||
    screens.find((s) => s.id === selected)?.kind !== kind
  )
    throw Error('Invalid scene list.');
  const book: Book = { selected, screens: [] };
  for (const screen of screens) {
    const b = screen.branding;
    const info = screenFields(screen);
    if (!b) {
      book.screens.push(info);
      continue;
    }
    if (!pair(b.flags)) throw Error('Invalid team flags.');
    book.screens.push({
      ...info,
      branding: {
        ...styleSettings(b),
        logo: await bitmap(b.logo),
        background: await bitmap(b.background),
        flags: [await bitmap(b.flags[0]), await bitmap(b.flags[1])],
      },
    });
  }
  return book;
}

function snapshot(profile: Profile) {
  const { studio, layouts } = profile;
  if (!pair(studio.flags)) throw Error('Invalid team flags.');
  validatePool(studio.pool);
  return {
    ...settings(studio),
    gradients: pairOfGradients(studio.gradients),
    book: encodeBook(profile.book),
    ...copyLibrary(profile, layouts),
    logo: asset(studio.logo),
    background: asset(studio.background),
    flags: [asset(studio.flags[0]), asset(studio.flags[1])],
    cover: asset(studio.cover),
    pool: encodePool(studio.pool),
  };
}
type Saved = ReturnType<typeof snapshot>;
type Legacy = Omit<Saved, 'library' | 'group' | 'count' | 'roster' | 'motion' | 'seeds'> & {
  layouts: Layouts;
};

function upgrade(saved: Legacy): Saved {
  const library = sampleLibrary();
  const group = groupNames[0]!;
  library[group]!['1'] = copyLayouts(saved.layouts, true);
  const { motion, seeds } = blankStudio();
  const roster: Pair<string[]> = [[''], ['']];
  return { ...saved, styles: {}, motion, seeds, library, group, count: '1', roster };
}

function record(value?: Saved): Promise<Saved | Legacy | undefined> {
  return new Promise((resolve, reject) => {
    const open = indexedDB.open('toolbox-tournament-client', 1);
    open.onupgradeneeded = () => open.result.createObjectStore('layouts');
    open.onerror = () => reject(open.error);
    open.onsuccess = () => {
      const db = open.result;
      try {
        const tx = db.transaction('layouts', value ? 'readwrite' : 'readonly');
        const store = tx.objectStore('layouts');
        const request = value ? store.put(value, 'stream') : store.get('stream');
        tx.oncomplete = () => resolve(value ?? request.result);
        tx.onabort = () => reject(tx.error ?? Error('Layout storage interrupted.'));
      } catch (error) {
        reject(error);
      } finally {
        db.close();
      }
    };
  });
}

export async function saveProfile(profile: Profile): Promise<void> {
  await record(snapshot(profile));
}

export async function loadProfile(): Promise<Profile> {
  const entry = await record();
  if (!entry) throw Error('Save a stream layout first.');
  const saved = 'library' in entry ? entry : upgrade(entry);
  const { scene, flags, pool } = saved;
  if (!pair(flags)) throw Error('Invalid team flags.');
  validatePool(pool);
  const profile = copyLibrary(saved);
  const book = await decodeBook(saved.book, scene);
  const layouts = profile.library[profile.group]![profile.count]!;
  const studio: Studio = {
    ...blankStudio(),
    ...settings(saved),
    gradients: pairOfGradients(saved.gradients),
    boxes: layouts[book.selected] ?? {},
    logo: await bitmap(saved.logo),
    background: await bitmap(saved.background),
    flags: [await bitmap(flags[0]), await bitmap(flags[1])],
    cover: await bitmap(saved.cover),
  };
  studio.pool = await decodePool(pool);
  return { ...profile, studio, layouts, book };
}
function encodePool(cards: MapCard[]) {
  validatePool(cards);
  return cards.map((card) => ({ ...savedMap(card), cover: asset(card.cover) }));
}
async function decodePool(pool: ReturnType<typeof encodePool>) {
  validatePool(pool);
  return Promise.all(
    pool.map(async ({ cover, ...entry }) => ({ ...savedMap(entry), cover: await bitmap(cover) })),
  );
}

const prefix = 'round/';
function rounds<T>(
  mode: IDBTransactionMode,
  run: (store: IDBObjectStore) => IDBRequest<T>,
): Promise<T> {
  return new Promise((resolve, reject) => {
    const open = indexedDB.open('toolbox-tournament-client', 1);
    open.onupgradeneeded = () => open.result.createObjectStore('layouts');
    open.onerror = () => reject(open.error);
    open.onsuccess = () => {
      const db = open.result;
      try {
        const tx = db.transaction('layouts', mode);
        const request = run(tx.objectStore('layouts'));
        tx.oncomplete = () => resolve(request.result);
        tx.onabort = () => reject(tx.error);
      } catch (err) {
        reject(err);
      } finally {
        db.close();
      }
    };
  });
}
export async function roundNames() {
  const names = await rounds('readonly', (store) => store.getAllKeys());
  return names
    .filter((n): n is string => typeof n === 'string' && n.startsWith(prefix))
    .map((n) => n.slice(prefix.length));
}
export async function saveRound(name: string, cards: MapCard[], replace: boolean) {
  if (!name.trim() || name.length > 64 || !cards.length)
    throw Error('Choose a round name and add maps first.');
  const data = encodePool(cards);
  await rounds('readwrite', (store) =>
    replace ? store.put(data, prefix + name) : store.add(data, prefix + name),
  );
}
export async function loadRound(name: string) {
  const data = await rounds('readonly', (store) => store.get(prefix + name));
  return decodePool(data);
}
export async function deleteRound(name: string) {
  await rounds('readwrite', (store) => store.delete(prefix + name));
}
