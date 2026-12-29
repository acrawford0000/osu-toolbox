import { frameIndex, type HitObject, type Replay } from './model.ts';
import { analysisFor, type Outcome } from './review.ts';
import { classicSlider } from './windows.ts';
import { clamp, tail } from './playfield.ts';
import { animated, skinImage } from './skin.ts';
import {
  argonBall,
  argonCircle,
  importedSprite,
  importedTrack,
  isArgon,
  preloadTrack,
} from './standard-art.ts';
import {
  arc,
  at,
  comboColor,
  fill,
  ink,
  light,
  orb,
  pathLength,
  sprite,
  stroke,
  text,
  type Scene,
} from './brush.ts';

// Resolve at most ten glyphs per draw, including missing skin digits.
function circleDigits(s: Scene) {
  const prefix = (s.skin.legacy?.hitCircleFont ?? 'default') + '-';
  const cache = new Map<string, ReturnType<typeof skinImage>>();
  return (n: string) => {
    if (!cache.has(n)) cache.set(n, skinImage(s.skin, prefix + n));
    return cache.get(n);
  };
}

function drawNumber(
  s: Scene,
  glyph: ReturnType<typeof circleDigits>,
  i: number,
  x: number,
  y: number,
) {
  const { skin, ctx } = s;
  const r = s.field.radius;
  const scale = r / 64;
  const label = String(s.data.number[i]!);
  const digits = [...label].map(glyph);
  if (digits.every((img) => img !== undefined)) {
    const overlap = skin.legacy?.hitCircleOverlap ?? -2;
    const maxGlyph = 256 / 0.8;
    const units =
      digits.reduce((sum, img) => sum + Math.min(maxGlyph, img.width), 0) -
      (digits.length - 1) * overlap;
    const factor = scale * 0.8;
    let left = x - (units * factor) / 2;
    for (const img of digits) {
      const width = Math.min(maxGlyph, img.width);
      importedSprite(s, '', left + (width * factor) / 2, y, factor, maxGlyph, { image: img.image });
      left += (width - overlap) * factor;
    }
  } else {
    const size = r * (isArgon(skin) ? 52 / 64 : Math.min(0.79, 2.1 / label.length));
    text(ctx, label, x, y + size * 0.11, size, '#0c122791');
    ctx.fillStyle = light;
    ctx.fillText(label, x, y + size * 0.04);
  }
}

function head(
  s: Scene,
  glyph: ReturnType<typeof circleDigits>,
  o: HitObject,
  i: number,
  color: string,
  alpha: number,
  burst = 0,
) {
  if (alpha <= 0) return;
  const { ctx, field, skin } = s;
  const { images } = skin;
  const x = field.x(o.x, i),
    y = field.y(o.y, i),
    r = field.radius;
  const slider = o.kind === 'slider';
  const scale = r / 64;
  const argon = isArgon(skin);
  ctx.save();
  ctx.globalAlpha = alpha;
  if (burst > 0) {
    const grow = 1 + 0.4 * (1 - (1 - burst) ** 2);
    ctx.translate(x, y);
    ctx.scale(grow, grow);
    ctx.translate(-x, -y);
  }
  const prefix = slider && images.sliderstartcircle ? 'sliderstartcircle' : 'hitcircle';
  if (!importedSprite(s, prefix, x, y, scale, 256, { tint: color })) {
    if (argon) argonCircle(ctx, x, y, r, color, slider);
    else orb(s, x, y, r, color);
  }
  const overlay = () => importedSprite(s, prefix + 'overlay', x, y, scale, 256);
  if (burst > 0) {
    overlay();
    ctx.restore();
    return;
  }
  const above = skin.legacy?.overlayAboveNumber !== false;
  if (!above) overlay();
  drawNumber(s, glyph, i, x, y);
  if (above) overlay();
  ctx.restore();
}

