import { drawingSurface } from './gpu.ts';
import type { Beatmap, Replay, Skin } from './model.ts';
import type { Scene } from './brush.ts';
import { before, constantVelocity } from './drum.ts';
import { rateAt } from './clock.ts';
import { clamp } from './playfield.ts';
import { animated } from './skin.ts';
import { assetName, cssColor } from './skin-layout.ts';

export const defaultManiaSpeed = 8;
const changes = new WeakMap<Replay, { time: number; value: number }[]>();

// Stable writes the BPM-relative speed in frame Y. The fixed-speed setting
// factors out both the dominant BPM and rate mods. Lazer exports zero.
export function recordedScroll(replay: Replay, map: Beatmap, time: number) {
  if (replay.mode !== 3 || replay.auto || !map.timing?.length) return;
  let speeds = changes.get(replay);
  if (!speeds) {
    speeds = [];
    for (const [time, , value] of replay.frames) {
      if (value > 0 && Number.isFinite(value) && speeds.at(-1)?.value !== value)
        speeds.push({ time, value });
    }
    changes.set(replay, speeds);
  }
  const current = speeds[Math.max(0, before(speeds, time) - 1)];
  if (!current) return;
  const bpm = constantVelocity(map) * 60;
  const speed = Math.round((current.value * bpm * replay.rate) / 10) / 10;
  return speed >= 1 && speed <= 40 ? speed : undefined;
}

// DrawableManiaRuleset.ComputeScrollTime uses 11485 ms at speed 1.
// The 402-unit default target fixes the physical speed even when a skin
// changes HitPosition. chart.scroll integrates relative to a 500 ms beat.
export function maniaScroll(s: Pick<Scene, 'map' | 'replay' | 'time' | 'maniaSpeed'>) {
  const { map, replay, time } = s;
  const speed = clamp(
    s.maniaSpeed ?? recordedScroll(replay, map, time) ?? defaultManiaSpeed,
    1,
    40,
  );
  const base = map.timing?.length ? constantVelocity(map) / 2 : 1;
  const constant = replay.lazer?.mods?.some((mod) => mod.acronym === 'CS');
  const units = (402 * speed) / (11485 * rateAt(map, replay, time) * (constant ? 1 : base));
  return { units, constant };
}

export function maniaMotion(s: Pick<Scene, 'map' | 'replay' | 'data' | 'time' | 'maniaSpeed'>) {
  const { data, time } = s;
  const { units, constant } = maniaScroll(s);
  const now = constant ? time : data.scroll(time);
  const distance = (t: number) => ((constant ? t : data.scroll(t)) - now) * units;
  const limit = constant ? now + 480 / units : data.scroll(now + 480 / units, true);
  const visible = data.visible(time - 160, limit);
  return { distance, visible, limit };
}

type Settings = ReadonlyMap<string, string>;

// All stage dimensions below are in stable's 480-high coordinate system.
// The canvas applies the same transform to every sprite and both note ends.
export function maniaLayout(skin: Skin, columns: number, screenWidth: number) {
  const settings = skin.legacy?.mania.get(columns);
  const values = (key: string) => settings?.get(key)?.split(',').map(Number) ?? [];
  const read = (value: number | undefined, fallback: number, min = 0, max = 480) =>
    value !== undefined && Number.isFinite(value) ? clamp(value, min, max) : fallback;
  const widths = values('columnwidth');
  const gaps = values('columnspacing');
  const lines = values('columnlinewidth');
  const legacy = !!settings || !!skin.images['mania-key1'] || !!skin.images['mania-note1'];
  const width = Array.from({ length: columns }, (_, i) =>
    read(widths[i] ?? (widths.length === 1 ? widths[0] : undefined), legacy ? 30 : 56, 2, 240),
  );
  const heightScale =
    read(values('widthfornoteheightscale')[0], Math.min(...width), 0, 240) || Math.min(...width);
  let total = 0;
  const lanes = width.map((w, i) => {
    const x = total;
    total += w + (i === columns - 1 ? 0 : read(gaps[i], 0, 1 - w, 240));
    return {
      x,
      width: w,
      background: cssColor(settings?.get('colour' + (i + 1))) ?? (legacy ? '#000000' : '#09132add'),
      light: cssColor(settings?.get('colourlight' + (i + 1))),
      left: read(lines[i], legacy ? 2 : 1, 0, 40),
      right: read(lines[i + 1], legacy ? 2 : 1, 0, 40),
    };
  });
  const fit = Math.min(1, screenWidth / total);
  const free = Math.max(0, screenWidth - total * fit);
  const start = values('columnstart')[0];
  const left = start !== undefined && start >= 0 && start <= free ? start : free / 2;
  return {
    legacy,
    settings,
    lanes,
    left,
    fit,
    width: total,
    heightScale: heightScale * fit,
    line: read(values('hitposition')[0], 402),
    light: read(values('lightposition')[0], 413),
    score: read(values('scoreposition')[0], legacy ? 300 : 160),
    bar: read(values('barlineheight')[0], legacy ? 1.2 : 0, 0, 40),
    upsideDown: settings?.get('upsidedown') === '1',
  };
}

