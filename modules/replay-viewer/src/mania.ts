import { ink, light, rect, sprite, stroke, text, type Scene } from './brush.ts';
import { before } from './drum.ts';
import { maniaArt, maniaLaneColor, maniaLayout, maniaMotion, variant } from './mania-layout.ts';
import { clamp } from './playfield.ts';
import { analysisFor } from './review.ts';
import { skinJudgements, skinLayer } from './skin-hud.ts';
import { cssColor } from './skin-layout.ts';

type Stage = ReturnType<typeof maniaLayout>;
type Art = NonNullable<ReturnType<typeof maniaArt>>;
const textureScale = 480 / 768;

// The viewer composites its transparent playfield over a separate background.
// Remove black from additive lighting without changing the premultiplied RGB.
// Otherwise a wide sprite leaves an opaque rectangle outside the stage.
const lights = new WeakMap<HTMLImageElement, HTMLCanvasElement>();
function lightTexture(image: HTMLImageElement) {
  const cached = lights.get(image);
  if (cached) return cached;
  const canvas = document.createElement('canvas');
  const scale = Math.min(1, 384 / Math.max(image.naturalWidth, image.naturalHeight));
  const w = (canvas.width = Math.max(1, Math.round(image.naturalWidth * scale)));
  const h = (canvas.height = Math.max(1, Math.round(image.naturalHeight * scale)));
  const ctx = canvas.getContext('2d');
  if (!ctx) return image;
  ctx.drawImage(image, 0, 0, w, h);
  const pixels = ctx.getImageData(0, 0, w, h);
  const data = pixels.data;
  for (let i = 0; i < data.length; i += 4) {
    const peak = Math.max(data[i]!, data[i + 1]!, data[i + 2]!);
    data[i + 3] = (data[i + 3]! * peak) / 255;
    if (!peak) continue;
    for (let c = i; c < i + 3; c++) data[c] = (data[c]! * 255) / peak;
  }
  ctx.putImageData(pixels, 0, 0);
  lights.set(image, canvas);
  return canvas;
}

function drawArt(s: Scene, art: Art, x: number, y: number, w: number, h: number, flip = false) {
  if (!flip) {
    s.ctx.drawImage(art.image, x, y, w, h);
    return;
  }
  s.ctx.save();
  s.ctx.translate(0, y + h);
  s.ctx.scale(1, -1);
  s.ctx.drawImage(art.image, x, 0, w, h);
  s.ctx.restore();
}

function column(s: Scene, stage: Stage, i: number) {
  const { columns } = s.field;
  const { settings, upsideDown } = stage;
  const name = variant(columns, i, settings);
  const get = (kind: 'note' | 'key', suffix = '') =>
    maniaArt(s.skin, columns, kind + 'image' + i + suffix, 'mania-' + kind + name + suffix, s.time);
  const flip = (kind: string, suffix = '') => {
    const key = kind + 'flipwhenupsidedown';
    return upsideDown && (settings?.get(key + i + suffix) ?? settings?.get(key)) === '0';
  };
  const note = get('note');
  const head = get('note', 'h') ?? note;
  const body = get('note', 'l');
  const tail = get('note', 't') ?? head;
  const down = !!((s.frames[0]?.[1] ?? 0) & (1 << i));
  const key = (down && get('key', 'd')) || get('key');
  const style = Number(settings?.get('notebodystyle' + i) ?? settings?.get('notebodystyle'));
  return {
    ...stage.lanes[i]!,
    down,
    note,
    head,
    body,
    tail,
    key,
    style,
    keyFlip: flip('key', down ? 'd' : ''),
    headFlip: flip('note', 'h'),
    noteFlip: flip('note'),
    tailFlip: !flip('note', 't'),
    bodyFlip: flip('note', 'l'),
    color: maniaLaneColor(s.skin, columns, i),
  };
}
type Column = ReturnType<typeof column>;