function follow(s: Scene, o: HitObject, i: number, alpha: number) {
  if (alpha <= 0) return;
  const prev = s.map.objects[i - 1];
  if (!prev || s.data.number[i] === 1 || prev.kind === 'spinner' || o.kind === 'spinner') return;
  const { ctx, field } = s;
  const [a, b] = tail(prev);
  const x = field.x(a, i - 1),
    y = field.y(b, i - 1);
  const dx = field.x(o.x, i) - x,
    dy = field.y(o.y, i) - y;
  const length = Math.hypot(dx, dy),
    margin = field.radius * 1.25;
  const n = Math.min(48, Math.floor((length - 2 * margin) / 12));
  if (n < 1) return;
  ctx.globalAlpha = alpha * 0.68;
  const elapsed = s.time - prev.end;
  const image = animated(s.skin, 'followpoint', elapsed);
  const step = (length - 2 * margin) / (n + 1);
  // Circles need no rotation. Keep individual fills for the canvas
  // fast path and the original alpha at crossing connections.
  if ((!image?.naturalWidth || !image.naturalHeight) && !isArgon(s.skin)) {
    ctx.fillStyle = light;
    for (let j = 1; j <= n; j++) {
      const t = (margin + j * step) / length;
      arc(ctx, x + t * dx, y + t * dy, 1.75);
      ctx.fill();
    }
    return;
  }
  ctx.save();
  ctx.translate(x, y);
  ctx.rotate(Math.atan2(dy, dx));
  for (let j = 1; j <= n; j++) {
    const distance = margin + j * step;
    if (
      !importedSprite(s, 'followpoint', distance, 0, field.radius / 64, 128, {
        image,
        maxHeight: 64,
      })
    ) {
      for (const offset of [-2, 1]) {
        ctx.beginPath();
        ctx.moveTo(distance + offset - 1.4, -2.1);
        ctx.lineTo(distance + offset + 0.6, 0);
        ctx.lineTo(distance + offset - 1.4, 2.1);
        stroke(ctx, offset < 0 ? '#333333' : '#fc618f', 1.2);
      }
    }
  }
  ctx.restore();
}

function reverse(
  s: Scene,
  x: number,
  y: number,
  angle: number,
  r: number,
  color: string,
  elapsed: number,
) {
  const { ctx } = s;
  ctx.save();
  ctx.translate(x, y);
  ctx.rotate(angle);
  const phase = (Math.max(0, elapsed) % 300) / 300;
  const old = (s.skin.legacy?.version ?? Infinity) <= 1;
  if (old) ctx.rotate(((1 - 2 * phase) * Math.PI) / 32);
  if (
    importedSprite(
      s,
      'reversearrow',
      0,
      0,
      (r / 64) * (1 + 0.3 * (old ? 1 - phase : (1 - phase) ** 2)),
      256,
    )
  ) {
    ctx.restore();
    return;
  }
  ctx.scale(r, r);
  if (isArgon(s.skin)) {
    const width = 40 / 64,
      height = 20 / 64;
    ctx.beginPath();
    ctx.roundRect(-width / 2, -height / 2, width, height, height / 2);
    fill(ctx, '#ffffff');
    for (const offset of [-0.12, 0.015]) {
      ctx.beginPath();
      ctx.moveTo(offset - 0.025, -0.08);
      ctx.lineTo(offset + 0.055, 0);
      ctx.lineTo(offset - 0.025, 0.08);
      stroke(ctx, '#151517', 0.04);
    }
    ctx.restore();
    return;
  }
  arc(ctx, 0, 0, 0.91);
  fill(ctx, '#142744');
  stroke(ctx, color, 1.6 / r);
  ctx.beginPath();
  ctx.moveTo(-0.44, 0.21);
  ctx.quadraticCurveTo(-0.44, -0.1, -0.21, -0.1);
  ctx.lineTo(0.43, -0.1);
  ctx.moveTo(0.17, -0.36);
  ctx.lineTo(0.43, -0.1);
  ctx.lineTo(0.17, 0.16);
  stroke(ctx, light, 0.125);
  ctx.restore();
}

function sliderMarks(
  s: Scene,
  o: HitObject,
  i: number,
  color: string,
  span: number,
  progress: number,
) {
  const { ctx, field, time, skin } = s;
  const r = field.radius,
    scale = r / 64;
  const x = (v: number) => field.x(v, i),
    y = (v: number) => field.y(v, i);
  const back = span % 2 === 1,
    end = back ? 0 : 1,
    spans = Math.max(1, o.spans);
  const argon = isArgon(skin);
  for (const tick of o.ticks) {
    if (back ? tick > progress : tick < progress) continue;
    const [a, b] = at(o, tick);
    if (!importedSprite(s, 'sliderscorepoint', x(a), y(b), scale, 128)) {
      if (argon) {
        arc(ctx, x(a), y(b), 4.5 * scale);
        fill(ctx, '#111111');
        stroke(ctx, color, 3 * scale);
      } else {
        arc(ctx, x(a), y(b), r * 0.105);
        fill(ctx, light);
      }
    }
  }
  if (span < spans - 1 && time < o.end) {
    const [tx, ty] = at(o, end);
    const [a, b] = at(o, back ? 0.05 : 0.95);
    reverse(
      s,
      x(tx),
      y(ty),
      Math.atan2(y(b) - y(ty), x(a) - x(tx)),
      r,
      color,
      time - o.time + field.preempt,
    );
  }
}