export function variant(columns: number, lane: number, settings?: Settings) {
  if (lane === (columns - 1) / 2) return 's';
  if (columns > 4 && columns % 2 === 0) {
    const special = settings?.get('specialstyle');
    if ((special === '1' && lane === 0) || (special === '2' && lane === columns - 1)) return 's';
  }
  return Math.min(lane, columns - lane - 1) % 2 ? '2' : '1';
}

// The same lookup covers explicit paths (including animation prefixes),
// per-column overrides and the legacy 1/2/S fallback naming scheme.
export function maniaArt(
  skin: Skin,
  columns: number,
  key: string,
  fallback: string,
  time = 0,
  repeat = true,
) {
  const settings = skin.legacy?.mania.get(columns);
  const value = settings?.get(key);
  const path =
    value &&
    assetName(value)
      .replace(/^"|"$/g, '')
      .replace(/\.(?:png|webp|jpe?g)$/, '')
      .replace(/@2x$/, '');
  const name = path && (skin.images[path] || skin.animations?.[path]) ? path : fallback;
  const frames = skin.animations?.[name];
  let image = animated(skin, name, time, repeat);
  if (frames?.length) {
    const fps = key.startsWith('hit')
      ? 20
      : key === 'stagelight'
        ? clamp(Number(settings?.get('lightframepersecond')) || 60, 1, 240)
        : key === 'lightingn' || key === 'lightingl'
          ? Math.min(60, frames.length / 0.17)
          : 0;
    if (fps) {
      const index = Math.floor((Math.max(0, time) * fps) / 1000);
      image = frames[repeat ? index % frames.length : Math.min(index, frames.length - 1)];
    }
  }
  if (!image?.naturalWidth) return;
  const density = skin.density?.[name + '-0'] ?? skin.density?.[name] ?? 1;
  return { image, width: image.naturalWidth / density, height: image.naturalHeight / density };
}

const noteColors = new WeakMap<HTMLImageElement, string | null>();
function noteColor(image: HTMLImageElement) {
  if (noteColors.has(image)) return noteColors.get(image);
  if (typeof document === 'undefined' && typeof OffscreenCanvas === 'undefined') return;
  const canvas = drawingSurface(16, 16);
  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  ctx.drawImage(image, 0, 0, 16, 16);
  const pixels = ctx.getImageData(0, 0, 16, 16).data;
  let weight = 0,
    red = 0,
    green = 0,
    blue = 0;
  // Ignore transparent padding and prefer the coloured face to dark outlines.
  for (let i = 0; i < pixels.length; i += 4) {
    const r = pixels[i]!,
      g = pixels[i + 1]!,
      b = pixels[i + 2]!;
    const peak = Math.max(r, g, b);
    const amount = pixels[i + 3]! * (peak - Math.min(r, g, b) + peak / 8);
    weight += amount;
    red += r * amount;
    green += g * amount;
    blue += b * amount;
  }
  const color = weight
    ? '#' +
      [red, green, blue]
        .map((v) =>
          Math.round(v / weight)
            .toString(16)
            .padStart(2, '0'),
        )
        .join('')
    : null;
  noteColors.set(image, color);
  return color;
}

export function maniaLaneColor(skin: Skin, columns: number, lane: number) {
  const settings = skin.legacy?.mania.get(columns);
  const name = variant(columns, lane, settings);
  const art = maniaArt(skin, columns, 'noteimage' + lane, 'mania-note' + name);
  return (
    (art && noteColor(art.image)) ??
    cssColor(settings?.get('colourlight' + (lane + 1)))?.slice(0, 7) ??
    skin.colors[(name === 's' ? 2 : name === '1' ? 0 : 1) % skin.colors.length] ??
    '#f2f8ff'
  );
}
