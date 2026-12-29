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
import { catchIndex, catchObjects, caught, type CatchObject } from './catch.ts';

export { mania } from './mania.ts';

// In an overlaid comparison, the input rows retain their A/B identity.
function keys(s: Scene, top: number, x: number, width: number) {
  const { ctx, frames, colors } = s;
  for (const player of [0, 1] as const) {
    const f = frames[player];
    if (!f) continue;
    const y = top + player * 30;
    const color = colors[player];
    if (s.second) {
      rect(ctx, x - 27, y, 20, 24, 6, ink);
      stroke(ctx, color, 1.5);
      text(ctx, player ? 'B' : 'A', x - 17, y + 12, 12);
    }
    for (let i = 0; i < 4; i++) {
      const down = !!(f[3] & [2, 1, 4, 8][i]!);
      const left = x + i * width + 1;
      rect(ctx, left, y, width - 2, 24, 4, down ? color : ink);
      stroke(ctx, down ? light : '#ffffff42', 1);
      const label = ['L rim', 'L centre', 'R centre', 'R rim'][i]!;
      text(
        ctx,
        label,
        left + (width - 2) / 2,
        y + 12.5,
        11,
        down && brightness(color) > 0.56 ? ink : light,
      );
    }
  }
}

function brightness(color: string) {
  const rgb = Number.parseInt(color.slice(1), 16);
  return ((rgb >> 16) * 0.299 + ((rgb >> 8) & 255) * 0.587 + (rgb & 255) * 0.114) / 255;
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

export function taikoMultiplier(
  map: Scene['map'],
  field: Scene['field'],
  replay: Scene['replay'],
  aspect: number,
) {
  const hardScale = !field.hardDrums
    ? 1
    : replay.version >= 30_000_000 || replay.lazer
      ? 4 / 3
      : aspect / (4 / 3);
  return field.scrollRate * hardScale * (map.sliderMultiplier ?? 1.4);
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
  const speed = ((right - target) / timeRange) * taikoMultiplier(map, field, replay, aspect);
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

export function taikoBackdrop(s: Scene, motion = taikoMotion(s)) {
  const { ctx, skin, map, time } = s;
  const { lane, target, right, distance } = motion;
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
  const current = taikoGrade(s, lane);
  ctx.restore();
  const beat = timing?.beatLength ?? 1000;
  const frame =
    current &&
    current.combo >= 50 &&
    Math.abs(time - (timing?.tempoStart ?? 0)) % (beat * (current.combo >= 150 ? 1 : 2)) <
      (current.combo >= 150 ? beat / 2 : beat)
      ? 1
      : 0;
  return frame;
}

export function taiko(s: Scene) {
  const motion = taikoMotion(s);
  const frame = taikoBackdrop(s, motion);
  const { ctx, skin, map, time } = s;
  const { lane, target, visible, distance } = motion;
  const { unit } = lane;
  const y = lane.y + lane.height / 2;
  ctx.save();
  ctx.beginPath();
  ctx.rect(lane.x, lane.y, lane.width, lane.height);
  ctx.clip();
  const { heads } = s.replay.live ? { heads: [] } : analysisFor(map, s.replay);
  for (const i of visible) {
    const object = map.objects[i]!;
    if ((heads[i]?.time ?? Infinity) <= time) continue;
    const long = object.kind === 'slider' || object.kind === 'spinner';
    const strong = !!(object.sound & 4);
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
    drumFace(s, object, x, y, diameter, unit, frame);
  }
  ctx.restore();
  drumControls(s, lane);
}

function drumFace(
  s: Scene,
  object: Scene['map']['objects'][number],
  x: number,
  y: number,
  diameter: number,
  unit: number,
  frame: number,
) {
  const { ctx, skin } = s;
  const strong = !!(object.sound & 4),
    rim = !!(object.sound & 10);
  const long = object.kind === 'spinner' || object.kind === 'slider';
  const simple = !skin.lazer && !skin.legacy;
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

// Use the replay clock so a seek, a pause and a live draw give the same
// position. Vertical distances are relative to the 200-unit drum lane.
// https://github.com/ppy/osu/blob/master/osu.Game.Rulesets.Taiko/Objects/Drawables/DrawableHit.cs
export function drumReaction(age: number, hit: boolean, rate: number, flyingNotes = true) {
  if (hit && !flyingNotes) return;
  if (age < 0 || age >= (hit ? 800 : 100)) return;
  if (!hit) return { lift: 0, scale: 1, opacity: 1 - age / 100 };
  const phase = age / (300 * (rate > 0 ? rate : 1));
  const lift = phase <= 1 ? 1 - (1 - phase) ** 2 : 1 - 3 * clamp((phase - 1) / 2) ** 2;
  return { lift, scale: 0.8 + 0.2 * clamp(1 - phase / 2) ** 2, opacity: 1 - age / 800 };
}

function drumReactions(s: Scene, lane: SkinArea) {
  if (s.replay.live) return;
  const { ctx, time, map, replay } = s;
  const { events } = analysisFor(map, replay);
  const end = before(events, time);
  const start = Math.max(before(events, time - 800), end - 128);
  const target = lane.x + 256 * lane.unit;
  ctx.save();
  for (let i = start; i < end; i++) {
    const event = events[i]!;
    if (event.drumIndex === undefined || !event.counts) continue;
    const object = map.objects[event.drumIndex];
    if (object?.kind !== 'circle') continue;
    const motion = drumReaction(time - event.time, event.result > 0, replay.rate, s.flyingNotes);
    if (!motion) continue;
    const diameter = (motion.scale * lane.height * 0.475) / (object.sound & 4 ? 0.65 : 1);
    ctx.globalAlpha = motion.opacity;
    drumFace(s, object, target, lane.y + (0.5 - motion.lift) * lane.height, diameter, lane.unit, 0);
  }
  ctx.restore();
}

function taikoGrade(s: Scene, lane: SkinArea) {
  const { ctx, skin, time } = s;
  const { unit } = lane;
  const target = lane.x + 256 * unit;
  const y = lane.y + lane.height / 2;
  const results = skinJudgements(s);
  const current = results[results[before(results, time) - 1]?.lastGrade ?? -1];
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
  return current;
}

export function taikoFeedback(s: Scene) {
  drumControls(s, taikoArea(s.viewport));
}

function drumControls(s: Scene, lane: SkinArea) {
  const { skin } = s;
  drumReactions(s, lane);
  const simple = !skin.lazer && !skin.legacy;
  legacyDrum(s, lane);
  const useCustomKeys = [...(skin.lazer?.hud[1] ?? []), ...(skin.lazer?.overlays[1] ?? [])].some(
    (d) => d.name.endsWith('KeyCounterDisplay'),
  );
  if (s.second || (!simple && !useCustomKeys)) {
    const buttonWidth = Math.min(84, lane.width / 5);
    keys(s, lane.y + lane.height + 12, lane.x + (lane.width - buttonWidth * 4) / 2, buttonWidth);
  }
}

// Keep the plate at the same height in both halves of a split comparison.
export function catchLine(viewport: SkinArea) {
  return viewport.y + viewport.height * 0.86;
}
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
    stroke(ctx, skin.legacy?.hyperDashFruit ?? '#fc5f78', 3);
  }
  // A fruit keeps its tilt. Drops spin as they fall. Both layers must share
  // the same transform at any map time, including after scrubbing backwards.
  const spin = object.kind === 'fruit' ? 0 : (s.time - object.time) * (Math.PI / 720);
  ctx.save();
  ctx.translate(x, y);
  ctx.rotate(object.angle + spin);
  function drawTexture(key: string, tint?: string) {
    return legacySprite(
      ctx,
      skin.images[key],
      skin.density?.[key] ?? 1,
      0,
      0,
      textureScale,
      160,
      160,
      tint,
    );
  }
  if (!drawTexture(name, color)) {
    if (object.kind === 'tiny') {
      arc(ctx, 0, 0, radius);
      fill(ctx, light);
    } else orb(s, 0, 0, radius, color);
  }
  drawTexture(name + '-overlay');
  ctx.restore();
}

export function fruit(s: Scene) {
  const { ctx, field, map, time, replay } = s;
  const line = catchLine(s.viewport);
  // Travel includes the lead-in above the top of the 640 × 480 reference frame.
  const fall = (s.viewport.height * 440) / 480;
  if (!s.skin.legacy) rect(ctx, -8, line, 528, 2, 1, '#ffffff47');
  const objects = catchObjects(map, replay);
  if (!objects) return;
  const from = catchIndex(objects, time - 250);
  const end = Math.min(from + 1024, catchIndex(objects, time + field.preempt));
  for (let i = from; i < end; ++i) {
    const object = objects[i]!;
    if (object.time <= time && caught(object, replay, field)) continue;
    const remaining = (object.time - time) / field.preempt;
    const y = line - remaining * fall;
    ctx.globalAlpha = clamp(1 + (object.time - time) / 250);
    if (s.hidden) ctx.globalAlpha *= clamp((remaining - 0.44) / 0.16);
    drawCatchObject(s, object, object.x, y);
  }
  ctx.globalAlpha = 1;
}
