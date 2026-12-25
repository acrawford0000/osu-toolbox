import { arc, fill, light, rect, sprite, stroke, type Context, type Scene } from './brush.ts';
import { before, timingAt } from './drum.ts';
import { clamp } from './playfield.ts';
import { analysisFor } from './review.ts';
import { estimateText, livePp, playbackLabel } from './performance.ts';
import { points, windows } from './windows.ts';
import { rateAt } from './clock.ts';
import { animated, skinImage } from './skin.ts';
import { drawFlag } from './flags.ts';
import {
  beatmapText,
  assetName,
  cssColor,
  finite,
  progressSize,
  skinFont,
  string,
  type Drawable,
} from './skin-layout.ts';
import type { Beatmap, Skin, Replay } from './model.ts';
import { pressesPerSecond, skinInput } from './skin-input.ts';

export type SkinArea = { x: number; y: number; width: number; height: number; unit: number };

type Judgement = {
  time: number;
  lastGrade: number;
  error: number | null;
  result: number;
  combo: number;
  value: number;
  movingError: number;
  varianceSum: number;
  successes: number;
  counts: readonly number[];
  judged: number;
  legacyScore?: number;
};
// Stable ScoreV1 uses the original difficulty before mods. The native map
// projection doesn't include drain breaks, so live scores remain estimates.
function scoreMultiplier(map: Beatmap, replay: Replay) {
  if (replay.mode !== 0 || replay.version >= 30_000_000 || replay.mods & (1 << 29) || replay.auto)
    return;
  const duration = Math.max(1, (map.objects.at(-1)?.end ?? 0) - (map.objects[0]?.time ?? 0));
  const density = Math.min(16, (map.objects.length * 8000) / duration);
  const difficulty = Math.round((((map.hp ?? 5) + map.cs + map.od + density) * 5) / 38);
  const mods = replay.mods;
  let factor = 1;
  if (mods & 1) factor *= 0.5;
  if (mods & 2) factor *= 0.5;
  if (mods & 8) factor *= 1.06;
  if (mods & 16) factor *= 1.06;
  if (mods & (64 | 512)) factor *= 1.12;
  if (mods & 256) factor *= 0.3;
  if (mods & 1024) factor *= 1.12;
  if (mods & 4096) factor *= 0.9;
  return (difficulty * factor) / 25;
}
const byMap = new WeakMap<Beatmap, WeakMap<Replay, Judgement[]>>();
export function skinJudgements(s: Scene) {
  let cache = byMap.get(s.map);
  if (!cache) {
    cache = new WeakMap();
    byMap.set(s.map, cache);
  }
  const cached = cache.get(s.replay);
  if (cached) return cached;
  const { events } = analysisFor(s.map, s.replay);
  let combo = 0,
    value = 0,
    judged = 0,
    mean = 0,
    varianceSum = 0,
    movingError = 0,
    successes = 0;
  const counts = [0, 0, 0, 0, 0, 0];
  const multiplier = scoreMultiplier(s.map, s.replay);
  let score = 0,
    lastGrade = -1;
  const results = events.map(
    (
      { time, error, result, counts: scored, combo: change, bonus, sliderEnd, catchResult },
      index,
    ) => {
      const previous = combo;
      score += bonus ?? 0;
      if (change === 'add') combo++;
      else if (change === 'break') combo = 0;
      if (scored) {
        lastGrade = index;
        if (multiplier !== undefined) {
          const base = points(s.replay.mode, result) * 300;
          score += Math.round(
            base * (1 + Math.max(0, (sliderEnd ? combo : previous) - 1) * multiplier),
          );
        }
        judged++;
        value += points(s.replay.mode, result, s.replay.version >= 30_000_000);
        // Tiny misses reduce accuracy without adding a combo miss.
        if (catchResult !== 'small_tick_miss') counts[result] = counts[result]! + 1;
      }
      // Replay offsets are recorded in map time. Normalize for the play's
      // rate so double-time and half-time use the same real-time UR units.
      const timed = error !== null && result > 0;
      if (timed) {
        const offset = error / rateAt(s.map, s.replay, time);
        successes++;
        const delta = offset - mean;
        mean += delta / successes;
        varianceSum += delta * (offset - mean);
        movingError = 0.9 * movingError + 0.1 * error;
      }
      return {
        time,
        lastGrade,
        error: timed ? error : null,
        result,
        combo,
        value,
        judged,
        movingError,
        varianceSum,
        successes,
        legacyScore: multiplier === undefined ? undefined : score,
        counts: [...counts],
      };
    },
  );
  cache.set(s.replay, results);
  return results;
}

function paintText(s: Scene, d: Drawable, input: string, size: number, width?: number) {
  const { ctx } = s;
  const text = input.slice(0, 256);
  const weight = Math.max(300, finite(d.settings.text_weight, 400, 900));
  ctx.font = skinFont(finite(d.settings.font, 1), weight, size);
  ctx.textBaseline = 'middle';
  ctx.textAlign = 'left';
  ctx.fillStyle = cssColor(d.settings.text_colour) ?? light;
  const measured = ctx.measureText(text).width;
  const w = width === undefined ? measured : Math.min(measured, width);
  if (d.name.startsWith('Toolbox') || d.name.startsWith('Legacy')) {
    ctx.lineWidth = Math.max(1.5, size / 10);
    ctx.strokeStyle = '#061022e0';
    ctx.strokeText(text, -d.origin[0] * w, (0.5 - d.origin[1]) * size, w || undefined);
  }
  ctx.fillText(text, -d.origin[0] * w, (0.5 - d.origin[1]) * size, w || undefined);
}

