import { sharedField, sharedStandard } from './shared-renderer.ts';
import { paintedRenderer, recordRenderer, sharedAvailable } from './gpu.ts';
import { frameIndex, sample, type PaintView, type Replay, type Skin } from './model.ts';
import { playfield, chart, clamp } from './playfield.ts';
import { arc, fill, ink, light, rect, sprite, stroke, text, type Scene } from './brush.ts';
import { standard, standardFeedback } from './standard.ts';
import {
  mania,
  taiko,
  taikoBackdrop,
  taikoFeedback,
  fruit,
  catchLine,
  drawCatchObject,
  taikoArea,
} from './tracks.ts';
import { simulatedHealth } from './health.ts';
import { skinJudgements, skinLayer } from './skin-hud.ts';
import { finite, playbackHud } from './skin-layout.ts';
import { animated, skinImage } from './skin.ts';
import { beginTrackFrame, importedSprite, isArgon } from './standard-art.ts';
import { avoidsFruit, catchIndex, catchObjects, catchWidth, caught } from './catch.ts';
import { before, timingAt } from './drum.ts';
import { modText } from './review.ts';
import { playbackLabel } from './performance.ts';

function flashlight(s: Scene, shift: number) {
  const { ctx, frames, replay, viewport } = s;
  const settings = replay.lazer?.mods?.find((mod) => mod.acronym === 'FL')?.settings;
  const multiplier = clamp(finite(settings?.size_multiplier, 1), 0.5, 2);
  const first = replay.frames[0];
  const point = frames[0] ?? (s.time < (first?.[0] ?? 0) ? first : replay.frames.at(-1));
  let x = point?.[1] ?? 256,
    y = replay.mode === 2 ? catchLine(viewport) : (point?.[2] ?? 192),
    radius = 200;
  if (replay.mode === 0) {
    const elapsed = s.time - (first?.[0] ?? 0);
    if (replay.version >= 30_000_000 && elapsed > 0) {
      const delay = clamp(finite(settings?.follow_delay, 120), 120, 1200);
      // Sample a bounded history so seeking and continuous playback use
      // the same smoothed cursor position at the same map timestamp.
      let weight = 1;
      for (let i = 1; i <= 8; i++) {
        const frame = sample(replay, s.time - (delay * i) / 8);
        if (!frame) break;
        const add = (1 - i / 9) ** 2;
        x += frame[1] * add;
        y += frame[2] * add;
        weight += add;
      }
      x /= weight;
      y /= weight;
    }
    const results = skinJudgements(s);
    const combo = results[before(results, s.time) - 1]?.combo ?? 0;
    const scale =
      settings?.combo_based_size === false ? 1 : combo >= 200 ? 0.625 : combo >= 100 ? 0.8125 : 1;
    radius = 125 * scale;
  }
  radius *= multiplier;
  const lane = replay.mode === 1 ? taikoArea(viewport) : undefined;
  const shade =
    replay.mode === 3
      ? ctx.createLinearGradient(0, 275, 0, 36)
      : lane
        ? ctx.createLinearGradient(lane.x + lane.unit * 330, 0, lane.x + lane.unit * 720, 0)
        : ctx.createRadialGradient(x, y, radius, x, y, radius * 1.4);
  shade.addColorStop(0, 'transparent');
  shade.addColorStop(1, '#000');
  ctx.save();
  if (lane) {
    ctx.beginPath();
    ctx.rect(lane.x, lane.y, lane.width, lane.height);
    ctx.clip();
  }
  ctx.fillStyle = shade;
  ctx.fillRect(viewport.x, viewport.y - shift, viewport.width, viewport.height);
  ctx.restore();
}

type Player = 0 | 1;

