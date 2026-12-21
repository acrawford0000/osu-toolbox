import {
  arc,
  comboColor,
  fill,
  ink,
  legacySprite,
  light,
  orb,
  rect,
  sprite,
  stroke,
  text,
  type Scene,
} from './brush.ts';
import { analysisFor } from './review.ts';
import { clamp } from './playfield.ts';
import { animated, skinImage } from './skin.ts';
import { before, drumPresses, timingAt } from './drum.ts';
import { skinJudgements, type SkinArea } from './skin-hud.ts';
import { cssColor } from './skin-layout.ts';
import { catchIndex, catchObjects, caught, type CatchObject } from './catch.ts';

// Scroll both ends of a note through the same cumulative distance curve.
function track(s: Scene, unitsPerMs: number, length: number) {
  const { data, time } = s;
  const now = data.scroll(time);
  const distance = (t: number) => (data.scroll(t) - now) * unitsPerMs;
  const visible = data.visible(time - 120, data.scroll(now + length / unitsPerMs, true));
  return { distance, visible };
}

// Rows stay in A/B order on failed attempts. Empty rows have no input state.
function keys(
  s: Scene,
  top: number,
  x: number,
  width: number,
  geometry?: { x: number; width: number }[],
) {
  const { ctx, frames, field, colors, skin } = s;
  const mania = s.replay.mode === 3;
  const columns = mania ? field.columns : 4;
  for (const player of [0, 1] as const) {
    const f = frames[player];
    if (!f) continue;
    const y = top + player * 30;
    if (s.second) {
      rect(ctx, x - 27, y, 20, 24, 6, ink);
      stroke(ctx, colors[player], 1.5);
      text(ctx, player ? 'B' : 'A', x - 17, y + 12, 12);
    }
    for (let i = 0; i < columns; i++) {
      const mask = mania ? 1 << i : [2, 1, 4, 8][i]!;
      const down = !!((mania ? f[1] : f[3]) & mask);
      const left = (geometry?.[i]?.x ?? x + i * width) + 1,
        w = (geometry?.[i]?.width ?? width) - 2;
      const color = colors[player];
      const pressed = down ? 'd' : '';
      const key = mania ? maniaImage(s, 'key', i, pressed) : undefined;
      if (!sprite(ctx, key, left + w / 2, y + 12, w, 24)) {
        rect(ctx, left, y, w, 24, 4, down ? color : ink);
        stroke(ctx, down ? light : '#ffffff42', 1);
        const label = mania ? String(i + 1) : ['L rim', 'L centre', 'R centre', 'R rim'][i]!;
        text(
          ctx,
          label,
          left + w / 2,
          y + 12.5,
          11,
          down && brightness(color) > 0.56 ? ink : light,
        );
      } else if (down) {
        rect(ctx, left, y, w, 3, 1, color);
      }
    }
  }
}

function brightness(color: string) {
  const rgb = Number.parseInt(color.slice(1), 16);
  return ((rgb >> 16) * 0.299 + ((rgb >> 8) & 255) * 0.587 + (rgb & 255) * 0.114) / 255;
}

function variant(columns: number, lane: number) {
  if (lane === (columns - 1) / 2) return 's';
  return Math.min(lane, columns - lane - 1) % 2 ? '2' : '1';
}

function maniaImage(s: Scene, element: 'key' | 'note', lane: number, suffix = '') {
  const settings = s.skin.legacy?.mania.get(s.field.columns);
  const configured = settings?.get(element + 'image' + lane + suffix);
  return (
    (configured && skinImage(s.skin, configured)?.image) ||
    animated(s.skin, 'mania-' + element + variant(s.field.columns, lane) + suffix, s.time)
  );
}