function slider(
  s: Scene,
  o: HitObject,
  i: number,
  color: string,
  opacity: number,
  feedbackOnly = false,
  batchedBall = false,
) {
  const { ctx, field, time, skin } = s;
  const { images } = skin;
  const r = field.radius;
  const scale = r / 64;
  const argon = isArgon(skin);
  const x = (v: number) => field.x(v, i),
    y = (v: number) => field.y(v, i);
  const spans = Math.max(1, o.spans);
  const phase = spans * clamp((time - o.time) / Math.max(1, o.end - o.time));
  const span = Math.min(spans - 1, Math.floor(phase)),
    back = span % 2 === 1;
  const progress = back ? 1 - (phase - span) : phase - span;
  const end = back ? 0 : 1;

  ctx.save();
  ctx.globalAlpha = opacity;
  if (!feedbackOnly && (!(images.hitcircle || argon) || !importedTrack(s, o, i, color))) {
    ctx.beginPath();
    ctx.moveTo(x(o.x), y(o.y));
    for (const [a, b] of o.path) ctx.lineTo(x(a), y(b));
    stroke(ctx, skin.legacy?.sliderBorder ?? light, 2 * r);
    stroke(ctx, ink, r * 1.82);
    ctx.globalAlpha *= skin.flat ? 0.42 : 0.23;
    stroke(ctx, skin.legacy?.sliderTrack ?? color, r * 1.56);
    ctx.globalAlpha = opacity;
  }
  if (!feedbackOnly && time < o.end && (images.hitcircle || images.sliderendcircle)) {
    const [tx, ty] = at(o, end);
    const tail = images.sliderendcircle ? 'sliderendcircle' : 'hitcircle';
    importedSprite(s, tail, x(tx), y(ty), scale, 256, { tint: color });
    importedSprite(s, tail + 'overlay', x(tx), y(ty), scale, 256);
  }
  sliderMarks(s, o, i, color, span, progress);
  if (!batchedBall && time >= o.time && time <= o.end) {
    const [u, v] = at(o, progress);
    const a = x(u),
      b = y(v),
      cursor = s.frames[0];
    ctx.globalAlpha = 1;
    // The ball marks map progress. The larger follow ring requires a recorded
    // held key close to the ball and does not assert a judgement.
    if (cursor && cursor[3] & 15 && Math.hypot(cursor[1] - a, cursor[2] - b) <= r * 2.4) {
      if (!importedSprite(s, 'sliderfollowcircle', a, b, scale, 384, { elapsed: time - o.time })) {
        arc(ctx, a, b, r * 2.4);
        fill(ctx, '#d0f9ff21');
        stroke(ctx, '#e4faffba', 1.7);
      }
    }
    const frames = skin.animations?.sliderb;
    let ball = images.sliderb ?? images.sliderb0;
    if (frames?.length) {
      const speed = (pathLength(o) * spans) / Math.max(1, o.end - o.time);
      const delay = (Math.max(1, 0.15 / Math.max(1e-6, speed)) * 1000) / 60;
      ball = frames[Math.floor((time - o.time) / delay) % frames.length];
    }
    // Plain circular balls need neither a tangent nor a frame lookup.
    let orientation = 0;
    if (ball || argon) {
      const reverseSample = progress > 0.999;
      const [px, py] = at(o, reverseSample ? progress - 0.001 : progress + 0.001);
      orientation = Math.atan2(y(py) - b, x(px) - a) + (reverseSample ? Math.PI : 0);
    }
    if (ball) {
      importedSprite(s, 'sliderb-nd', a, b, scale, 384, { tint: '#050505' });
      ctx.save();
      ctx.translate(a, b);
      ctx.rotate(orientation + (back ? Math.PI : 0));
      if (back && (skin.legacy?.sliderBallFlip ?? true)) ctx.scale(-1, 1);
      importedSprite(s, 'sliderb', 0, 0, scale, 384, {
        image: ball,
        tint: skin.legacy?.sliderBallTint ? color : skin.legacy?.sliderBall,
      });
      ctx.restore();
      if (images['sliderb-spec']) {
        ctx.globalCompositeOperation = 'lighter';
        importedSprite(s, 'sliderb-spec', a, b, scale, 384);
      }
    } else {
      if (argon) argonBall(ctx, a, b, r, color, orientation + (back ? Math.PI : 0));
      else {
        orb(s, a, b, r * 0.84, color);
        arc(ctx, a, b, r * 0.49);
        stroke(ctx, light, r * 0.09);
      }
    }
  }
  ctx.restore();
}

