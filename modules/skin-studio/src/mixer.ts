import type { Files } from './desktop';
import { animationFrame } from './catalog-assets';
import { imageUrl, isImage, isSound } from './draft';
import { decodedSize } from './artwork-pixels';
export const slot = (file: string) =>
  animationFrame(file)?.group ??
  file.replace(/(?:@2x)?\.(?:png|jpe?g|webp|ogg|wav|mp3)$/i, '').toLowerCase();
export const keyOf = (file: string) => (isSound(file) ? 'sound:' : 'image:') + slot(file);
const collator = new Intl.Collator('en', { numeric: true, sensitivity: 'base' });
export function groupSlots(names: string[]) {
  const slots = new Map<string, string[]>();
  for (const name of names) {
    if (!isSound(name) && !isImage(name)) continue;
    const key = keyOf(name);
    const members = slots.get(key) ?? [];
    members.push(name);
    slots.set(key, members);
  }
  for (const members of slots.values()) members.sort(collator.compare);
  return slots;
}
export function display(files: Files, names: string[], fps?: number, knownBytes?: number) {
  const first = names[0]!;
  const bytes = knownBytes || names.reduce((n, key) => n + decodedSize(files[key] ?? ''), 0);
  const size =
    bytes > 1048576 ? (bytes / 1048576).toFixed(2) + ' MiB' : (bytes / 1024).toFixed(1) + ' KiB';
  const sound = isSound(first);
  const hd = names.filter((key) => /@2x\./i.test(key));
  const density = hd.length === 0 ? '1×' : hd.length === names.length ? '2×' : '1× + 2×';
  const frames = new Map<number, string>();
  for (const name of names) {
    const frame = animationFrame(name);
    if (frame && (!frames.has(frame.index) || !hd.includes(name))) frames.set(frame.index, name);
  }
  const sequence = [...frames.entries()].sort((a, b) => a[0] - b[0]).map((pair) => pair[1]);
  const id = slot(first);
  const fixed =
    /^(?:(?:taiko-|mania-)?hit(?:0|50|100k?|200|300[kg]?)|sliderendmiss|slidertickmiss)$/i.test(id);
  const variable =
    /^(sliderb|pippidon|mania-note|lighting[NL]|taiko(?:big|hit)circleoverlay|comboburst)/i.test(
      id,
    );
  const rate = fixed ? 60 : fps && fps > 0 ? fps : sequence.length;
  const count = sequence.length;
  const info = [
    sound ? first.split('.').at(-1)?.toUpperCase() : density,
    count
      ? count +
        ' frames · ' +
        (variable ? 'game timing' : Math.round((count * 1000) / rate) + ' ms')
      : '',
    size,
  ]
    .filter(Boolean)
    .join(' · ');
  const url = (file: string) => (files[file] && isImage(file) ? imageUrl(file, files[file]!) : '');
  return {
    info,
    density: /@2x\./i.test(sequence[0] ?? first) ? 2 : 1,
    frames: sequence.every((f) => files[f]) ? sequence.map(url) : [],
    src: url(sequence[0] ?? first) || url(first),
    fps: rate,
    count,
  };
}
export function replacement(base: Files, target: string, files: Files, names: string[]) {
  if (!target || !names.length || names.some((f) => !files[f]))
    throw Error('Missing asset. Refresh the source.');
  const [kind, ...parts] = target.split(':');
  const stem = parts.join(':');
  if (
    !stem ||
    stem.includes('..') ||
    stem.startsWith('/') ||
    names.some((f) => isSound(f) !== (kind === 'sound'))
  )
    throw Error('Choose a compatible slot.');
  const next = { ...base };
  for (const old of Object.keys(next))
    if (keyOf(old) === target && (isSound(old) || isImage(old))) delete next[old];
  const seen = new Set<string>();
  for (const file of names) {
    const name = slot(file) === stem ? file : stem + file.slice(slot(file).length);
    if (keyOf(name) !== target || seen.has(name.toLowerCase()))
      throw Error('This sequence uses a different naming convention. Choose a matching animation.');
    seen.add(name.toLowerCase());
    next[name] = files[file]!;
  }
  return next;
}