function maniaGeometry(s: Scene) {
  const { columns } = s.field;
  const settings = s.skin.legacy?.mania.get(columns);
  const values = (key: string) => settings?.get(key)?.split(',').map(Number) ?? [];
  const widths = values('columnwidth');
  const gaps = values('columnspacing');
  const unit = 0.8;
  const laneWidth = Math.min(56, 450 / columns);
  const safe = (value: number | undefined, fallback: number, min: number, max: number) =>
    value !== undefined && Number.isFinite(value) ? clamp(value * unit, min, max) : fallback;
  const widthsInView = Array.from({ length: columns }, (_, k) =>
    safe(widths[k] ?? widths[0], laneWidth, 5, 120),
  );
  const gapsInView = Array.from({ length: columns - 1 }, (_, k) => safe(gaps[k], 0, -8, 40));
  const total =
    widthsInView.reduce((sum, value) => sum + value, 0) +
    gapsInView.reduce((sum, value) => sum + value, 0);
  const resize = Math.min(1, 480 / Math.max(1, total));
  const place = values('columnstart')[0];
  const left =
    settings && place !== undefined && Number.isFinite(place)
      ? clamp(
          place * unit + s.viewport.x,
          s.viewport.x + 24,
          s.viewport.x + s.viewport.width - total * resize - 24,
        )
      : 256 - (total * resize) / 2;
  let x = left;
  const geometry = widthsInView.map((w, k) => {
    const section = { x, width: w * resize };
    x += (w + (gapsInView[k] ?? 0)) * resize;
    return section;
  });
  return {
    settings,
    geometry,
    left,
    width: total * resize,
    laneWidth,
    line: safe(values('hitposition')[0], 323, 100, 363),
  };
}

export function mania(s: Scene) {
  const { ctx, field, skin, map, frames, colors } = s;
  const { columns } = field;
  const { settings, geometry, left, width, laneWidth, line } = maniaGeometry(s);
  ctx.save();
  if (settings?.get('upsidedown') === '1') {
    ctx.translate(0, 384);
    ctx.scale(1, -1);
  }
  const { heads, tails } = analysisFor(map, s.replay);
  const { distance, visible } = track(s, 0.39, 365);
  const stage = animated(skin, 'mania-stage-middle', s.time);
  if (!sprite(ctx, stage, left + width / 2, line / 2, width, line))
    rect(ctx, left - 3, -16, width + 6, line + 20, 6, '#091126dd');
  for (let i = 0; i < columns; i++) {
    const { x, width } = geometry[i]!;
    rect(ctx, x, 0, width - 1, line, 0, variant(columns, i) === '2' ? '#3544634d' : '#09132a7d');
    for (const player of [0, 1] as const) {
      if (!((frames[player]?.[1] ?? 0) & (1 << i))) continue;
      const glow = ctx.createLinearGradient(0, line, 0, line - 106);
      glow.addColorStop(0, colors[player]);
      glow.addColorStop(1, 'transparent');
      const w = s.second ? width / 2 : width;
      rect(ctx, x + player * w, line - 106, w, 106, 0, glow);
    }
  }
  const hint = animated(skin, 'mania-stage-hint', s.time);
  if (
    settings?.get('judgementline') !== '0' &&
    !sprite(ctx, hint, left + width / 2, line, width, 5)
  )
    rect(ctx, left, line - 1, width, 2, 1, light);
  ctx.save();
  ctx.beginPath();
  ctx.rect(left, -16, width, line + 24);
  ctx.clip();
  for (const i of visible) {
    const o = map.objects[i]!,
      lane = field.lane(o.x);
    const name = variant(columns, lane);
    const color =
      cssColor(settings?.get('colour' + (lane + 1))) ??
      skin.colors[(name === 's' ? 2 : name === '1' ? 0 : 1) % skin.colors.length] ??
      light;
    const x = geometry[lane]!.x + 2,
      w = geometry[lane]!.width - 4;
    const hold = o.end > o.time;
    const head = line - distance(o.time),
      end = Math.max(-32, line - distance(o.end));
    const state = heads[i],
      tail = tails[i];
    const judged = state && state.time <= s.time;
    if (!hold && judged && state.result) continue;
    if (hold && tail?.result && tail.time <= s.time) continue;
    const held = hold && judged && state.result && !!((frames[0]?.[1] ?? 0) & (1 << lane));
    const y = held ? line : head;
    ctx.globalAlpha = clamp(1 + (o.end - s.time) / 120);
    if (hold && judged && !held) ctx.globalAlpha *= 0.46;
    if (s.hidden) ctx.globalAlpha *= clamp((line - end - 36) / 108);
    if (hold && y > end) {
      if (!sprite(ctx, maniaImage(s, 'note', lane, 'l'), x + w / 2, (end + y) / 2, w, y - end)) {
        const opacity = ctx.globalAlpha;
        ctx.globalAlpha *= 0.49;
        rect(ctx, x + 2, end, w - 4, y - end, 3, color);
        ctx.globalAlpha = opacity;
      }
      if (!sprite(ctx, maniaImage(s, 'note', lane, 't'), x + w / 2, end, w, 11))
        rect(ctx, x, end - 5, w, 10, 3, color);
    }
    if (
      !sprite(
        ctx,
        (hold ? maniaImage(s, 'note', lane, 'h') : undefined) ?? maniaImage(s, 'note', lane),
        x + w / 2,
        y,
        w,
        14,
      )
    ) {
      rect(ctx, x, y - 7, w, 14, 4, color);
      stroke(ctx, light, 1.3);
    }
  }
  ctx.restore();
  keys(s, line + 7, left, laneWidth, geometry);
  ctx.restore();
  const results = skinJudgements(s);
  // A stable ScoreV1 hold has a single grade at the tail. The press and
  // any body breaks can change combo without flashing a second judgement.
  const last = results[results[before(results, s.time) - 1]?.lastGrade ?? -1];
  if (last && s.time - last.time < 280) {
    const age = s.time - last.time;
    const key = ['0', '50', '100', '300', '200', '300g'][last.result]!;
    const img = animated(skin, 'mania-hit' + key, age, false);
    const judge = clamp(Number(settings?.get('scoreposition') ?? 160) * 0.8, 10, 370);
    const y = Number.isFinite(judge) ? judge : 128;
    ctx.save();
    ctx.globalAlpha = clamp((280 - age) / 110);
    const size = Math.min(width * 0.72, 124) * (1 + 0.15 * clamp(1 - age / 80));
    if (!sprite(ctx, img, left + width / 2, y, size)) {
      const label = ['MISS', '50', '100', '300', '200', 'MAX'][last.result]!;
      text(
        ctx,
        label,
        left + width / 2,
        y,
        Math.min(24, size / 4),
        last.result ? light : '#ff6383',
      );
    }
    ctx.restore();
  }
}

