import type { Draft } from './draft';
import { layers, type Layer } from './layout';
import { skinPath } from './layout-text';
import type { Files } from './desktop';

type Move = { id: string; op: 'up' | 'down' | 'duplicate' | 'delete' };

// Native indices are positional. Assign identities in the draft manifest only,
// including descendants of a reordered group. Never write Studio IDs into osu! JSON.
export function shifted(path: string, move?: Move): string | undefined {
  if (!move) return path;
  const cut = Math.max(move.id.lastIndexOf(':'), move.id.lastIndexOf('.')) + 1;
  const prefix = move.id.slice(0, cut);
  if (!path.startsWith(prefix)) return path;
  const target = Number(move.id.slice(cut));
  const parts = path.slice(cut).split('.');
  const index = Number(parts[0]);
  let next = index;
  if (move.op === 'delete') {
    if (index === target) return;
    if (index > target) next--;
  } else if (move.op === 'duplicate') {
    if (index > target) next++;
  } else {
    const neighbor = target + (move.op === 'up' ? -1 : 1);
    if (index === target) next = neighbor;
    if (index === neighbor) next = target;
  }
  parts[0] = String(next);
  return prefix + parts.join('.');
}

export function identities(d: Draft, files: Files, mode: number, move?: Move) {
  if (d.client !== 'lazer') return;
  const hud = 'MainHUDComponents.json';
  if (!move && files[skinPath(files, hud) ?? hud] === d.files[skinPath(d.files, hud) ?? hud])
    return d.hudKeys;
  return remapKeys(d.hudKeys, layers(d.files, mode), layers(files, mode), move);
}

export function remapKeys(
  keys: Draft['hudKeys'],
  previous: Layer[],
  current: Layer[],
  move?: Move,
) {
  const result = { ...keys };
  for (const l of previous) delete result[l.id];
  for (const l of previous) {
    const next = shifted(l.id, move);
    if (next) result[next] = keys?.[l.id] ?? l.id;
  }
  for (const l of current) result[l.id] ??= crypto.randomUUID();
  return result;
}

// Layout replacement changes the meaning of every affected HUD address.
// Keep untouched mode keys, and never move an existing favorite to a new widget.
export function replacementIdentities(d: Draft, files: Files, mode: number) {
  const keys = { ...d.hudKeys };
  const replaced = ['global:', ['osu:', 'taiko:', 'fruits:', 'mania:'][mode]!];
  for (const id of Object.keys(keys))
    if (replaced.some((prefix) => id.startsWith(prefix))) delete keys[id];
  for (const layer of layers(files, mode)) keys[layer.id] = crypto.randomUUID();
  return keys;
}