type Rotation = { first: number; angles: Float32Array };
const spinnerAngles = new WeakMap<Replay, WeakMap<HitObject, Rotation>>();

function spinAngle(s: Scene, o: HitObject) {
  let map = spinnerAngles.get(s.replay);
  if (!map) {
    map = new WeakMap();
    spinnerAngles.set(s.replay, map);
  }
  let cached = map.get(o);
  const { frames } = s.replay;
  if (!cached) {
    const first = Math.max(0, frameIndex(frames, o.time));
    const last = Math.min(first + 32768, frameIndex(frames, o.end));
    const angles = new Float32Array(Math.max(1, last - first + 1));
    let previous: number | undefined;
    let rotation = 0;
    for (let i = first; i <= last; i++) {
      const frame = frames[i]!;
      const x = frame[1] - 256,
        y = frame[2] - 192;
      const angle = Math.atan2(y, x);
      if (frame[3] & 15 && Math.hypot(x, y) > 4) {
        if (previous !== undefined)
          rotation += Math.atan2(Math.sin(angle - previous), Math.cos(angle - previous));
        previous = angle;
      } else previous = undefined;
      angles[i - first] = rotation;
    }
    cached = { first, angles };
    map.set(o, cached);
  }
  return cached.angles[
    clamp(frameIndex(frames, s.time) - cached.first, 0, cached.angles.length - 1)
  ]!;
}

function legacySpinner(s: Scene, o: HitObject, phase: number) {
  const { ctx, skin } = s;
  const background = skin.images['spinner-background'];
  const top = skin.images['spinner-top'];
  const disc = skin.images['spinner-circle'];
  if (!background && !top && !disc) return false;
  const angle = spinAngle(s, o);
  // Layer order and texture scale follow lazer's old and new style spinners.
  // The viewer has replay angles but no reconstructed spinner judgement.
  const scale = 1 / 1.6;
  const draw = (key: string, rotation = 0, multiplier = 1) => {
    ctx.save();
    ctx.rotate(rotation);
    importedSprite(s, key, 0, 0, scale * multiplier, 1024);
    ctx.restore();
  };
  if (background || !top) {
    importedSprite(s, 'spinner-background', 0, 0, scale, 1024, { tint: '#646464' });
    draw('spinner-circle', angle);
  } else {
    const middle = skin.images['spinner-middle2'];
    const turn = angle * (middle ? 0.5 : 1);
    ctx.save();
    ctx.globalCompositeOperation = 'lighter';
    ctx.globalAlpha *= Math.min(0.35, Math.abs(angle) / (Math.PI * 50));
    importedSprite(s, 'spinner-glow', 0, 0, scale, 1024, { tint: '#0397ff' });
    ctx.restore();
    draw('spinner-bottom', turn / 3);
    draw('spinner-top', turn);
    draw('spinner-middle2', angle);
    draw('spinner-middle');
  }
  if (!s.hidden) draw('spinner-approachcircle', 0, 1.86 * (1 - phase));
  return true;
}