function singleCursorTrail(s: Scene) {
  const { ctx, skin, replay, time } = s;
  const image = skinImage(skin, 'cursortrail');
  if (!image) return false;
  const separated = !skin.images.cursormiddle;
  const duration = separated ? 150 : 500;
  const step = 1000 / 60;
  const centred = !separated || skin.legacy?.cursorCentre !== false;
  const scale = s.cursorSize / 1.6;
  const rotation =
    skin.legacy?.cursorTrailRotate !== false && skin.legacy?.cursorRotate !== false
      ? (time / 10_000) * 2 * Math.PI
      : 0;
  const current = s.frames[0]!;
  ctx.save();
  if (!separated) ctx.globalCompositeOperation = 'lighter';
  function stamp(x: number, y: number, at: number) {
    ctx.save();
    ctx.globalAlpha = clamp(1 - (time - at) / duration);
    ctx.translate(x, y);
    ctx.rotate(rotation);
    importedSprite(s, 'cursortrail', 0, 0, scale, Infinity, { centred });
    ctx.restore();
  }
  // Adjacent continuous segments share an endpoint. Sample it only once.
  let nextTime = -Infinity;
  let next: ReturnType<typeof sample> = null;
  for (let t = Math.floor((time - duration) / step) * step; t < time; t += step) {
    const a = nextTime === t ? next : sample(replay, t);
    if (!a) continue;
    if (separated) stamp(a[1], a[2], t);
    else {
      nextTime = Math.min(time, t + step);
      const b = sample(replay, nextTime);
      next = b;
      if (!b) continue;
      const interval = Math.max(1, (image.width * scale) / Math.max(1, s.cursorSize) / 2.5);
      const span = Math.hypot(b[1] - a[1], b[2] - a[2]);
      const count = Math.min(32, Math.ceil(span / interval));
      for (let i = 0; i < count; i++) {
        const f = i / count;
        const x = a[1] + (b[1] - a[1]) * f,
          y = a[2] + (b[2] - a[2]) * f;
        if (Math.hypot(x - current[1], y - current[2]) >= interval) stamp(x, y, t);
      }
    }
  }
  ctx.restore();
  return true;
}

// Fixed offsets in map time give a paused seek exactly the same trail as a
// live frame. In particular no previous paint call can leak into an A–B loop.
// Both cursors share A's playfield. Convert B's recorded coordinates once per
// sample, including its trail, without mutating frames returned by sample().
function secondaryCursor(view: PaintView, field: ReturnType<typeof playfield>) {
  const other = view.second!;
  const b = playfield(view.secondMap ?? view.map, other);
  if (view.secondMap && other.mode === 0)
    return (at: number) => sample(other, at + (view.secondOffset ?? 0));
  const flipX = other.mode === 0 && b.flipX !== field.flipX;
  const flipY = other.mode === 0 && b.flipY !== field.flipY;
  return (at: number): ReturnType<typeof sample> => {
    const frame = sample(other, at + (view.secondOffset ?? 0));
    if (!frame || (!flipX && !flipY)) return frame;
    return [
      frame[0],
      flipX ? 512 - frame[1] : frame[1],
      flipY ? 384 - frame[2] : frame[2],
      frame[3],
    ];
  };
}
// Sample the map clock, including on paused seeks. Both players use the same
// width and fade curve so the trail describes movement, not the player slot.
function comparisonTrail(
  s: Scene,
  player: Player,
  at: (time: number) => ReturnType<typeof sample>,
) {
  const { ctx, time, cursorSize } = s;
  const color = s.colors[player];
  const duration = 360;
  const steps = 45;
  ctx.save();
  let a = at(time - duration);
  for (let i = 1; i <= steps; i++) {
    const b = at(time - duration * (1 - i / steps));
    if (a && b && (a[1] !== b[1] || a[2] !== b[2])) {
      const weight = i / steps;
      const width = cursorSize * (1.5 + 5 * weight);
      ctx.beginPath();
      ctx.moveTo(a[1], a[2]);
      ctx.lineTo(b[1], b[2]);
      ctx.globalAlpha = 0.13 * weight;
      stroke(ctx, color, width * 2.4);
      ctx.globalAlpha = 0.78 * weight ** 1.5;
      stroke(ctx, color, width);
    }
    a = b;
  }
  ctx.restore();
}
function trail(s: Scene, player: Player, other?: ReturnType<typeof secondaryCursor>) {
  const { ctx, frames, colors, time } = s;
  const skin = player && s.distinctCursors ? (s.secondSkin ?? s.skin) : s.skin;
  const replay = player ? s.second : s.replay;
  if (!replay || !frames[player]) return;
  if (s.second && replay.mode === 0 && !s.distinctCursors) {
    comparisonTrail(s, player, other ?? ((t) => sample(replay, t)));
    return;
  }
  if (!s.second && replay.mode === 0 && singleCursorTrail(s)) return;
  const catcher = replay.mode === 2;
  const argon = !s.second && replay.mode === 0 && isArgon(skin);
  const y = catchLine(s.viewport) + 5;
  ctx.save();
  let previous = other ? other(time - 180) : sample(replay, time - 180);
  for (let i = 18; i >= 1; i--) {
    const a = previous,
      b = other ? other(time - 10 * (i - 1)) : sample(replay, time - 10 * (i - 1));
    previous = b;
    if (catcher && player && i % 3 === 0) continue;
    if (!a || !b) continue;
    const weight = (19 - i) / 18;
    ctx.globalAlpha = argon ? weight ** 4 : 0.11 + weight * 0.64;
    const width = (catcher && player ? 5.2 : 2.9) * (0.7 + weight * 0.55) * s.cursorSize;
    ctx.beginPath();
    ctx.moveTo(a[1], catcher ? y : a[2]);
    ctx.lineTo(b[1], catcher ? y : b[2]);
    stroke(ctx, argon ? '#f65d8a' : colors[player], argon ? width * 1.5 : width);
    if (!catcher) sprite(ctx, animated(skin, 'cursortrail', time), a[1], a[2], 3 * width);
  }
  ctx.restore();
}