function digits(
  s: Scene,
  d: Drawable,
  prefix: string,
  value: string,
  size: number,
  estimate = false,
) {
  const fallback = estimate ? '≈' + value : value;
  const glyphs = [...value].map((c) =>
    skinImage(s.skin, prefix + '-' + ({ '.': 'dot', '%': 'percent', '×': 'x' }[c] ?? c)),
  );
  if (!glyphs.length || glyphs.some((img) => !img)) {
    paintText(s, d, fallback, size);
    return;
  }
  const { ctx, skin } = s;
  const height = Math.max(...glyphs.map((img) => img!.height));
  const fixed =
    d.name === 'LegacyScoreCounter' || d.name === 'LegacyAccuracyCounter'
      ? skinImage(skin, prefix + '-5')?.width
      : 0;
  const overlap =
    (d.name.endsWith('ComboCounter') ? skin.legacy?.comboOverlap : skin.legacy?.scoreOverlap) ?? 0;
  const widths = glyphs.map((img, i) => (/\d/.test(value[i]!) && fixed) || img!.width);
  const advances = widths.map((w) => Math.max(1, w - overlap));
  const mark = estimate ? size * 0.6 : 0;
  const width =
    advances.reduce((total, item) => total + item, 0) + (widths.at(-1)! - advances.at(-1)!) + mark;
  const y = -d.origin[1] * height;
  let left = -d.origin[0] * width;
  if (estimate) {
    ctx.save();
    ctx.translate(left, y + height / 2);
    paintText(s, { ...d, origin: [0, 0.5] }, '≈', size * 0.7, mark);
    ctx.restore();
    left += mark;
  }
  glyphs.forEach((img, i) => {
    sprite(
      ctx,
      img!.image,
      left + widths[i]! / 2,
      y + height - img!.height / 2,
      img!.width,
      img!.height,
    );
    left += advances[i]!;
  });
}

// Reuse the replay's density bins. Only the played fraction changes per frame.
const graphs = new WeakMap<number[], Map<number, Path2D>>();
function densityGraph(bins: number[], columns: number) {
  let variants = graphs.get(bins);
  if (!variants) graphs.set(bins, (variants = new Map()));
  const cached = variants.get(columns);
  if (cached) return cached;
  const counts = new Uint32Array(columns);
  bins.forEach((n, i) => {
    const x = Math.floor((i * columns) / bins.length);
    counts[x] = counts[x]! + n;
  });
  const max = Math.max(1, ...counts);
  const path = new Path2D();
  counts.forEach((n, x) => {
    for (let y = 0; y < Math.ceil((6 * n) / max); y++) path.rect(x * 5, -5 * (y + 1), 4, 4);
  });
  if (variants.size >= 4) variants.clear();
  variants.set(columns, path);
  return path;
}