export function taiko(s: Scene, extended = false) {
  if (s.skin.legacy || s.skin.lazer) {
    skinnedTaiko(s);
    return;
  }
  const { ctx, field, skin, map, time } = s;
  const left = extended ? s.viewport.x + 12 : -12;
  const width = extended ? s.viewport.width - 24 : 536;
  const y = 182,
    target = left + 61;
  const { distance, visible } = track(s, 0.36 * field.scrollRate, width + 24);
  ctx.save();
  rect(ctx, left, y - 53, width, 106, 20, '#0a1427dd');
  stroke(ctx, '#ffffff4a', 1.5);
  ctx.clip();
  const pressed = (s.frames[0]?.[3] ?? 0) & 15;
  arc(ctx, target, y, 33);
  fill(ctx, pressed ? '#fff7c255' : '#ffffff13');
  stroke(ctx, light, 2);
  arc(ctx, target, y, 26);
  stroke(ctx, '#ffffff68', 1.5);
  const { heads } = analysisFor(map, s.replay);
  for (const i of visible) {
    const o = map.objects[i]!;
    if ((heads[i]?.time ?? Infinity) <= time) continue;
    const long = o.kind === 'slider' || o.kind === 'spinner';
    const big = !!(o.sound & 4),
      rim = !!(o.sound & 10),
      r = big ? 30 : 21;
    const x = target + (long ? Math.max(0, distance(o.time)) : distance(o.time));
    const end = target + distance(o.end);
    const color = long ? '#ffbf4f' : rim ? '#60c6ef' : '#ff6c65';
    ctx.globalAlpha = clamp(1 + (o.end - time) / 120);
    if (s.hidden) ctx.globalAlpha *= clamp((end - target - 30) / 125);
    if (long && end > x) {
      rect(ctx, x, y - r * 0.64, end - x, r * 1.28, 7, color);
      stroke(ctx, light, 1.5);
      for (let p = x + 34; p < Math.min(left + width + 4, end - 5); p += 18) {
        arc(ctx, p, y, 2.1);
        fill(ctx, ink);
      }
    }
    const name = big ? 'taikobigcircle' : 'taikohitcircle';
    if (!sprite(ctx, skin.images[name], x, y, r * 2, r * 2, color)) {
      orb(s, x, y, r, color);
    }
    if (!sprite(ctx, skin.images[name + 'overlay'], x, y, r * 2)) {
      if (long) text(ctx, o.kind === 'spinner' ? 'Spin' : 'Roll', x, y, 12, ink);
      else {
        arc(ctx, x, y, 0.36 * r);
        if (rim) stroke(ctx, ink, 2.5);
        else fill(ctx, ink);
      }
    }
  }
  ctx.restore();
  const results = skinJudgements(s);
  const last = results[before(results, time) - 1];
  if (last && time - last.time < 220) {
    ctx.save();
    ctx.globalAlpha = clamp(1 - (time - last.time) / 220);
    text(
      ctx,
      last.result === 3 ? 'Great' : last.result ? 'OK' : 'Miss',
      target,
      y - 67,
      16,
      last.result ? light : '#ff6383',
    );
    ctx.restore();
  }
  keys(s, 254, 88, 84);
}