function cursorExpand(s: Scene) {
  if (s.skin.legacy?.cursorExpand === false) return 1;
  const { frames } = s.replay;
  let i = frameIndex(frames, s.time);
  if (i < 0) return 1;
  const pressed = !!(frames[i]![3] & 15);
  // Find the current press/release transition within the 100 ms animation.
  const start = s.time - 100;
  const min = Math.max(0, i - 512);
  while (i > min && frames[i]![0] > start && !!(frames[i - 1]![3] & 15) === pressed) i--;
  if (i === 0 && !pressed) return 1;
  const t = clamp((s.time - frames[i]![0]) / 100);
  return 1 + 0.3 * (pressed ? 1 - (1 - t) ** 2 : (1 - t) ** 2);
}

function marker(s: Scene, player: Player, x: number, y: number, r: number) {
  const { ctx, colors } = s;
  const skin = player && s.distinctCursors ? (s.secondSkin ?? s.skin) : s.skin;
  const color = colors[player];
  const owner =
    player && s.second ? { ...s, skin, replay: s.second, time: s.time + (s.secondOffset ?? 0) } : s;
  const cursor = animated(skin, 'cursor', owner.time);
  if ((!s.second || s.distinctCursors) && s.replay.mode === 0 && cursor) {
    ctx.save();
    ctx.translate(x, y);
    if (skin.legacy?.cursorRotate !== false)
      ctx.rotate(((owner.time % 10_000) / 10_000) * 2 * Math.PI);
    const scale = s.cursorSize / 1.6;
    const centred = skin.legacy?.cursorCentre !== false;
    importedSprite(owner, 'cursor', 0, 0, scale * cursorExpand(owner), Infinity, {
      image: cursor,
      centred,
    });
    ctx.restore();
    importedSprite(owner, 'cursormiddle', x, y, scale, Infinity, { centred });
    return;
  }
  if (!s.second && !player && s.replay.mode === 0 && isArgon(skin)) {
    const outer = 8.8 * s.cursorSize * cursorExpand(s);
    const rim = ctx.createLinearGradient(x, y - outer, x, y + outer);
    rim.addColorStop(0, '#fc618f');
    rim.addColorStop(1, '#bb1a41');
    arc(ctx, x, y, outer);
    fill(ctx, '#9e3d5a66');
    arc(ctx, x, y, outer * 0.88);
    stroke(ctx, rim, outer * 0.24);
    arc(ctx, x, y, outer * 0.96);
    stroke(ctx, '#ffffffcc', outer * 0.08);
    arc(ctx, x, y, 1.76 * s.cursorSize);
    fill(ctx, '#ffffff');
    return;
  }
  if (!skin.flat) {
    const glow = ctx.createRadialGradient(x, y, 0, x, y, r * 3.15);
    glow.addColorStop(0, color);
    glow.addColorStop(1, 'transparent');
    arc(ctx, x, y, 3.15 * r);
    ctx.globalAlpha = 0.62;
    fill(ctx, glow);
    ctx.globalAlpha = 1;
  }
  // A common circular cursor keeps the color and letter as the identity cues.
  arc(ctx, x, y, r);
  fill(ctx, color);
  stroke(ctx, ink, 2.6);
  stroke(ctx, light, 1.3);
  arc(ctx, x, y, r * 0.36);
  fill(ctx, light);
}

