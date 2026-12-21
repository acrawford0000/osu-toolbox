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
import { before, constantVelocity, drumPresses, taikoVelocity, timingAt } from './drum.ts';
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
  if (!bar) {
    // The simplified view has the same drum and receptor footprint.
    const cx = lane.x + w / 2,
      cy = lane.y + lane.height / 2;
    const u = lane.unit;
    const strikes = drumPresses(s.replay);
    // A tap is often shorter than one rendered frame. Flash the actual
    // left/right half of the drum on a recorded strike, including after a seek.
    let pressed = s.frames[0]?.[3] ?? 0;
    for (
      let i = before(strikes, time) - 1;
      i >= 0 && time - strikes[i]!.time < 90 && pressed !== 15;
      i--
    ) {
      const hit = strikes[i]!;
      pressed |= (hit.right ? 4 : 1) * (hit.rim ? 2 : 1);
    }
    rect(ctx, lane.x, lane.y, w, lane.height, 0, '#1a1a20');
    rect(ctx, lane.x + w - u * 3, lane.y, u * 3, lane.height, 0, '#ffffff52');
    arc(ctx, cx, cy, 78 * u);
    fill(ctx, '#141417');
    stroke(ctx, light, 3 * u);
    for (const side of [0, 1]) {
      const start = (side - 0.5) * Math.PI;
      const mask = side ? 1 : 4;
      ctx.beginPath();
      ctx.arc(cx, cy, 72 * u, start, start + Math.PI);
      fill(ctx, pressed & (mask * 2) ? '#48bde8' : '#b8b8bd');
      ctx.beginPath();
      ctx.arc(cx, cy, 53 * u, start, start + Math.PI);
      fill(ctx, pressed & mask ? '#ff604b' : '#fbf2e3');
    }
    arc(ctx, cx, cy, 53 * u);
    stroke(ctx, '#35333a', 3 * u);
    ctx.beginPath();
    ctx.moveTo(cx, cy - 76 * lane.unit);
    ctx.lineTo(cx, cy + 76 * lane.unit);
    stroke(ctx, '#35333a', 2 * u);
    return;
  }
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
    if (!skin.legacy && !skin.lazer) {
      arc(ctx, x, y, lane.unit * 45);
      stroke(ctx, light, Math.max(1, lane.unit * 1.5));
      arc(ctx, x, y, lane.unit * 12);
      fill(ctx, '#ffffff50');
    }
  }
  ctx.restore();
}

// The playfield and its aspect limits are shared by every skin. Clock-rate
// mods already advance map time, so never multiply a distance by DT or HT.
export function taikoMotion(
  s: Pick<Scene, 'viewport' | 'time' | 'map' | 'field' | 'replay' | 'data'>,
) {
  const { map, field, time, viewport, replay } = s;
  const lane = taikoArea(viewport);
  const target = lane.x + 256 * lane.unit;
  const right = lane.x + lane.width;
  const aspect = clamp(viewport.width / viewport.height, 5 / 4, 16 / 9);
  const timeRange = (aspect * 480 - 160) / 0.14;
  const hardScale = !field.hardDrums
    ? 1
    : replay.version >= 30_000_000 || replay.lazer
      ? 4 / 3
      : aspect / (4 / 3);
  const speed =
    ((right - target) / timeRange) * field.scrollRate * hardScale * (map.sliderMultiplier ?? 1.4);
  const constant = field.constantDrums ? constantVelocity(map) : undefined;
  const range = (right - target + lane.height / 2) / speed;
  const visible =
    constant === undefined
      ? s.data.visible(time - 120, range, time)
      : s.data.visible(time - 120, time + range / constant);
  function distance(t: number, origin = t) {
    return (t - time) * speed * (constant ?? taikoVelocity(map, origin));
  }
  return { lane, target, right, visible, distance };
}

export function taiko(s: Scene) {
  const { ctx, skin, map, time } = s;
  const { lane, target, right, visible, distance } = taikoMotion(s);
  const { unit } = lane;
  const simple = !skin.lazer && !skin.legacy;
  const y = lane.y + lane.height / 2;
  const timing = timingAt(map, time);
  ctx.save();
  ctx.beginPath();
  ctx.rect(lane.x, lane.y, lane.width, lane.height);
  ctx.clip();
  const barStart = (skin.legacy?.version ?? 2.7) < 2.1 ? unit * 180 : 0;
  const barWidth = lane.width - barStart;
  const barCenter = lane.x + barStart + barWidth / 2;
  if (!sprite(ctx, animated(skin, 'taiko-bar-right', time), barCenter, y, barWidth, lane.height)) {
    rect(ctx, lane.x, lane.y, lane.width, lane.height, 0, simple ? '#151419d9' : '#0912219c');
    if (simple) {
      const trim = timing?.kiai ? '#ffcf65' : '#ffffff8a';
      for (const edge of [lane.y, lane.y + lane.height - 3 * unit])
        rect(ctx, lane.x, edge, lane.width, 3 * unit, 0, trim);
    }
  }
  if (timing?.kiai)
    sprite(ctx, animated(skin, 'taiko-bar-right-glow', time), barCenter, y, barWidth, lane.height);
  if (timing) {
    const period = timing.beatLength * (timing.meter ?? 4);
    const anchor = timing.tempoStart ?? timing.time;
    const next = Math.max(timing.omitFirstBarLine ? 1 : 0, Math.ceil((time - anchor) / period));
    for (let i = 0; i < 32; i++) {
      const x = target + distance(anchor + (next + i) * period);
      if (x > right) continue;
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
    if (!sprite(ctx, hit, target, y, 150 * unit) && !skin.lazer && !skin.legacy)
      text(
        ctx,
        current.result === 3 ? 'Great' : current.result ? 'OK' : 'Miss',
        target,
        y - 76 * unit,
        22 * unit,
        current.result ? light : '#ff6383',
      );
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
    const end = target + distance(object.end, object.time);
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
    if (!sprite(ctx, base, x, y, diameter, diameter, color)) {
      if (simple) {
        arc(ctx, x, y, diameter * 0.49);
        fill(ctx, '#16161b');
        arc(ctx, x, y, diameter * 0.428);
        fill(ctx, long ? '#ffc743' : rim ? '#48bde8' : '#f45340');
        stroke(ctx, '#fff9ec', diameter * 0.058);
      } else orb(s, x, y, diameter / 2, color);
    }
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
    if (!sprite(ctx, overlay, x, y, diameter) && !skin.lazer && !skin.legacy) {
      if (long) text(ctx, object.kind === 'spinner' ? 'Spin' : 'Roll', x, y, 18 * unit, ink);
      else {
        // Keep the features inside the central half so the rim stays legible
        // in fast patterns. Large notes get a wider smile.
        for (const dir of [-1, 1]) {
          arc(ctx, x + dir * diameter * 0.138, y - diameter * 0.054, diameter * 0.038);
          fill(ctx, ink);
        }
        ctx.beginPath();
        ctx.arc(
          x,
          y - diameter * 0.045,
          diameter * (strong ? 0.195 : 0.15),
          0.19 * Math.PI,
          0.81 * Math.PI,
        );
        stroke(ctx, ink, diameter * 0.029);
      }
    }
  }
  ctx.restore();
  legacyDrum(s, lane);
  const useCustomKeys = [...(skin.lazer?.hud[1] ?? []), ...(skin.lazer?.overlays[1] ?? [])].some(
    (d) => d.name.endsWith('KeyCounterDisplay'),
  );
  if (s.second || (!simple && !useCustomKeys)) {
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