function spinner(s: Scene, o: HitObject, color: string, alpha: number) {
  const { ctx, skin, time } = s;
  const cursor = s.frames[0];
  const phase = clamp((time - o.time) / Math.max(1, o.end - o.time));
  ctx.save();
  ctx.globalAlpha = alpha;
  ctx.translate(256, 192);
  if (legacySpinner(s, o, phase)) {
    ctx.restore();
    return;
  }
  if (!sprite(ctx, skin.images['spinner-circle'], 0, 0, 276)) {
    arc(ctx, 0, 0, 134);
    fill(ctx, '#0b182d9c');
    stroke(ctx, '#ffffff40', 4);
  }
  ctx.beginPath();
  ctx.arc(0, 0, 134, -Math.PI / 2, Math.PI * (1.5 - 2 * phase));
  stroke(ctx, color, 5);
  if (!s.hidden) {
    arc(ctx, 0, 0, 126 - 96 * phase);
    stroke(ctx, '#ffffff91', 1.5);
  }
  text(ctx, 'SPIN', 0, 0, 17);
  if (cursor) {
    ctx.rotate(Math.atan2(cursor[2] - 192, cursor[1] - 256));
    arc(ctx, 134, 0, 6);
    fill(ctx, light);
  }
  ctx.restore();
}

function judgement(
  s: Scene,
  o: HitObject,
  i: number,
  event: Outcome,
  atTail: boolean,
  player?: 0 | 1,
) {
  const age = s.time - event.time;
  if (age < 0 || age >= 500) return;
  const [a, b] = o.kind === 'spinner' ? [256, 192] : atTail ? tail(o) : [o.x, o.y];
  const x =
      s.field.x(a, i) + (player === undefined ? 0 : (player ? 1 : -1) * s.field.radius * 0.48),
    y = s.field.y(b, i);
  const label = ['0', '50', '100', '300'][event.result]!;
  const image =
    player !== undefined && s.tintMisses ? undefined : animated(s.skin, 'hit' + label, age, false);
  if (!image && event.result === 3) return;
  const { ctx } = s;
  ctx.save();
  ctx.globalAlpha = clamp((500 - age) / 180);
  const scale = 1 + 0.22 * (1 - clamp(age / 110)) ** 2;
  const top = y + (event.result ? 0 : 22 * (age / 500) ** 2);
  if (image)
    importedSprite(s, 'hit' + label, x, top, (s.field.radius / 64) * scale, 384, { image });
  else
    text(
      ctx,
      event.result ? label : '×',
      x,
      top,
      s.field.radius * (event.result ? 0.76 : 1.2) * scale,
      player !== undefined && s.tintMisses
        ? s.colors[player]
        : ['#ff5274', '#fdd778', '#9cdc82'][event.result]!,
    );
  ctx.restore();
}

export function standard(s: Scene) {
  const { ctx, data, map, time, field, hidden, skin } = s;
  const { preempt, radius } = field;
  const imported = !!skin.legacy || isArgon(skin);
  const fadeInTime = 400 * Math.min(1, preempt / 450);
  const decay = imported ? 240 : 175;
  const { heads } = s.replay.live ? { heads: [] } : analysisFor(map, s.replay);
  const glyph = circleDigits(s);
  // Expired notes in the judgement window must not crowd out live circles.
  const visible = data.visible(time - 700, time + preempt, undefined, map.objects.length);
  let tracks = 0;
  let nextRelease = Infinity;
  for (const i of visible) {
    const o = map.objects[i]!;
    const until = o.time - time;
    const fadeIn = clamp(
      (preempt - until) /
        (hidden ? 0.4 * preempt : imported ? fadeInTime : Math.min(400, preempt * 0.85)),
    );
    const fadeOut = clamp(1 + (o.end - time) / decay);
    const alpha = fadeIn * fadeOut;
    const color = s.patternColor ?? comboColor(s, i);
    if (o.kind === 'spinner') {
      if (alpha > 0) spinner(s, o, color, alpha);
      continue;
    }
    if (!hidden) follow(s, o, i, alpha * clamp(1 + until / decay));
    if (o.kind === 'slider' && alpha > 0) {
      tracks++;
      nextRelease = Math.min(nextRelease, o.end);
      const body = hidden ? clamp((o.end - time) / (o.end - o.time + preempt * 0.6)) : 1;
      slider(s, o, i, color, alpha * body);
    }
    const result = heads[i];
    const elapsed = result ? time - result.time : -until;
    const burst = result?.result && elapsed >= 0 ? clamp(elapsed / decay) : 0;
    const headOpacity = hidden
      ? clamp((until / preempt - 0.3) / 0.3)
      : clamp(1 - elapsed / (result?.result === 0 ? 75 : decay));
    head(s, glyph, o, i, color, fadeIn * headOpacity, burst);
  }

  // Approach circles draw over subsequent notes, even in tight stacks.
  for (const i of visible) {
    const o = map.objects[i]!;
    if (
      (hidden && i !== 0) ||
      o.kind === 'spinner' ||
      o.time < time ||
      (heads[i]?.time ?? Infinity) <= time
    )
      continue;
    const remaining = (o.time - time) / preempt;
    const x = field.x(o.x, i),
      y = field.y(o.y, i),
      r = radius * (1 + 3 * remaining);
    ctx.globalAlpha = imported
      ? 0.9 * clamp((time - (o.time - preempt)) / Math.min(preempt, fadeInTime * 2))
      : 0.79 * clamp((1 - remaining) * 2);
    if (
      !importedSprite(s, 'approachcircle', x, y, r / 64, 256, {
        tint: s.patternColor ?? comboColor(s, i),
      })
    ) {
      arc(ctx, x, y, r);
      stroke(ctx, s.patternColor ?? comboColor(s, i), isArgon(skin) ? radius * 0.055 : 1.9);
    }
  }
  ctx.globalAlpha = 1;
  standardFeedback(s, visible);
  preloadTrack(s, tracks, nextRelease);
}