function drawCatcher(
  s: Scene,
  replay: Replay,
  player: Player,
  x: number,
  y: number,
  dash: boolean,
) {
  const { ctx, map, colors } = s;
  const time = s.time + (player ? (s.secondOffset ?? 0) : 0);
  const skin = player ? (s.secondSkin ?? s.skin) : s.skin;
  const field = player ? playfield(map, replay) : s.field;
  const width = catchWidth(field);
  const objects = catchObjects(map, replay);
  let state = 'idle';
  let changedAt: number | undefined;
  if (objects) {
    const last = catchIndex(objects, time, true);
    // Missed bananas do not change animation state. Recent fruit use their
    // recorded offset on the plate, so a backwards seek draws the same pile.
    const rotten = avoidsFruit(replay);
    const linger = replay.version < 30_000_000 ? 650 : 120;
    let placed = 0;
    for (let i = last - 1; i >= Math.max(0, last - 24); --i) {
      const object = objects[i]!;
      const hit = caught(object, replay, field) !== rotten;
      if (changedAt === undefined && (hit || object.kind !== 'banana')) {
        changedAt = object.time;
        state = hit ? (timingAt(map, object.time)?.kiai ? 'kiai' : 'idle') : 'fail';
      }
      if (!hit && (object.kind === 'fruit' || object.kind === 'droplet')) break;
      if (
        hit &&
        !rotten &&
        (object.kind === 'fruit' || object.kind === 'banana') &&
        time - object.time < linger &&
        placed < 5
      ) {
        const position = clamp(sample(replay, object.time)![1], 0, 512);
        ctx.save();
        ctx.globalAlpha *= clamp(2 * (1 - (time - object.time) / linger));
        drawCatchObject(s, object, x + object.x - position, y - 10 - 6 * placed++, 0.5);
        ctx.restore();
      }
    }
  }
  const elapsed = time - (changedAt ?? 0);
  let drawn = false;
  for (const name of ['fruit-catcher-' + state, 'fruit-catcher-idle', 'fruit-ryuuta']) {
    if (s.second && s.genericCatchers) break;
    const art = animated(skin, name, elapsed);
    if (!art?.naturalWidth) continue;
    const density = skin.density?.[name] ?? skin.density?.[name + '-0'] ?? 1;
    const factor = (0.35 * field.radius) / 32;
    const w = (art.naturalWidth * factor) / density;
    const h = (art.naturalHeight * factor) / density;
    const before = sample(replay, time - 25)?.[1] ?? x;
    ctx.save();
    ctx.translate(x, y);
    const facing = before > x ? -1 : 1;
    ctx.scale(facing, 1);
    // Sample the replay itself so dash afterimages survive seeking and loops.
    if (s.trails && !s.second && dash) {
      ctx.save();
      for (let age = 120; age > 0; age -= 20) {
        const prior = sample(replay, time - age);
        if (!prior || prior[3] !== 1) continue;
        const dx = clamp(prior[1], 0, 512) - x;
        if (Math.abs(dx) < 2) continue;
        ctx.globalAlpha = (140 - age) / 320;
        sprite(ctx, art, dx * facing, h / 2 - 16 * factor, w, h);
      }
      ctx.restore();
    }
    sprite(ctx, art, 0, h / 2 - 16 * factor, w, h);
    ctx.restore();
    drawn = true;
    break;
  }
  if (!drawn || s.second) {
    rect(ctx, x - width / 2, y - 3, width, 7, 4, colors[player]);
    stroke(ctx, dash ? light : ink, dash ? 2.3 : 1.4);
  }
  return width / 2;
}