function receptors(s: Scene, stage: Stage, lanes: Column[]) {
  const { ctx, colors } = s;
  for (const [i, { x, width, key, down, keyFlip }] of lanes.entries()) {
    if (key) {
      // Keys sit at the screen edge. Their transparent padding is part of
      // the alignment with the hit target and must survive both densities.
      const h = key.height * textureScale;
      drawArt(s, key, x, 480 - h, width, h, keyFlip);
    } else {
      const y = Math.min(450, stage.line + 8);
      rect(ctx, x + 1, y, width - 2, 27, 4, down ? colors[0] : ink);
      stroke(ctx, down ? light : '#ffffff55', 1);
      text(ctx, String(i + 1), x + width / 2, y + 14, 12);
    }
  }
}

function comparison(s: Scene, lanes: Column[]) {
  if (!s.second) return;
  const { ctx, colors, frames } = s;
  for (const player of [0, 1] as const) {
    const f = frames[player];
    if (!f) continue;
    const y = 446 + player * 17;
    rect(ctx, -19, y, 16, 15, 3, ink);
    text(ctx, player ? 'B' : 'A', -11, y + 8, 11, colors[player]);
    for (const [i, { x, width }] of lanes.entries()) {
      const down = !!(f[1] & (1 << i));
      rect(ctx, x + 1, y, width - 2, 15, 2, down ? colors[player] : ink);
      stroke(ctx, colors[player], 0.75);
    }
  }
}

function barlines(s: Scene, stage: Stage, motion: ReturnType<typeof maniaMotion>) {
  const points = s.map.timing;
  if (!stage.bar || !points?.length) return;
  const { distance, limit } = motion;
  const { line, settings, width, bar } = stage;
  s.ctx.fillStyle = cssColor(settings?.get('colourbarline')) ?? '#ffffff66';
  let remaining = 128;
  for (let i = Math.max(0, before(points, s.time) - 1); i < points.length && remaining > 0; i++) {
    const point = points[i]!;
    if (point.time > limit) break;
    const start = point.tempoStart ?? point.time;
    const period = point.beatLength * (point.meter || 4);
    const end = Math.min(limit, points[i + 1]?.time ?? Infinity);
    if (period <= 0) continue;
    const first = Math.ceil((Math.max(s.time, point.time) - start) / period);
    for (let t = start + first * period; t < end && remaining-- > 0; t += period) {
      if (point.omitFirstBarLine && t === start) continue;
      s.ctx.fillRect(0, line - distance(t) - bar / 2, width, bar);
    }
  }
}

function background(s: Scene, stage: Stage, lanes: Column[]) {
  const { ctx, skin, time } = s;
  const { settings, line, width } = stage;
  const art = (name: string) =>
    maniaArt(skin, lanes.length, 'stage' + name, 'mania-stage-' + name, time);
  for (const side of ['left', 'right']) {
    const border = art(side);
    if (!border) continue;
    const w = border.width * textureScale;
    drawArt(s, border, side === 'left' ? -w : width, 0, w, 480);
  }
  const laneLine =
    cssColor(settings?.get('colourcolumnline')) ?? (stage.legacy ? '#ffffff' : '#ffffff44');
  const beam = art('light');
  for (const [i, lane] of lanes.entries()) {
    const { x, width, background, left, right, down } = lane;
    ctx.fillStyle = background;
    ctx.fillRect(x, 0, width, 480);
    ctx.fillStyle = laneLine;
    if (left) ctx.fillRect(x - left / 4, 0, left / 2, 480);
    if (right && x + width !== lanes[i + 1]?.x)
      ctx.fillRect(x + width - right / 4, 0, right / 2, 480);
    const color = lane.light ?? (stage.legacy ? '#ffffff' : s.colors[0]);
    if (down && beam) {
      const h = beam.height * textureScale;
      sprite(ctx, beam.image, x + width / 2, stage.light - h / 2, width, h, color.slice(0, 7));
    } else if (down && (!lane.key || lane.light)) {
      const glow = ctx.createLinearGradient(0, line, 0, line - 100);
      glow.addColorStop(0, color);
      glow.addColorStop(1, 'transparent');
      rect(ctx, x, line - 100, width, 100, 0, glow);
    }
  }
  const hint = art('hint');
  if (hint) {
    const h = hint.height * 0.9;
    drawArt(s, hint, 0, line - h / 2, width, h);
  }
  if (settings?.get('judgementline') !== '0') {
    ctx.fillStyle = cssColor(settings?.get('colourjudgementline')) ?? light;
    ctx.fillRect(0, line - 0.5, width, 1);
  }
}