function progress(s: Scene, d: Drawable, end: number, regionWidth: number) {
  const { ctx } = s;
  const first = s.map.objects[0]?.time ?? 0;
  const intro = s.time < first;
  const t = intro ? 0 : clamp((s.time - first) / Math.max(1, end - first));
  if (d.name === 'LegacySongProgress') {
    const r = 15.5;
    const x = r * (1 - 2 * d.origin[0]) - (s.skin.client === 'stable' ? 12 : 0),
      y = r * (1 - 2 * d.origin[1]);
    const start = s.replay.frames[0]?.[0] ?? 0;
    const portion = intro ? 1 - clamp((s.time - start) / Math.max(1, first - start)) : t;
    arc(ctx, x, y, r);
    stroke(ctx, light, 1.25);
    ctx.beginPath();
    ctx.moveTo(x, y);
    ctx.arc(x, y, r - 1, -Math.PI / 2, ((intro ? -2 : 2) * portion - 0.5) * Math.PI, intro);
    ctx.closePath();
    fill(ctx, intro ? '#c7ff2f99' : '#ffffff99');
    arc(ctx, x, y, 1.5);
    fill(ctx, light);
    return;
  }
  if (d.name === 'ArgonSongProgress') {
    const { width, height } = progressSize(d.name, d.width, d.settings, regionWidth)!;
    const label = d.settings.show_time !== false;
    const h = 10;
    const x = -width * d.origin[0];
    const top = -height * d.origin[1];
    const y = top + (label ? 22 : 0);
    const colour = cssColor(d.settings.accent_colour) ?? light;
    rect(ctx, x, y, width, h, h / 2, '#223344a0');
    if (t) rect(ctx, x, y, width * t, h, h / 2, colour);
    arc(ctx, x + width * t, y + h / 2, 4);
    fill(ctx, colour);
    if (label) {
      ctx.save();
      ctx.translate(x + width / 2, top);
      paintText(s, { ...d, origin: [0.5, 0] }, clock(s.time) + ' / ' + clock(end), 18);
      ctx.restore();
    }
    return;
  }
  if (d.name === 'DefaultSongProgress') {
    const { width, height } = progressSize(d.name, d.width, d.settings, regionWidth)!;
    if (width <= 0) return;
    const graph = d.settings.show_graph !== false;
    const showTime = d.settings.show_time !== false;
    const left = -width * d.origin[0];
    const y = height * (1 - d.origin[1]) - 5;
    const accent = cssColor(d.settings.accent_colour) ?? '#95dcff';
    ctx.save();
    ctx.translate(left, y);
    if (graph) {
      const columns = Math.max(1, Math.min(160, Math.floor(width / 5)));
      const path = densityGraph(analysisFor(s.map, s.replay).density, columns);
      ctx.save();
      ctx.scale(width / (5 * columns), 1);
      ctx.fillStyle = '#ffffff55';
      ctx.fill(path);
      ctx.beginPath();
      ctx.rect(0, -30, t * columns * 5, 30);
      ctx.clip();
      ctx.fillStyle = accent;
      ctx.fill(path);
      ctx.restore();
    }
    ctx.fillStyle = '#ffffff55';
    ctx.fillRect(0, 0, width, 5);
    ctx.fillStyle = accent;
    ctx.fillRect(0, 0, width * t, 5);
    if (showTime) {
      ctx.translate(0, graph ? -41 : -11);
      paintText(s, { ...d, origin: [0, 0.5] }, clock(s.time), 15, width / 2);
      ctx.translate(width, 0);
      paintText(s, { ...d, origin: [1, 0.5] }, clock(end), 15, width / 2);
    }
    ctx.restore();
    return;
  }
  const width = d.settings.use_relative_size ? (d.width ?? 1) * regionWidth : (d.width ?? 210);
  const x = -width * d.origin[0],
    y = -4 * d.origin[1];
  rect(ctx, x, y, width, 4, 2, '#ffffff42');
  if (width * t > 0.25)
    rect(ctx, x, y, width * t, 4, 2, cssColor(d.settings.accent_colour) ?? light);
  if (d.settings.show_time !== false) paintText(s, d, clock(s.time), 11);
}

function argonNumber(s: Scene, d: Drawable, value: string, label: string, size: number) {
  const { ctx } = s;
  const labelHeight = d.settings.show_label === false ? 0 : 22;
  const width = Math.max(size * value.length * 0.6, labelHeight ? label.length * 8 : 0);
  const x = -width * d.origin[0];
  const y = -(size + labelHeight) * d.origin[1];
  const align = { ...d, origin: [d.origin[0], 0] as [number, number] };
  ctx.save();
  ctx.translate(x + width * d.origin[0], y);
  if (labelHeight) {
    paintText(s, { ...align, settings: { text_colour: '#9bdcff' } }, label, 15);
    ctx.translate(0, labelHeight);
  }
  const faint = clamp(finite(d.settings.wireframe_opacity, 0.25));
  if (faint && /^\d+$/.test(value)) {
    ctx.save();
    ctx.globalAlpha *= faint;
    paintText(s, align, '8'.repeat(value.length), size);
    ctx.restore();
  }
  paintText(s, align, value, size);
  ctx.restore();
}

function clock(ms: number) {
  const whole = Math.max(0, Math.floor(ms / 1000));
  return Math.floor(whole / 60) + ':' + String(whole % 60).padStart(2, '0');
}

// Original 14-unit silhouettes for the fast and slow ends of a lazer meter.
// Keep the glyphs upright when the player rotates the timing bar in the editor.
function tempoIcon(ctx: Context, late: boolean) {
  function oval(x: number, y: number, w: number, h: number, angle = 0) {
    ctx.beginPath();
    ctx.ellipse(x, y, w, h, angle, 0, Math.PI * 2);
    fill(ctx, light);
  }
  if (late) {
    oval(5.2, 0.8, 1.75, 1.45);
    oval(-3.8, 2.5, 1.1, 1.9, 0.46);
    oval(1.4, 2.6, 1.05, 1.8, -0.42);
    ctx.beginPath();
    ctx.arc(-1, 1.4, 5.15, Math.PI, Math.PI * 2);
    ctx.quadraticCurveTo(-1, 3.4, -6.15, 1.4);
    fill(ctx, light);
  } else {
    oval(-5.2, -0.1, 1.25, 1.25);
    oval(-1, 0.45, 4.6, 2.45, -0.25);
    oval(3.65, -1.55, 2.45, 1.9, 0.3);
    oval(1.65, -3.75, 0.85, 2.7, -0.9);
    oval(3.17, -4.05, 0.72, 2.38, -0.38);
    oval(-4, 3.05, 3.15, 0.83, -0.46);
    oval(4.2, 1.5, 3, 0.8, 0.38);
  }
}