function cursors(s: Scene, other?: ReturnType<typeof secondaryCursor>) {
  const { ctx, frames, colors, replay } = s;
  const catcher = replay.mode === 2;
  const skinnedCatcher =
    catcher &&
    !s.second &&
    (animated(s.skin, 'fruit-catcher-idle') || animated(s.skin, 'fruit-ryuuta'));
  if (s.trails && !skinnedCatcher) {
    trail(s, 1, other);
    trail(s, 0);
  }
  for (const p of [1, 0] as const) {
    const f = frames[p];
    if (!f) continue;
    const x = catcher ? clamp(f[1], 0, 512) : f[1],
      y = catcher ? catchLine(s.viewport) : f[2];
    const pressed = catcher ? f[3] === 1 : !!(f[3] & 15);
    const r = (pressed ? 10.25 : 8.8) * s.cursorSize * (catcher ? 0.72 : 1);
    ctx.save();
    if (catcher && s.second) ctx.globalAlpha *= 0.68;
    const half = catcher ? drawCatcher(s, p ? s.second! : replay, p, x, y, pressed) : 0;
    ctx.restore();
    if (!catcher) marker(s, p, x, y, r);
    if (s.second) {
      // Keep both tags outside the pair as the paths cross.
      const other = frames[p ? 0 : 1];
      const side = other && other[1] !== x ? Math.sign(x - other[1]) : p ? 1 : -1;
      const tx = clamp(x + side * (catcher ? half + 15 : 1.65 * r + 6), -37, 549);
      const ty = catcher ? y : clamp(y + (p ? 1 : -1) * (1.45 * r + 5), -26, 410);
      rect(ctx, tx - 9, ty - 9, 18, 18, 5, ink);
      stroke(ctx, colors[p], 1.5);
      text(ctx, s.labels?.[p] ?? (p ? 'B' : 'A'), tx, ty + 0.3, 11.5);
    }
  }
}

/** An intentionally empty native layout still owns the HUD for that mode. */
export function hasPlaybackHud(skin: Skin, mode: number): boolean {
  return playbackHud(skin.lazer, mode) !== undefined;
}

/** Draw a complete transparent frame in the 512 × 384 gameplay coordinate system.
 * Canvas dimensions are physical pixels. The host owns the background. */
const latestView = new WeakMap<object, PaintView>();
export function paint(ctx: CanvasRenderingContext2D, view: PaintView, batch?: object): void {
  const { width, height } = ctx.canvas;
  if (!width || !height) return;
  if (sharedAvailable) latestView.set(ctx.canvas, view);
  beginTrackFrame(batch);
  if (view.stack && view.stack.length > 1) {
    recordRenderer(ctx.canvas, 'Canvas 2D');
    const h = height / view.stack.length;
    const unit = clamp(Math.min(width / 850, h / 110), 0.8, 2);
    view.stack.forEach((t, i) => {
      const y = Math.round(i * h);
      panel(
        ctx,
        {
          ...view,
          stack: undefined,
          second: null,
          replay: t.replay,
          map: t.map,
          skin: t.skin ?? view.skin,
          time: view.time + t.shift,
          colors: [t.color, view.colors[0]],
        },
        t.id,
        0,
        y,
        width,
        Math.round((i + 1) * h) - y,
        unit,
      );
    });
    return;
  }
  if (
    (view.comparisonView === 'split' || view.replay.mode === 3 || view.second?.mode === 3) &&
    view.second
  ) {
    // Share the output canvas so a captured clip contains both playfields.
    const stacked = view.replay.mode === 1 || view.second.mode === 1;
    const boundary = Math.round((stacked ? height : width) * clamp(view.division ?? 0.5, 0.3, 0.7));
    const w = stacked ? width : boundary,
      h = stacked ? boundary : height;
    const unit = clamp(Math.min(width / 850, height / 475), 0.8, 3);
    panel(ctx, { ...view, second: null }, view.labels?.[0] ?? 'A', 0, 0, w, h, unit);
    panel(
      ctx,
      {
        ...view,
        replay: view.second,
        maniaSpeed: view.secondManiaSpeed,
        skin: view.secondSkin ?? view.skin,
        time: view.time + (view.secondOffset ?? 0),
        map: view.secondMap ?? view.map,
        second: null,
        colors: [view.colors[1], view.colors[0]],
      },
      view.labels?.[1] ?? 'B',
      stacked ? 0 : w,
      stacked ? h : 0,
      stacked ? width : width - w,
      stacked ? height - h : height,
      unit,
    );
    return;
  }
  fieldFrame(ctx, view, 0, 0, width, height);
}