function holdBody(s: Scene, lane: Column, top: number, bottom: number) {
  const { ctx } = s;
  const { x, width, body, bodyFlip, style } = lane;
  if (!body) {
    const opacity = ctx.globalAlpha;
    ctx.globalAlpha *= 0.49;
    rect(ctx, x + width * 0.1, top, width * 0.8, bottom - top, 3, lane.color);
    ctx.globalAlpha = opacity;
    return;
  }
  if (!(style >= 1 && style <= 4)) {
    drawArt(s, body, x, top, width, bottom - top, bodyFlip);
    return;
  }
  const tile = Math.max(1, (width * body.height) / body.width);
  const fromBottom = style === 3 || style === 4;
  const anchor = fromBottom ? bottom : top;
  const first = anchor + Math.floor((Math.max(0, top) - anchor) / tile) * tile;
  ctx.save();
  ctx.beginPath();
  ctx.rect(x, top, width, bottom - top);
  ctx.clip();
  for (let y = first; y < Math.min(480, bottom); y += tile)
    drawArt(s, body, x, y, width, tile, bodyFlip);
  ctx.restore();
}

function notes(s: Scene, stage: Stage, lanes: Column[], motion: ReturnType<typeof maniaMotion>) {
  const { ctx, field, map, time } = s;
  const { heads, tails } = analysisFor(map, s.replay);
  const { distance, visible } = motion;
  const { line, heightScale } = stage;
  const flashes = new Map<number, { age: number; held: boolean }>();
  ctx.save();
  for (const i of visible) {
    const o = map.objects[i]!;
    const index = field.lane(o.x);
    const lane = lanes[index]!;
    const { x, width: w, color } = lane;
    const hold = o.end > o.time;
    const state = heads[i],
      tail = tails[i];
    const judged = state && state.time <= time;
    const held = !!(hold && judged && state.result && lane.down && time <= o.end);
    const hit = hold && tail && tail.time <= time ? tail : state;
    if (hit?.result && hit.time <= time && (held || time - hit.time < 160) && !flashes.has(index))
      flashes.set(index, { age: time - hit.time, held });
    if (!hold && judged && state.result) continue;
    if (hold && tail?.result && tail.time <= time) continue;
    const y = held ? line : line - distance(o.time);
    const end = line - distance(o.end);
    ctx.globalAlpha = clamp(1 + (o.end - time) / 120);
    if (hold && judged && !held) ctx.globalAlpha *= 0.46;
    if (s.hidden) ctx.globalAlpha *= clamp((line - end - 36) / 108);
    const face = hold ? lane.head : lane.note;
    const h = face ? (heightScale * face.height) / face.width : 14;
    if (hold && y > end) {
      // DrawableHoldNote places the body halfway under each end. Drawing
      // the full duration underneath leaves square blocks behind arrows.
      const tailHeight = lane.tail ? (heightScale * lane.tail.height) / lane.tail.width : 10;
      const top = end - tailHeight / 2;
      const bottom = y - h / 2;
      if (bottom > top) holdBody(s, lane, top, bottom);
      if (lane.tail) {
        drawArt(s, lane.tail, x, end - tailHeight, w, tailHeight, lane.tailFlip);
      } else rect(ctx, x, end - tailHeight, w, tailHeight, 3, color);
    }
    if (face) {
      drawArt(s, face, x, y - h, w, h, hold ? lane.headFlip : lane.noteFlip);
    } else {
      rect(ctx, x + 1, y - 14, w - 2, 14, 4, color);
      stroke(ctx, light, 1.3);
    }
  }
  ctx.restore();
  return flashes;
}