function timingMeter(s: Scene, d: Drawable, results: Judgement[], index: number) {
  const { ctx } = s;
  const count = Math.floor(clamp(finite(d.settings.judgement_count, 9), 1, 32));
  const colors = ['#ee334e', '#ffc64b', '#a7ca20', '#5bceff', '#72dfa5', '#fff4ae'];
  if (d.name === 'ColourHitErrorMeter') {
    const step = 7 + finite(d.settings.judgement_spacing, 2, 32);
    const x = -7 * d.origin[0] + 3.5,
      y = -(7 + (count - 1) * step) * d.origin[1] + 3.5;
    let next = index;
    for (let i = count - 1; i >= 0; i--) {
      const gradeIndex = results[next - 1]?.lastGrade ?? -1;
      if (gradeIndex < 0) break;
      const f = results[gradeIndex]!;
      next = gradeIndex;
      if (d.settings.judgement_shape === 1)
        rect(ctx, x - 3.5, y + i * step - 3.5, 7, 7, 0, colors[f.result]!);
      else {
        arc(ctx, x, y + i * step, 3.5);
        fill(ctx, colors[f.result]!);
      }
    }
    return;
  }
  // The native meter is vertical in local space. Skin editor rotation can
  // turn it into a horizontal bar, and its labels stay upright.
  const stable =
    d.name === 'LegacyBarHitErrorMeter' && s.skin.client === 'stable' && s.replay.mode === 0;
  const toolbox = d.name === 'ToolboxBarHitErrorMeter';
  const width = stable ? 38 : (d.width ?? 14);
  const height = stable ? 352 : (d.height ?? 200);
  const x = -width * d.origin[0],
    y = -height * d.origin[1];
  const midX = x + width / 2;
  const midY = y + height / 2;
  const ranges = windows(s.field, s.replay, rateAt(s.map, s.replay, s.time));
  const limit = ranges.meh;
  if (stable || toolbox) {
    for (const [range, color] of [
      [ranges.meh, '#f4c24f'],
      [ranges.ok, '#82e428'],
      [ranges.good, '#f4a856'],
      [ranges.great, '#52c9fb'],
      [ranges.perfect, '#e3efeb'],
    ] as const) {
      if (range <= 0) continue;
      const len = (height * range) / limit;
      const thickness = toolbox ? 6 : 10;
      rect(ctx, midX - thickness / 2, midY - len / 2, thickness, len, 0, color);
    }
  } else if (d.settings.colour_bar_visibility !== false) {
    rect(ctx, midX - 1, y, 2, height, 1, '#88a723ae');
    const ratio = ranges.great / limit;
    rect(ctx, midX - 1, y + (height * (1 - ratio)) / 2, 2, height * ratio, 1, '#42bbef');
  }
  if (stable || toolbox) {
    const thickness = Math.min(22, width);
    rect(ctx, midX - thickness / 2, midY - 0.6, thickness, 1.2, 0, light);
  } else if (d.settings.centre_marker_style === 2) {
    rect(ctx, x, midY - 0.5, width, 1, 0, light);
  } else if (d.settings.centre_marker_style !== 0) {
    arc(ctx, midX, midY, 3.6);
    fill(ctx, '#6cd2ff');
    arc(ctx, midX, midY, 1.8);
    fill(ctx, '#2d9ecb');
  }
  const thickness = clamp(finite(d.settings.judgement_line_thickness, 4), 1, 8);
  for (let i = Math.max(0, index - 50); i < index; i++) {
    const result = results[i]!;
    const age = s.time - result.time;
    if (result.error === null || age > 5100) continue;
    const py = y + height * clamp(0.5 + result.error / (2 * limit));
    ctx.save();
    ctx.globalAlpha *= 0.65 * clamp(age / 100) * (1 - clamp((age - 100) / 5000));
    rect(ctx, x, py - thickness / 2, width, thickness, 1, colors[result.result]!);
    ctx.restore();
  }
  const current = results[index - 1];
  if (current && current.successes > 0 && d.settings.show_moving_average !== false) {
    const mean = current.movingError;
    const py = y + height * clamp(0.5 + mean / (2 * limit));
    ctx.beginPath();
    ctx.moveTo(x - 5, py - 3.5);
    ctx.lineTo(x - 1.5, py);
    ctx.lineTo(x - 5, py + 3.5);
    stroke(ctx, light, 1.7);
  }
  if (!stable && d.settings.label_style !== 0) {
    for (const [i, label] of ['Early', 'Late'].entries()) {
      ctx.save();
      ctx.translate(midX, i ? y + height + 10 : y - 10);
      ctx.rotate((-d.rotation * Math.PI) / 180);
      if (d.settings.label_style === 2) paintText(s, { ...d, origin: [0.5, 0.5] }, label, 8);
      else tempoIcon(ctx, i === 1);
      ctx.restore();
    }
  }
}

export function recordedHealth(replay: Replay, time: number) {
  const graph = replay.lifeGraph;
  if (!graph?.length) return undefined;
  let low = 0;
  let high = graph.length;
  while (low < high) {
    const mid = (low + high) >>> 1;
    if (graph[mid]![0] <= time) low = mid + 1;
    else high = mid;
  }
  const value = graph[low - 1]?.[1];
  return value !== undefined && value >= 0 && value <= 1 ? value : undefined;
}

function replayHealth(s: Scene) {
  return (
    recordedHealth(s.replay, s.time) ??
    (s.previewHud && s.replay.auto ? 0.72 + 0.22 * Math.sin(s.time / 2000) : undefined) ??
    (s.time < (s.map.objects[0]?.time ?? 0) ? 1 : undefined)
  );
}