function panel(
  ctx: CanvasRenderingContext2D,
  view: PaintView,
  slot: string,
  x: number,
  y: number,
  width: number,
  height: number,
  unit: number,
) {
  const { replay, time } = view;
  const ended = time > replay.frames.at(-1)![0];
  const hp = simulatedHealth(replay, time);
  const status = ended
    ? 'Replay ended'
    : replay.auto
      ? 'Generated'
      : time < replay.frames[0]![0]
        ? 'Waiting'
        : hp === undefined
          ? ''
          : Math.round(hp * 100) + '% HP';
  const compact = height < ctx.canvas.height / 2 && replay.mode === 1;
  const header = Math.min(Math.round(unit * (compact ? 21 : 27)), height);
  ctx.save();
  ctx.resetTransform();
  ctx.beginPath();
  ctx.rect(x, y, width, height);
  ctx.clip();
  ctx.clearRect(x, y, width, height);
  ctx.fillStyle = '#0b0e18e8';
  ctx.fillRect(x, y, width, header);
  // Inactive recordings retain their label without a live player accent.
  ctx.fillStyle = ended || time < replay.frames[0]![0] ? light : view.colors[0];
  ctx.fillRect(x, y, 4 * unit, header);
  ctx.font = '600 ' + 13 * unit + 'px system-ui, sans-serif';
  ctx.textBaseline = 'middle';
  ctx.textAlign = 'left';
  const name = slot + ' · ' + replay.player + ' · ' + playbackLabel(replay);
  const details = [view.map.version, modText(replay)].filter(Boolean).join(' · ');
  const available = Math.max(
    0,
    width -
      24 * unit -
      (status ? Math.min(width * 0.38, ctx.measureText(status).width) + 8 * unit : 0),
  );
  const full = compact
    ? slot + ' · ' + replay.player + ' · ' + view.map.version
    : name + ' · ' + details;
  ctx.fillText(
    ctx.measureText(full).width <= available ? full : name,
    x + 11 * unit,
    y + header / 2,
    available,
  );
  if (status) {
    ctx.textAlign = 'right';
    ctx.fillStyle = light;
    ctx.fillText(status, x + width - 10 * unit, y + header / 2, width * 0.38);
  }
  ctx.restore();
  if (height <= header) return;
  // Use matching geometry for both Taiko strips, even off centre. This keeps
  // the two receptors aligned and gives equal time offsets equal distances.
  const extent = replay.mode === 1 ? Math.min(height, ctx.canvas.height - height) : height;
  const room = extent - header;
  if (room <= 0) return;
  fieldFrame(ctx, view, x, y + header + (height - extent) / 2, width, room, !ended);
}

// The GPU already rendered and cleared every quadrant. Clip the original skin
// layers to the same tile-local viewport without touching the playfield pixels.
export type FieldStyle = { balls: boolean; digits: boolean };
export function paintGridHud(
  ctx: CanvasRenderingContext2D,
  view: PaintView,
  x: number,
  y: number,
  width: number,
  height: number,
  style: FieldStyle,
) {
  fieldFrame(ctx, view, x, y, width, height, true, style);
}