export function taikoArea(view: SkinArea): SkinArea {
  const aspect = view.width / view.height;
  const scale = aspect > 16 / 9 ? aspect / (16 / 9) : aspect < 5 / 4 ? aspect / (5 / 4) : 1;
  const unit = Math.min(view.unit * scale, view.height / 600);
  return {
    x: view.x,
    y: view.y + (view.height * 135) / 480,
    width: view.width,
    height: unit * 200,
    unit,
  };
}

function legacyDrum(s: Scene, lane: SkinArea) {
  const { ctx, skin, time } = s;
  const old = (skin.legacy?.version ?? 2.7) < 2.1;
  const bar = skinImage(skin, 'taiko-bar-left');
  const w = lane.unit * 180;
  if (!bar) return;
  sprite(ctx, bar.image, lane.x + w / 2, lane.y + lane.height / 2, w, lane.height);
  const strikes = drumPresses(s.replay);
  const latest = before(strikes, time);
  let painted = 0;
  ctx.save();
  ctx.beginPath();
  ctx.rect(lane.x, lane.y, w, lane.height);
  ctx.clip();
  for (let i = latest - 1; i >= 0 && painted !== 15; i--) {
    const strike = strikes[i]!;
    const age = time - strike.time;
    if (age >= 150) break;
    if (painted & (1 << strike.key)) continue;
    painted |= 1 << strike.key;
    const img = skinImage(skin, strike.rim ? 'taiko-drum-outer' : 'taiko-drum-inner');
    if (!img) continue;
    const left = old
      ? strike.rim
        ? strike.right
          ? 53
          : 8
        : strike.right
          ? 54
          : 18
      : strike.right
        ? 56
        : 0;
    const top = old ? (strike.rim ? 23 : 31) : 0;
    const width = img.width * lane.unit,
      height = img.height * lane.unit;
    ctx.save();
    ctx.translate(
      lane.x + left * 1.6 * lane.unit + width / 2,
      lane.y + top * 1.6 * lane.unit + height / 2,
    );
    if (strike.right !== strike.rim) ctx.scale(-1, 1);
    ctx.globalAlpha = Math.min(1 - (1 - Math.min(age / 80, 1)) ** 3, (150 - age) / 50);
    sprite(ctx, img.image, 0, 0, width, height);
    ctx.restore();
  }
  ctx.restore();
}

function targetRing(s: Scene, lane: SkinArea, x: number, y: number) {
  const { ctx, skin } = s;
  const body = skinImage(skin, 'taikobigcircle');
  const ring = skinImage(skin, 'approachcircle');
  // Lazer uses the big circle as a translucent receptor even when there is
  // no approach circle. Add an outline so the target is visible with either asset.
  ctx.save();
  if (body) {
    ctx.globalAlpha = 0.22;
    sprite(ctx, body.image, x, y, body.width * lane.unit * 0.8, body.height * lane.unit * 0.8);
  }
  ctx.globalAlpha = 0.47;
  if (ring) {
    sprite(ctx, ring.image, x, y, ring.width * lane.unit * 0.83, ring.height * lane.unit * 0.83);
  } else {
    arc(ctx, x, y, lane.unit * 51);
    stroke(ctx, '#cdd9e4', Math.max(1.5, lane.unit * 3.2));
  }
  ctx.restore();
}