function shape(s: Scene, d: Drawable, area: SkinArea) {
  const { ctx } = s;
  const wedge = d.name === 'ArgonWedgePiece';
  const w = d.width ?? 400;
  const h = d.height ?? (wedge ? 100 : 80);
  const x = -w * d.origin[0];
  const y = -h * d.origin[1];
  const color = cssColor(d.settings.accent_colour);
  if (wedge) {
    const tint = (color ?? '#66ccff').slice(0, 7);
    const gradient = ctx.createLinearGradient(0, y, 0, y + h);
    gradient.addColorStop(0, tint + '00');
    gradient.addColorStop(1, tint + '40');
    ctx.transform(1, 0, d.settings.invert_shear === true ? 0.8 : -0.8, 1, 0, 0);
    rect(ctx, x, y, w, h, 10, gradient);
  } else if (d.name === 'BoxElement') {
    rect(
      ctx,
      x,
      y,
      w,
      h,
      Math.min(w, h) * clamp(finite(d.settings.corner_radius, 0.25), 0, 0.5),
      color ?? '#ffffff',
    );
  } else {
    const relative = d.settings.use_relative_size !== false;
    const barWidth = relative
      ? (clamp(d.width ?? 0.98, 0, 2) * area.width) / area.unit
      : (d.width ?? 300);
    const barHeight = Math.max(0, finite(d.settings.bar_height, 20, 64));
    if (!barWidth || !barHeight) return;
    const left = -barWidth * d.origin[0];
    const top = -barHeight * d.origin[1];
    const health = replayHealth(s);
    // A track still represents the layout when replay health is unavailable.
    rect(ctx, left, top, barWidth, barHeight, barHeight / 2, '#102638a6');
    if (health) {
      const glow = ctx.createLinearGradient(left, 0, left + barWidth, 0);
      glow.addColorStop(0, '#76cfff');
      glow.addColorStop(1, '#e9f9ff');
      rect(ctx, left, top, barWidth * health, barHeight, barHeight / 2, glow);
    }
  }
}

function keyCounter(s: Scene, d: Drawable) {
  const { ctx, skin } = s;
  const rows = skinInput(s);
  if (!rows.length) return;
  const legacy = d.name === 'LegacyKeyCounterDisplay';
  const argon = d.name === 'ArgonKeyCounterDisplay';
  const w = legacy ? 46 : argon ? 52.5 : 36;
  const h = legacy ? 46 : argon ? 45 : 34;
  const spacing = legacy ? 1.2 : argon ? 2 : 0;
  const width = legacy ? w : (w + spacing) * rows.length - spacing;
  const height = legacy ? (h + spacing) * rows.length - spacing + 7.35 : h;
  const x = -width * d.origin[0];
  const y = -height * d.origin[1];
  const bg = legacy && skinImage(skin, 'inputoverlay-background');
  if (bg) {
    ctx.save();
    ctx.translate(x + width + 1, y);
    ctx.rotate(Math.PI / 2);
    sprite(ctx, bg.image, bg.width * 0.525, bg.height / 2, bg.width * 1.05, bg.height);
    ctx.restore();
  }
  const key = legacy && skinImage(skin, 'inputoverlay-key');
  rows.forEach(({ label, count, active }, i) => {
    ctx.save();
    ctx.translate(
      x + (legacy ? w / 2 : (w + spacing) * i + w / 2),
      y + (legacy ? 7.35 + (h + spacing) * i + h / 2 : h / 2),
    );
    const centre: Drawable = { ...d, origin: [0.5, 0.5] };
    if (argon) {
      rect(ctx, -w / 2, active ? -h / 2 + 4 : -h / 2, w, 6, 3, active ? '#83d7ff' : '#83d7ff80');
      ctx.scale(Math.sign(d.scale[0]), Math.sign(d.scale[1]));
      ctx.rotate((-d.rotation * Math.PI) / 180);
      ctx.translate(0, -1);
      paintText(s, { ...centre, settings: { text_colour: '#9bdcff' } }, label, 15);
      ctx.translate(0, 16);
      paintText(s, centre, count.toLocaleString(), 21);
    } else {
      if (active && legacy) ctx.scale(0.8, 0.8);
      if (key) {
        sprite(
          ctx,
          key.image,
          0,
          0,
          key.width,
          key.height,
          active ? (i < 2 ? '#ffde00' : '#f8009e') : undefined,
        );
      } else rect(ctx, -w * 0.4, -h * 0.4, w * 0.8, h * 0.8, 3, active ? '#55c9ff' : '#27374abb');
      ctx.scale(Math.sign(d.scale[0]), Math.sign(d.scale[1]));
      ctx.rotate((-d.rotation * Math.PI) / 180);
      const textColour = legacy
        ? (skin.legacy?.inputOverlayText ?? (key ? '#000000' : light))
        : light;
      const textStyle = { ...centre, settings: { ...d.settings, text_colour: textColour } };
      paintText(s, textStyle, count ? String(count) : label, 12, w * 0.75);
    }
    ctx.restore();
  });
}

