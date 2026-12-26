import { SvelteMap } from 'svelte/reactivity';
import { countries } from 'country-flag-icons';
import type { FlagAction, FlagRecord, FlagTarget, Replay, Viewer } from './model.ts';

// One shared entry per numeric account. Never attach old usernames to today's holder.
const identities = new WeakMap<Replay, FlagTarget>();
const records = new SvelteMap<string, FlagRecord>();
const requests = new Map<string, { action: FlagAction }>();
const images = new SvelteMap<string, HTMLImageElement | ImageBitmap>();
export function flagImage(code: string) {
  return images.get(code);
}
export function installWorkerFlag(replay: Replay, code: string, image?: ImageBitmap) {
  replica.set(replay, code);
  if (image) images.set(code, image);
}
const pending = new Set<string>();
const replica = new WeakMap<Replay, string>();
// Skip subdivisions and vendor-specific X codes while retaining Kosovo.
const supported = new Set(countries.filter((code) => /^(?:[A-WYZ][A-Z]|XK)$/.test(code)));

export function identity(r: Replay): FlagTarget {
  let target = identities.get(r);
  if (!target) {
    target = r.auto
      ? 'preview'
      : r.playerId && r.playerId > 1 && !r.playerIdInferred
        ? { account: r.playerId }
        : {
            recording: JSON.stringify([r.hash, r.mode, r.date, r.player, r.score, r.combo, r.mods]),
          };
    identities.set(r, target);
  }
  return target;
}

export function saved(target: FlagTarget) {
  return records.get(JSON.stringify(target));
}

export function flagTarget(replay: Replay): FlagTarget {
  const original = identity(replay);
  const id = typeof original === 'object' && 'recording' in original && saved(original)?.linked;
  return id ? { account: id } : original;
}

export function flagCode(replay: Replay | null) {
  if (!replay) return '';
  const state = saved(flagTarget(replay));
  return replica.get(replay) ?? state?.manual ?? state?.cached ?? '';
}

const display = new Intl.DisplayNames(['en'], { type: 'region' });
export const countryName = (code: string) =>
  supported.has(code) ? display.of(code) || code : code;
export const countryOptions = [...supported]
  .map((value) => ({
    value,
    label: countryName(value) + ' (' + value + ')',
  }))
  .sort((a, b) => a.label.localeCompare(b.label));

async function decode(code: string) {
  if (!supported.has(code) || pending.has(code) || images.has(code)) return;
  pending.add(code);
  try {
    // Only bundled SVG strings may reach the canvas. No profile-supplied URLs.
    const flags: Record<string, string> = await import('country-flag-icons/string/3x2');
    const svg = flags[code]?.replace('<svg ', '<svg width="120" height="80" ');
    if (!svg) return;
    const image = new Image();
    image.src = 'data:image/svg+xml,' + encodeURIComponent(svg);
    await image.decode();
    images.set(code, image);
  } finally {
    pending.delete(code);
  }
}

export function applyReplicaFlag(replay: Replay | null, code: string) {
  if (!replay || replica.get(replay) === code) return;
  replica.set(replay, code);
  void decode(code).catch(() => {});
}

export async function updateFlag(viewer: Viewer, target: FlagTarget, action: FlagAction) {
  if (!viewer.playerFlag) return;
  const key = JSON.stringify(target);
  const prior = requests.get(key);
  if (prior && action === 'read') return;
  const token = { action };
  requests.set(key, token);
  try {
    const value = await viewer.playerFlag(target, action);
    if (!value || requests.get(key) !== token) return;
    // Only tiny saved preferences are cached. Retain no frames, maps or profiles.
    if (records.size >= 128 && !records.has(key)) records.delete(records.keys().next().value!);
    records.set(key, value);
    await decode(value.manual ?? value.cached ?? '');
    if (value.linked && typeof target === 'object' && 'recording' in target) {
      await updateFlag(viewer, { account: value.linked }, 'read');
    }
  } finally {
    if (requests.get(key) === token) requests.delete(key);
  }
}

export function drawFlag(
  ctx: CanvasRenderingContext2D,
  replay: Replay,
  x: number,
  y: number,
  width: number,
  height: number,
) {
  const code = flagCode(replay);
  if (code === 'hidden') return;
  const image = images.get(code);
  ctx.save();
  ctx.beginPath();
  ctx.roundRect(x, y, width, height, Math.min(width, height) * 0.12);
  ctx.clip();
  if (image) ctx.drawImage(image, x, y, width, height);
  else {
    // A neutral, non-national placeholder keeps an unresolved layer selectable.
    ctx.fillStyle = '#263349';
    ctx.fillRect(x, y, width, height);
    ctx.strokeStyle = '#c9d6eb';
    ctx.lineWidth = Math.min(width, height) * 0.05;
    ctx.translate(x + width / 2, y + height / 2);
    const radius = Math.min(width, height) * 0.31;
    ctx.beginPath();
    ctx.arc(0, 0, radius, 0, 2 * Math.PI);
    ctx.moveTo(radius * 0.5, 0);
    ctx.ellipse(0, 0, radius * 0.5, radius, 0, 0, 2 * Math.PI);
    ctx.moveTo(-radius, 0);
    ctx.lineTo(radius, 0);
    ctx.stroke();
  }
  ctx.restore();
}