function skinnedTaiko(s: Scene) {
  const { ctx, skin, map, field, time } = s;
  const lane = taikoArea(s.viewport);
  const { unit } = lane;
  const target = lane.x + unit * 256;
  const y = lane.y + lane.height / 2;
  const right = lane.x + lane.width;
  const timing = timingAt(map, time);
  const aspect = clamp(s.viewport.width / s.viewport.height, 5 / 4, 16 / 9);
  const scrollTime = (aspect * 480 - 160) / 0.14;
  const { visible, distance } = track(
    s,
    ((right - target) / scrollTime) * field.scrollRate * (map.sliderMultiplier ?? 1.4),
    Math.max(1, right - target + 70 * unit),
  );
  ctx.save();
  ctx.beginPath();
  ctx.rect(lane.x, lane.y, lane.width, lane.height);
  ctx.clip();
  const barStart = (skin.legacy?.version ?? 2.7) < 2.1 ? unit * 180 : 0;
  const barWidth = lane.width - barStart;
  const barCenter = lane.x + barStart + barWidth / 2;
  if (!sprite(ctx, animated(skin, 'taiko-bar-right', time), barCenter, y, barWidth, lane.height))
    rect(ctx, lane.x, lane.y, lane.width, lane.height, 0, '#0912219c');
  if (timing?.kiai)
    sprite(ctx, animated(skin, 'taiko-bar-right-glow', time), barCenter, y, barWidth, lane.height);
  if (timing) {
    const period = timing.beatLength * (timing.meter ?? 4);
    const anchor = timing.tempoStart ?? timing.time;
    const next = Math.max(timing.omitFirstBarLine ? 1 : 0, Math.ceil((time - anchor) / period));
    for (let i = 0; i < 32; i++) {
      const x = target + distance(anchor + (next + i) * period);
      if (x > right) break;
      if (!sprite(ctx, skin.images['taiko-barline'], x, y, 2 * unit, lane.height))
        rect(
          ctx,
          x,
          lane.y + unit * 12,
          Math.max(1, unit * 1.5),
          lane.height - unit * 24,
          0,
          '#ffffff8c',
        );
    }
  }
  targetRing(s, lane, target, y);
  const results = skinJudgements(s);
  const current = results[before(results, time) - 1];
  if (current && time - current.time < 250) {
    const age = time - current.time;
    const suffix = current.result === 3 ? '300' : current.result ? '100' : '0';
    const hit = animated(skin, 'taiko-hit' + suffix, age, false);
    ctx.globalAlpha = 1 - age / 250;
    sprite(ctx, hit, target, y, 150 * unit);
    ctx.globalAlpha = 1;
  }
  const { heads } = analysisFor(map, s.replay);
  for (const i of visible) {
    const object = map.objects[i]!;
    if ((heads[i]?.time ?? Infinity) <= time) continue;
    const long = object.kind === 'slider' || object.kind === 'spinner';
    const strong = !!(object.sound & 4);
    const rim = !!(object.sound & 10);
    // TaikoHitObject sizes are fractions of the lane height. Legacy sprites
    // keep their alpha padding within the same drawable bounds.
    const diameter = (0.475 * lane.height) / (strong ? 0.65 : 1);
    const x = target + (long ? Math.max(0, distance(object.time)) : distance(object.time));
    const end = target + distance(object.end);
    if (x < target - diameter / 2) continue;
    ctx.globalAlpha = clamp(1 + (object.end - time) / 90);
    if (s.hidden) ctx.globalAlpha *= clamp((x - target - 30 * unit) / (125 * unit));
    if (long && end > x && object.kind === 'slider') {
      const roll = skin.images['taiko-roll-middle'];
      if (!sprite(ctx, roll, (end + x) / 2, y, end - x, 0.67 * diameter))
        rect(ctx, x, y - 0.32 * diameter, end - x, 0.64 * diameter, 4 * unit, '#d5af43');
    }
    const color = long ? '#ffbf4f' : rim ? '#438eac' : '#eb452c';
    const main = strong ? 'taikobigcircle' : 'taikohitcircle';
    const base =
      long && object.kind === 'spinner'
        ? skin.images['spinner-circle']
        : (skin.images[main] ?? skin.images.taikohitcircle);
    if (!sprite(ctx, base, x, y, diameter, diameter, color)) orb(s, x, y, diameter / 2, color);
    const overlayName = main + 'overlay';
    const beat = timing?.beatLength ?? 1000;
    const frame =
      current &&
      current.combo >= 50 &&
      Math.abs(time - (timing?.tempoStart ?? 0)) % (beat * (current.combo >= 150 ? 1 : 2)) <
        (current.combo >= 150 ? beat / 2 : beat)
        ? 1
        : 0;
    const overlay =
      skin.animations?.[overlayName]?.[frame] ??
      animated(skin, overlayName) ??
      animated(skin, 'taikohitcircleoverlay');
    sprite(ctx, overlay, x, y, diameter);
  }
  ctx.restore();
  legacyDrum(s, lane);
  const useCustomKeys = [...(skin.lazer?.hud[1] ?? []), ...(skin.lazer?.overlays[1] ?? [])].some(
    (d) => d.name.endsWith('KeyCounterDisplay'),
  );
  if (s.second || !useCustomKeys) {
    const buttonWidth = Math.min(84, lane.width / 5);
    keys(s, lane.y + lane.height + 12, lane.x + (lane.width - buttonWidth * 4) / 2, buttonWidth);
  }
}