export function standardFeedback(
  s: Scene,
  painted?: number[],
  batch?: { balls: boolean; digits: boolean },
) {
  const { map, time, ctx, field, skin, hidden } = s;
  if (s.replay.live) return;
  const visible =
    painted ?? s.data.visible(time - 700, time + field.preempt, undefined, map.objects.length);
  const { heads, tails } = analysisFor(map, s.replay);
  if (!painted) {
    const batchedBall = batch?.balls ?? false;
    const glyph = batch?.digits ? undefined : circleDigits(s);
    const imported = !!skin.legacy || isArgon(skin);
    const decay = imported ? 240 : 175;
    const fadeMs = hidden
      ? 0.4 * field.preempt
      : imported
        ? 400 * Math.min(1, field.preempt / 450)
        : Math.min(400, field.preempt * 0.85);
    ctx.save();
    for (const i of visible) {
      const o = map.objects[i]!;
      const marks =
        o.kind === 'slider' &&
        (o.spans > 1 || o.ticks.length || (!batchedBall && time >= o.time && time <= o.end));
      const links = !hidden && s.data.number[i] !== 1 && i > 0;
      if (!links && !marks && !glyph && o.kind !== 'spinner') continue;
      const until = o.time - time;
      const fade = clamp((field.preempt - until) / fadeMs);
      const alpha = fade * clamp(1 + (o.end - time) / decay);
      if (links) {
        ctx.globalCompositeOperation = 'destination-over';
        follow(s, o, i, alpha * clamp(1 + until / decay));
        ctx.globalCompositeOperation = 'source-over';
      }
      if (alpha > 0 && o.kind === 'spinner') spinner(s, o, comboColor(s, i), alpha);
      if (marks && alpha > 0) {
        const body = hidden ? clamp((o.end - time) / (o.end - o.time + field.preempt * 0.6)) : 1;
        if (body > 0 || time === o.end)
          slider(s, o, i, comboColor(s, i), alpha * body, true, batchedBall);
      }
      if (glyph && o.kind !== 'spinner') {
        const result = heads[i];
        const elapsed = result ? time - result.time : -until;
        if (result?.result && elapsed > 0) continue;
        const opacity = hidden
          ? clamp((until / field.preempt - 0.3) / 0.3)
          : clamp(1 - elapsed / (result?.result === 0 ? 75 : decay));
        if (fade * opacity > 0) {
          ctx.globalAlpha = fade * opacity;
          drawNumber(s, glyph, i, field.x(o.x, i), field.y(o.y, i));
          ctx.globalAlpha = 1;
        }
      }
    }
    ctx.restore();
  }
  const other = s.second && !s.secondMap ? analysisFor(map, s.second) : undefined;
  const classic = classicSlider(s.replay);
  for (const i of visible) {
    const o = map.objects[i]!;
    const atTail = o.kind === 'slider' && classic;
    const event = atTail ? tails[i] : heads[i];
    const tailB = o.kind === 'slider' && !!s.second && classicSlider(s.second);
    const b = tailB ? other?.tails[i] : other?.heads[i];
    if (event) judgement(s, o, i, event, atTail, other && event.result === 0 ? 0 : undefined);
    if (b?.result === 0) judgement({ ...s, time: time + (s.secondOffset ?? 0) }, o, i, b, tailB, 1);
  }
}
