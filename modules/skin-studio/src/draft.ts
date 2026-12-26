import type { InstalledSkin } from '@osu-toolbox/module-replay-viewer/desktop';
import { isSkinSidecar } from '@osu-toolbox/module-replay-viewer/skin-layout';
import type { Files } from './desktop';
import { skinPath, encodeSkinText, decodeSkinText } from './layout-text';
import { exportHud } from './layout';
import { family } from './catalog';
export type Client = 'stable' | 'lazer';
export type Reference = {
  id: string;
  name: string;
  client: Client;
  installed?: InstalledSkin;
  signature: string;
};
export type Draft = Reference & {
  files: Files;
  wrapper: string;
  disabled?: Files;
  hudKeys?: Record<string, string>;
};
export type Favorite = Reference & { asset: string };
export function readText(files: Files, name = 'skin.ini') {
  const path = skinPath(files, name);
  return path ? decodeSkinText(files[path]!) : '';
}
export function setText(files: Files, name: string, value: string) {
  const path = skinPath(files, name) ?? name;
  return { ...files, [path]: encodeSkinText(value, files[path]) };
}
export function unwrap(files: Files) {
  const keys = Object.keys(files);
  const first = keys[0]?.split('/')[0] + '/';
  const wrapper = keys.length && keys.every((key) => key.startsWith(first)) ? first : '';
  return {
    files: Object.fromEntries(keys.map((key) => [key.slice(wrapper.length), files[key]!])),
    wrapper,
  };
}
export function archive(d: Draft) {
  return Object.fromEntries(
    Object.entries(d.client === 'lazer' ? exportHud(d.files) : d.files).map(([file, data]) => [
      d.wrapper + file,
      data,
    ]),
  );
}

/** Prefix reserved by the native filename validator. Include the ruleset and
 * native type so reordering never silently points at a different widget type. */
export function layerKey(layer: { id: string; name: string }, mode: number, d: Draft) {
  return 'hud:' + mode + ':' + (d.hudKeys?.[layer.id] ?? layer.id) + ':' + layer.name;
}
export const layerTitle = (key: string) =>
  key.startsWith('hud:') ? key.split(':').at(-1)! + ' · HUD' : key;
export function title(files: Files) {
  try {
    const ini = readText(files);
    const info = JSON.parse(readText(files, 'skininfo.json') || '{}') as { Name?: string };
    return String(info.Name || ini.match(/^[ \t]*Name[ \t]*:[ \t]*(.*)$/im)?.[1] || '').trim();
  } catch {
    return '';
  }
}
export function patchIni(ini: string, section: string, key: string, value: string, keys?: number) {
  // Even indices hold physical lines. Odd indices retain their individual terminators.
  const lines = ini.split(/(\r\n|\r|\n)/);
  const heading = /^[ \t]*\[([^\]\r\n]+)\][ \t]*(?:\/\/.*)?$/;
  const sectionName = section.toLowerCase();
  const setting = key.toLowerCase();
  let start = -1,
    end = lines.length;
  let hasKeys = false;
  for (let i = 0; i < lines.length; i += 2) {
    const next = heading.exec(lines[i]!);
    if (next) {
      if (start >= 0 && (keys === undefined || hasKeys)) {
        end = i;
        break;
      }
      start = next[1]?.trim().toLowerCase() === sectionName ? i : -1;
      hasKeys = false;
    } else if (start >= 0 && keys !== undefined) {
      const keyCount = /^[ \t]*keys[ \t]*:[ \t]*(\d+)[ \t]*(?:\/\/.*)?$/i.exec(lines[i]!);
      if (keyCount) hasKeys = Number(keyCount[1]) === keys;
    }
  }
  if (start < 0 || (keys !== undefined && !hasKeys)) {
    const nl = lines.at(-2) ?? '\n';
    return (
      ini +
      (lines.at(-1) ? nl : '') +
      '[' +
      section +
      ']' +
      nl +
      (keys !== undefined ? 'Keys: ' + keys + nl : '') +
      key +
      ': ' +
      value +
      nl
    );
  }
  for (let i = start + 2; i < end; i += 2) {
    const parts = /^([ \t]*([^:]+?)[ \t]*:[ \t]*)(.*?)([ \t]*(?:\/\/.*)?)$/.exec(lines[i]!);
    if (parts?.[2]?.trim().toLowerCase() === setting) {
      lines[i] = parts[1] + value + parts[4];
      return lines.join('');
    }
  }
  const added = key + ': ' + value;
  const localNewline = lines[start + 1];
  if (localNewline) lines.splice(start + 2, 0, added, localNewline);
  else lines.push(lines[start - 1] ?? '\n', added);
  return lines.join('');
}
export function rename(files: Files, name: string) {
  let next = setText(files, 'skin.ini', patchIni(readText(files), 'General', 'Name', name));
  if (skinPath(files, 'skininfo.json')) {
    const info = JSON.parse(readText(files, 'skininfo.json'));
    if (!info || typeof info !== 'object' || Array.isArray(info))
      throw Error('Repair skininfo.json before renaming this skin.');
    next = setText(next, 'skininfo.json', JSON.stringify({ ...info, Name: name }, null, 2));
  }
  return next;
}
export const isSound = (file: string) => /\.(wav|ogg|mp3)$/i.test(file);
export const isImage = (file: string) => /\.(png|jpg|jpeg|webp)$/i.test(file);
export const media = (files: Files) =>
  Object.keys(files)
    .filter((key) => (isImage(key) || isSound(key)) && !isSkinSidecar(key, files[key]!))
    .sort((a, b) => a.localeCompare(b, undefined, { numeric: true }));
export function imageUrl(file: string, content: string) {
  return (
    'data:image/' +
    (/\.png$/i.test(file) ? 'png' : /\.webp$/i.test(file) ? 'webp' : 'jpeg') +
    ';base64,' +
    content
  );
}
export function merge(files: Files, other: Files, selected: string[], related: boolean) {
  const keys = new Set(selected.map(family));
  const matches = (key: string) =>
    related
      ? keys.has(family(key))
      : selected.some((item) =>
          isSound(item) && isSound(key)
            ? item.replace(/\.\w+$/, '').toLowerCase() === key.replace(/\.\w+$/, '').toLowerCase()
            : item.toLowerCase() === key.toLowerCase(),
        );
  const next = { ...files };
  for (const key of media(files)) if (matches(key)) delete next[key];
  for (const key of media(other)) if (matches(key)) next[key] = other[key]!;
  return next;
}
export function reference(d: Reference): Reference {
  const { id, name, client, signature, installed } = d;
  return { id, name, client, signature, installed };
}
export function matches(f: Favorite, d: Reference) {
  return (
    f.id === d.id ||
    !!(f.installed && d.installed && f.installed.id === d.installed.id && f.client === d.client)
  );
}