function judgementCounter(s: Scene, d: Drawable, current?: Judgement) {
  const { ctx } = s;
  const missOnly = d.settings.mode === 3;
  // The terminal counters come from the file. Never distribute the
  // difference across individual judgements to manufacture a matching run.
  const replay = s.replay;
  const finished = !replay.auto && s.time >= (replay.frames.at(-1)?.[0] ?? 0);
  const hit = finished ? replay.hits : undefined;
  const totals = !hit
    ? undefined
    : replay.mode === 2
      ? [hit.misses, 0, 0, hit.n300 + hit.n100 + hit.n50]
      : [hit.misses, hit.n50, hit.n100, hit.n300, hit.nKatu, hit.nGeki];
  const mania = s.replay.mode === 3;
  const labels = mania
    ? ['Miss', 'Meh', 'OK', 'Great', 'Good', 'Perfect']
    : s.replay.mode === 1
      ? ['Miss', '', 'OK', 'Great']
      : s.replay.mode === 2
        ? ['Miss', '', '', 'Caught']
        : ['Miss', 'Meh', 'OK', 'Great'];
  const counts = (mania ? [5, 3, 4, 2, 1, 0] : [3, 2, 1, 0]).filter(
    (i) =>
      labels[i] &&
      (!missOnly || i === 0) &&
      (d.settings.show_max_judgement !== false || i !== (mania ? 5 : 3)),
  );
  const vertical = d.settings.flow_direction === 1;
  const gap = 16;
  const w = 56;
  const hasLabel = d.settings.show_label !== false && d.settings.show_judgement_names !== false;
  const h = hasLabel ? 44 : 24;
  const left = -d.origin[0] * (vertical ? w : (w + gap) * counts.length - gap);
  const top = -d.origin[1] * (vertical ? (h + gap) * counts.length - gap : h);
  const colours = ['#ee334e', '#ffc64b', '#a7ca20', '#5bceff', '#72dfa5', '#fff4ae'];
  counts.forEach((result, index) => {
    ctx.save();
    ctx.translate(
      left + (vertical ? 0 : (w + gap) * index),
      top + (vertical ? (h + gap) * index : 0),
    );
    const text = { ...d, origin: [0, 0] as [number, number] };
    if (hasLabel) {
      paintText(s, { ...text, settings: { text_colour: colours[result]! } }, labels[result]!, 15);
      ctx.translate(0, 19);
    }
    const reported = totals?.[result] ?? (finished && result === 0 ? replay.misses : undefined);
    paintText(
      s,
      text,
      reported !== undefined ? String(reported) : current ? '≈' + current.counts[result]! : '0',
      21,
    );
    ctx.restore();
  });
}

function bpmAt(s: Scene) {
  return Math.round(
    (60_000 * rateAt(s.map, s.replay, s.time)) / (timingAt(s.map, s.time)?.beatLength ?? 1000),
  );
}