export const catchLine = 332;
const catchFruit = ['pear', 'grapes', 'apple', 'orange'];
const catchSizes = { fruit: 1.1, droplet: 0.25, tiny: 0.125, banana: 0.6 };

export function drawCatchObject(s: Scene, object: CatchObject, x: number, y: number, size = 1) {
  const { ctx, field, skin } = s;
  const color = object.kind === 'banana' ? '#ffda68' : comboColor(s, object.index);
  const radius = size * field.radius * catchSizes[object.kind];
  const name =
    'fruit-' +
    (object.kind === 'fruit'
      ? catchFruit[object.index % catchFruit.length]
      : object.kind === 'banana'
        ? 'bananas'
        : 'drop');
  const fruitTexture = skinImage(skin, name);
  const textureScale =
    size *
    (field.radius / 64) *
    (object.kind === 'droplet' ? 0.8 : object.kind === 'tiny' ? 0.4 : 1);
  if (object.hyperDash && size === 1) {
    const edge = fruitTexture ? (Math.min(160, fruitTexture.width) * textureScale) / 2 : radius;
    arc(ctx, x, y, edge + 2);
    stroke(ctx, '#fc5f78', 3);
  }
  function drawTexture(key: string, tint?: string) {
    return legacySprite(
      ctx,
      skin.images[key],
      skin.density?.[key] ?? 1,
      x,
      y,
      textureScale,
      160,
      160,
      tint,
    );
  }
  if (!drawTexture(name, color)) {
    if (object.kind === 'tiny') {
      arc(ctx, x, y, radius);
      fill(ctx, light);
    } else orb(s, x, y, radius, color);
  }
  drawTexture(name + '-overlay');
}

export function fruit(s: Scene) {
  const { ctx, field, map, time, replay } = s;
  rect(ctx, -8, catchLine, 528, 2, 1, '#ffffff47');
  const objects = catchObjects(map, replay);
  if (!objects) return;
  const from = catchIndex(objects, time - 250);
  const end = Math.min(from + 1024, catchIndex(objects, time + field.preempt));
  for (let i = end - 1; i >= from; --i) {
    const object = objects[i]!;
    if (object.time <= time && caught(object, replay, field)) continue;
    const remaining = (object.time - time) / field.preempt;
    const y = catchLine - remaining * 384;
    ctx.globalAlpha = clamp(1 + (object.time - time) / 250);
    if (s.hidden) ctx.globalAlpha *= clamp((remaining - 0.44) / 0.16);
    drawCatchObject(s, object, object.x, y);
  }
  ctx.globalAlpha = 1;
}