function fieldFrame(
  ctx: CanvasRenderingContext2D,
  view: PaintView,
  x: number,
  y: number,
  width: number,
  height: number,
  drawObjects = true,
  preRendered?: FieldStyle,
) {
  if (!width || !height) return;
  const { replay, second, map, time } = view;
  const field = playfield(map, replay);
  const scale = Math.min(width / 640, height / 480);
  const centerY = 192;
  const viewport = {
    x: 256 - width / (2 * scale),
    y: centerY - height / (2 * scale),
    width: width / scale,
    height: height / scale,
    unit: height / scale / 768,
  };
  // The original storyboard-aligned standard field sits 8 game units lower.
  // Offset the map, cursor and playfield overlays together. The HUD stays screen-anchored.
  const shift =
    replay.mode === 0 && (replay.auto ? view.skin.client === 'stable' : replay.version < 30_000_000)
      ? 8
      : 0;
  const sampleB = second ? secondaryCursor(view, field) : undefined;
  const scene: Scene = {
    ...view,
    ctx,
    field,
    data: chart(map),
    hidden: view.showHidden && field.hidden,
    frames: [sample(replay, time), sampleB?.(time) ?? null],
    viewport,
  };
  ctx.save();
  ctx.resetTransform();
  if (x || y || width !== ctx.canvas.width || height !== ctx.canvas.height) {
    ctx.beginPath();
    ctx.rect(x, y, width, height);
    ctx.clip();
  }
  if (!preRendered) ctx.clearRect(x, y, width, height);
  const rendered =
    !!preRendered ||
    (sharedAvailable &&
      drawObjects &&
      x === 0 &&
      y === 0 &&
      width === ctx.canvas.width &&
      height === ctx.canvas.height &&
      sharedField(
        ctx,
        view,
        width,
        height,
        () => {
          if (
            ctx.canvas.isConnected &&
            latestView.get(ctx.canvas) === view &&
            ctx.canvas.width === width &&
            ctx.canvas.height === height
          )
            paint(ctx, view);
        },
        scene.hidden,
        replay.mode === 1
          ? () => {
              ctx.save();
              ctx.translate(width / 2, height / 2);
              ctx.scale(scale, scale);
              ctx.translate(-256, -centerY);
              ctx.lineCap = 'round';
              ctx.lineJoin = 'round';
              try {
                return taikoBackdrop(scene);
              } finally {
                ctx.restore();
              }
            }
          : undefined,
      ));
  if (!preRendered) recordRenderer(ctx.canvas, paintedRenderer(rendered));
  ctx.translate(x + width / 2, y + height / 2);
  ctx.scale(scale, scale);
  ctx.translate(-256, -centerY);
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  ctx.globalAlpha = 1;

  if (rendered) {
    ctx.translate(0, shift);
    if (replay.mode === 0)
      standardFeedback(scene, undefined, preRendered ?? sharedStandard(ctx.canvas));
    if (replay.mode === 1) taikoFeedback(scene);
    if (replay.mode === 2 && !scene.skin.legacy) {
      ctx.save();
      ctx.globalCompositeOperation = 'destination-over';
      rect(ctx, -8, catchLine(viewport), 528, 2, 1, '#ffffff47');
      ctx.restore();
    }
    if (replay.mode === 3) mania(scene, true);
    if (field.flashlight && view.showFlashlight) flashlight(scene, shift);
    // The GPU already drew the trail. Composite the animated marker last so
    // it remains visible over judgement sprites, spinner art and Flashlight.
    if (replay.mode === 0 && scene.frames[0]) {
      const [, cx, cy, keys] = scene.frames[0];
      ctx.save();
      marker(scene, 0, cx, cy, (keys & 15 ? 10.25 : 8.8) * scene.cursorSize);
      ctx.restore();
    }
    if (replay.mode === 2) cursors(scene);
    ctx.translate(0, -shift);
  } else if (drawObjects) {
    ctx.translate(0, shift);
    switch (replay.mode) {
      case 1:
        taiko(scene);
        break;
      case 2:
        fruit(scene);
        break;
      case 3:
        mania(scene);
        break;
      default:
        if (second?.mode === 0 && view.secondMap) {
          const otherTime = time + (view.secondOffset ?? 0);
          const otherField = playfield(view.secondMap, second);
          const otherSkin = view.secondSkin ?? view.skin;

          ctx.save();
          standard({
            ...scene,
            second: null,
            patternColor: view.tintPatterns ? view.colors[0] : undefined,
          });
          ctx.restore();
          ctx.save();
          standard({
            ...scene,
            second: null,
            replay: second,
            map: view.secondMap,
            skin: otherSkin,
            time: otherTime,
            field: otherField,
            data: chart(view.secondMap),
            hidden: view.showHidden && otherField.hidden,
            frames: [sample(second, otherTime), null],
            patternColor: view.tintPatterns ? view.colors[1] : undefined,
          });
          ctx.restore();
        } else standard(scene);
    }
    if (field.flashlight && view.showFlashlight) flashlight(scene, shift);
    if (replay.mode === 0 || replay.mode === 2) cursors(scene, sampleB);
    ctx.translate(0, -shift);
  }
  // Tournament broadcasts supply the actual player score and PP in their own overlay.
  if (replay.live) {
    ctx.restore();
    return;
  }
  const overlays = view.skin.lazer?.overlays[replay.mode];
  if (drawObjects && overlays?.length) {
    const area =
      replay.mode === 1
        ? taikoArea(viewport)
        : { x: 0, y: shift, width: 512, height: 384, unit: viewport.unit };
    skinLayer(scene, overlays, area);
  }
  const hud = playbackHud(view.skin.lazer, replay.mode);
  if (hud?.length) skinLayer(scene, hud, viewport);
  ctx.restore();
}