function local(
  s: Scene,
  d: Drawable,
  results: Judgement[],
  index: number,
  end: number,
  area: SkinArea,
) {
  const { ctx, replay, map, skin } = s;
  const current = results[index - 1];
  const estimated = current?.judged
    ? current.value / current.judged
    : current?.combo
      ? 1
      : undefined;
  const accuracy =
    s.time >= (replay.frames.at(-1)?.[0] ?? 0) && replay.accuracy !== null
      ? replay.accuracy
      : estimated !== undefined
        ? estimated * 100
        : s.time < (map.objects[0]?.time ?? 0)
          ? 100
          : undefined;
  const name = d.name;
  if (name === 'ToolboxPlaybackInfo') {
    if (replay.auto) return;
    const hp = recordedHealth(replay, s.time);
    const status = replay.rankedStatus ?? 'Status unknown';
    const stats = [estimateText(replay, s.time), status];
    if (hp != null) stats.push(Math.round(hp * 100) + '% HP');
    paintText(s, d, stats.join(' · '), 21, 375);
    ctx.translate(0, 28);
    paintText(s, d, playbackLabel(replay), 16);
  } else if (name === 'SkinnableSprite') {
    const img = skinImage(skin, string(d.settings.sprite_name, 1024));
    if (!img) return;
    const w = d.width ?? img.width,
      h = d.height ?? (img.height * w) / img.width;
    sprite(ctx, img.image, (0.5 - d.origin[0]) * w, (0.5 - d.origin[1]) * h, w, h);
  } else if (
    name === 'BoxElement' ||
    name === 'ArgonWedgePiece' ||
    name === 'ArgonHealthDisplay' ||
    name === 'DefaultHealthDisplay'
  ) {
    ctx.save();
    shape(s, d, area);
    ctx.restore();
  } else if (name === 'TextElement' || name === 'PlayerName') {
    const player = name === 'PlayerName';
    if (player && d.anchor[1] === 0 && d.offset[1] === 0) ctx.translate(0, 8);
    paintText(
      s,
      d,
      name === 'PlayerName' ? replay.player : string(d.settings.text),
      player ? 30 : 26,
    );
  } else if (name === 'PlayerFlag') {
    const width = d.width ?? 40;
    const height = d.height ?? width / 1.4;
    drawFlag(ctx, replay, -d.origin[0] * width, -d.origin[1] * height, width, height);
  } else if (name === 'PlayerAvatar') {
    const size = d.width ?? 48;
    const radius = clamp(finite(d.settings.corner_radius, 0.25), 0, 0.5) * size;
    rect(
      ctx,
      -d.origin[0] * size,
      -d.origin[1] * size,
      size,
      d.height ?? size,
      radius,
      '#17263bdd',
    );
    ctx.translate(size / 2, size / 2);
    paintText(s, { ...d, origin: [0.5, 0.5] }, replay.player.charAt(0).toUpperCase(), size * 0.5);
  } else if (name === 'LegacyHealthDisplay') {
    const background = skinImage(skin, 'scorebar-bg');
    const width = d.width ?? background?.width ?? 160;
    const height = d.height ?? background?.height ?? 8;
    sprite(
      ctx,
      background?.image,
      (0.5 - d.origin[0]) * width,
      (0.5 - d.origin[1]) * height,
      width,
      height,
    );
    const health = replayHealth(s);
    const fill = animated(skin, 'scorebar-colour', s.time);
    const first = skinImage(skin, 'scorebar-colour-0') ?? skinImage(skin, 'scorebar-colour');
    if ((!fill || !first) && health !== undefined) {
      const x = 10 - d.origin[0] * width,
        y = 14 - d.origin[1] * height;
      rect(ctx, x, y, width, 10, 5, '#10162c');
      rect(ctx, x, y, width * health, 10, 5, skin.colors[0] ?? '#ef9abe');
      return;
    }
    if (health === undefined || !fill || !first) return;
    const fixed = skinImage(skin, 'scorebar-marker');
    const scaleX = background?.width ? width / background.width : 1;
    const scaleY = background?.height ? height / background.height : 1;
    // LegacyHealthDisplay positions the old and new fill assets independently
    // from the background. Crop the texture at the recorded fraction.
    const x = -d.origin[0] * width + (fixed ? 12 : 4.8) * scaleX;
    const y = -d.origin[1] * height + (fixed ? 12.48 : 16) * scaleY;
    const w = first.width * scaleX;
    const h = first.height * scaleY;
    if (health > 0) {
      ctx.save();
      ctx.beginPath();
      ctx.rect(x, y, w * health, h);
      ctx.clip();
      sprite(ctx, fill, x + w / 2, y + h / 2, w, h);
      ctx.restore();
    }
    const marker =
      fixed ??
      skinImage(
        skin,
        health < 0.2 ? 'scorebar-kidanger2' : health < 0.5 ? 'scorebar-kidanger' : 'scorebar-ki',
      );
    if (marker)
      sprite(
        ctx,
        marker.image,
        x + w * health,
        y + (fixed ? h / 2 : 0),
        marker.width * scaleX,
        marker.height * scaleY,
      );
  } else if (name === 'BeatmapAttributeText') {
    const label = beatmapText(
      finite(d.settings.attribute, 4),
      string(d.settings.template) || '{Label}: {Value}',
      [
        String(map.cs),
        map.hp === undefined ? '—' : String(Number(map.hp.toFixed(2))),
        String(s.field.od),
        String(map.ar),
        '—',
        map.title,
        map.artist,
        map.version,
        map.creator,
        clock(end / replay.rate),
        replay.rankedStatus ?? 'Unknown',
        String(bpmAt(s)),
        map.source ?? '—',
        '—',
      ],
    );
    paintText(s, d, label, 32);
  } else if (name.endsWith('AccuracyCounter')) {
    // Lazer uses this setting for accuracy projections, not for the suffix.
    // Achievable min/max require the full scoring state during playback.
    const projection = finite(d.settings.accuracy_display);
    const value =
      accuracy === undefined ||
      (projection !== 0 &&
        s.time >= (map.objects[0]?.time ?? 0) &&
        s.time < (replay.frames.at(-1)?.[0] ?? 0))
        ? '—'
        : (projection === 2 && !current ? '0.00' : accuracy.toFixed(2)) + '%';
    if (name === 'ArgonAccuracyCounter') argonNumber(s, d, value, 'ACCURACY', 38);
    else if (name === 'LegacyAccuracyCounter') {
      ctx.translate(17 * (1 - 2 * d.origin[0]), 9 * (1 - 2 * d.origin[1]));
      digits(s, d, skin.legacy?.scoreFont ?? 'score', value, 31);
    } else paintText(s, d, value, 19);
  } else if (name.endsWith('ScoreCounter')) {
    if (replay.auto && !s.previewHud) return;
    // The final score is recorded. Intermediate progress estimates are labelled.
    const done = s.time >= (replay.frames.at(-1)?.[0] ?? 0);
    const estimate = !replay.auto && !done && !!current;
    const score =
      replay.auto && s.previewHud
        ? Math.round(1000000 * Math.min(1, s.time / Math.max(1, replay.frames.at(-1)?.[0] ?? 1)))
        : done
          ? replay.score
          : current
            ? (replay.simulated?.[index - 1] ??
              current.legacyScore ??
              Math.round((replay.score * current.value) / Math.max(1, results.at(-1)!.value)))
            : 0;
    const value = String(score).padStart(replay.version >= 30_000_000 ? 6 : 8, '0');
    if (name === 'LegacyScoreCounter') {
      ctx.translate(10 * (1 - 2 * d.origin[0]), 0);
      digits(s, d, skin.legacy?.scoreFont ?? 'score', value, 38, estimate);
    } else if (name === 'ArgonScoreCounter')
      argonNumber(s, d, (estimate ? '≈' : '') + value, 'SCORE', 38);
    else paintText(s, d, (estimate ? '≈' : '') + value, 36);
  } else if (name.endsWith('ComboCounter')) {
    // Lazer fades its legacy combo text out on reset, including the intro.
    if (name === 'LegacyDefaultComboCounter' && !current?.combo) return;
    const value = String(current?.combo ?? 0) + (d.settings.show_label === false ? '' : '×');
    if (name === 'ArgonComboCounter') argonNumber(s, d, String(current?.combo ?? 0), 'COMBO', 36);
    else if (name.startsWith('Legacy')) digits(s, d, skin.legacy?.comboFont ?? 'score', value, 25);
    else paintText(s, d, value, 25);
  } else if (name.endsWith('RankDisplay')) {
    const accuracyValue = accuracy ?? 0;
    const rank =
      accuracy === undefined
        ? '—'
        : accuracyValue === 100
          ? 'SS'
          : accuracyValue >= 95
            ? 'S'
            : accuracyValue >= 90
              ? 'A'
              : accuracyValue >= 80
                ? 'B'
                : accuracyValue >= 70
                  ? 'C'
                  : 'D';
    paintText(s, d, rank, 27);
  } else if (name.endsWith('PerformancePointsCounter')) {
    const estimate = livePp(replay, s.time);
    if (estimate == null) ctx.globalAlpha *= 0.55;
    const value = estimate == null ? '—' : '≈' + estimate.toFixed(1);
    if (name === 'ArgonPerformancePointsCounter') argonNumber(s, d, value, 'PP', 30);
    else
      paintText(
        s,
        { ...d, settings: { ...d.settings, text_colour: '#b4edff' } },
        value + ' pp',
        16,
      );
  } else if (name.endsWith('SongProgress')) {
    progress(s, d, end, area.width / area.unit);
  } else if (name.endsWith('HitErrorMeter')) {
    timingMeter(s, d, results, index);
  } else if (name.includes('UnstableRateCounter')) {
    const n = current?.successes ?? 0;
    const ur = current && n ? 10 * Math.sqrt(Math.max(0, current.varianceSum / n)) : undefined;
    const value = ur === undefined ? '—' : ur.toFixed(0);
    if (name === 'ArgonUnstableRateCounter') argonNumber(s, d, value, 'UR', 25);
    else paintText(s, d, value + ' UR', 15);
  } else if (name === 'BPMCounter' || name === 'ClicksPerSecondCounter') {
    const isBpm = name === 'BPMCounter';
    const label = isBpm ? 'BPM' : 'CLICKS/SEC';
    const value = String(isBpm ? bpmAt(s) : pressesPerSecond(replay, s.time));
    const origin = { ...d, origin: [0, 0.5] as [number, number] };
    const labelWidth = isBpm ? 22 : 47;
    const numberWidth = value.length * 13;
    ctx.save();
    ctx.translate(-(numberWidth + labelWidth) * d.origin[0], 12 * (1 - 2 * d.origin[1]));
    paintText(s, origin, value, 22, numberWidth);
    ctx.translate(numberWidth + 3, 3);
    paintText(s, origin, label, 8, labelWidth);
    ctx.restore();
  } else if (name.endsWith('KeyCounterDisplay')) {
    keyCounter(s, d);
  } else if (name.endsWith('JudgementCounterDisplay')) {
    judgementCounter(s, d, current);
  }
}