function stageHud(s: Scene, stage: Stage) {
  const { ctx, skin, time } = s;
  const { width, upsideDown, settings } = stage;
  const y = (value: number) => (upsideDown ? 480 - value : value);
  if (stage.legacy && !skin.lazer?.hud[3]?.some((d) => d.name.endsWith('ComboCounter'))) {
    const pos = Number(settings?.get('comboposition') ?? 111);
    if (Number.isFinite(pos))
      skinLayer(
        s,
        [
          {
            name: 'LegacyDefaultComboCounter',
            anchor: [0.5, 0],
            origin: [0.5, 0.5],
            offset: [0, 0],
            scale: [1, 1],
            rotation: 0,
            settings: { show_label: false },
            children: [],
          },
        ],
        { x: 0, y: y(pos), width, height: 480, unit: textureScale },
      );
  }
  // A ScoreV1 hold receives its one grade at release.
  const results = skinJudgements(s);
  const last = results[results[before(results, time) - 1]?.lastGrade ?? -1];
  if (!last || time - last.time >= 280) return;
  const age = time - last.time;
  const key = 'hit' + ['0', '50', '100', '300', '200', '300g'][last.result]!;
  const hit = maniaArt(skin, stage.lanes.length, key, 'mania-' + key, age, false);
  ctx.globalAlpha = clamp((280 - age) / 110);
  if (hit) {
    const scale = textureScale * (1 + 0.15 * clamp(1 - age / 80));
    sprite(ctx, hit.image, width / 2, y(stage.score), hit.width * scale, hit.height * scale);
  } else {
    const label = ['MISS', '50', '100', '300', '200', 'MAX'][last.result]!;
    text(
      ctx,
      label,
      width / 2,
      y(stage.score),
      Math.min(24, width / 4),
      last.result ? light : '#ff6383',
    );
  }
}

export function mania(s: Scene) {
  const { ctx, viewport, skin, field, time } = s;
  const unit = viewport.height / 480;
  const stage = maniaLayout(skin, field.columns, viewport.width / unit);
  const { left, width, fit, line, settings, upsideDown } = stage;
  const lanes = stage.lanes.map((_, i) => column(s, stage, i));
  const motion = maniaMotion(s);
  ctx.save();
  ctx.translate(viewport.x + left * unit, viewport.y);
  ctx.scale(unit * fit, unit);
  ctx.save();
  if (upsideDown) {
    ctx.translate(0, 480);
    ctx.scale(1, -1);
  }
  background(s, stage, lanes);
  barlines(s, stage, motion);
  const under = settings?.get('keysundernotes') === '1';
  if (under) receptors(s, stage, lanes);
  const flashes = notes(s, stage, lanes, motion);
  if (!under) receptors(s, stage, lanes);
  const bottom = maniaArt(skin, field.columns, 'stagebottom', 'mania-stage-bottom', time);
  if (bottom)
    drawArt(
      s,
      bottom,
      (width - bottom.width) / 2,
      480 - bottom.height,
      bottom.width,
      bottom.height,
    );
  // Legacy lighting sprites use additive blending. Several skins deliberately
  // encode a solid black background that would otherwise obscure the keys.
  ctx.globalCompositeOperation = 'lighter';
  for (const [index, { age, held }] of flashes) {
    const lane = lanes[index]!;
    const name = held ? 'lightingl' : 'lightingn';
    const flash = maniaArt(skin, lanes.length, name, name, age, held);
    if (!flash) continue;
    const size = Number(settings?.get(name + 'width')?.split(',')[index]);
    const scale = (textureScale * (size > 0 ? Math.min(size, 480) : lane.width)) / 30;
    ctx.globalAlpha = held ? 1 : clamp(1 - age / 160);
    const w = flash.width * scale,
      h = flash.height * scale;
    ctx.drawImage(lightTexture(flash.image), lane.x + (lane.width - w) / 2, line - h / 2, w, h);
  }
  ctx.restore();
  comparison(s, lanes);
  stageHud(s, stage);
  ctx.restore();
}