/** Project lazer's serialized anchors and draw the supported HUD and playfield entries. */
export function skinLayer(s: Scene, drawables: Drawable[], area: SkinArea) {
  const { ctx } = s;
  if (!drawables.length) return;
  const results = skinJudgements(s);
  const index = before(results, s.time);
  const end = s.map.objects.at(-1)?.end ?? 0;
  function draw(entries: Drawable[], region: SkinArea) {
    for (const d of entries) {
      if (!d.scale[0] || !d.scale[1]) continue;
      ctx.save();
      ctx.translate(
        region.x + d.anchor[0] * region.width + d.offset[0] * region.unit,
        region.y + d.anchor[1] * region.height + d.offset[1] * region.unit,
      );
      ctx.rotate((d.rotation * Math.PI) / 180);
      ctx.scale(d.scale[0] * region.unit, d.scale[1] * region.unit);
      ctx.globalAlpha *= clamp(finite(d.settings.opacity, 1));
      local(s, d, results, index, end, region);
      if (d.children.length) {
        const width = d.width ?? region.width / region.unit;
        const height = d.height ?? region.height / region.unit;
        draw(d.children, {
          x: -d.origin[0] * width,
          y: -d.origin[1] * height,
          width,
          height,
          unit: 1,
        });
      }
      ctx.restore();
    }
  }
  draw(drawables, area);
}
