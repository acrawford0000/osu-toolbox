import type { Skin } from '@osu-toolbox/module-replay-viewer/desktop';
import { skinFont } from '@osu-toolbox/module-replay-viewer/skin-layout';
import { anchorPoint, type Layer, type LayoutScene } from './layout';

type Point = [number, number];
type Matrix = [number, number, number, number, number, number];
type Area = { x: number; y: number; width: number; height: number; unit: number };
const identity: Matrix = [1, 0, 0, 1, 0, 0];
export const logicalHeight = 768;
export type Snap = 'off' | 'grid' | 'align';
export type Placement = {
  layer: Layer;
  matrix: Matrix;
  parent: Matrix;
  size: Point;
  anchor: Point;
  topLeft: Point;
  bottomRight: Point;
  handle: Point;
  area: Area;
  image?: HTMLImageElement;
};

function apply(matrix: Matrix, [x, y]: Point): Point {
  const [a, b, c, d, tx, ty] = matrix;
  return [a * x + c * y + tx, b * x + d * y + ty];
}

function inverseDelta([a, b, c, d]: Matrix, x: number, y: number): Point {
  const det = a * d - b * c;
  return Math.abs(det) > 1e-6 ? [(d * x - c * y) / det, (a * y - b * x) / det] : [0, 0];
}

function attached(parent: Matrix, [x, y]: Point, angle: number, [sx, sy]: Point): Matrix {
  const [a, b, c, d] = parent;
  const r = (angle * Math.PI) / 180;
  const cos = Math.cos(r),
    sin = Math.sin(r);
  return [
    (a * cos + c * sin) * sx,
    (b * cos + d * sin) * sx,
    (c * cos - a * sin) * sy,
    (d * cos - b * sin) * sy,
    x,
    y,
  ];
}

function stageArea(width: number, scene: LayoutScene, mode: number): Area {
  const viewport = { x: 0, y: 0, width, height: logicalHeight, unit: 1 };
  if (scene !== 'playfield') return viewport;
  if (mode === 1) {
    const aspect = width / logicalHeight;
    // Same attachment rectangle as taikoArea in Replay Viewer.
    const factor = aspect > 16 / 9 ? aspect / (16 / 9) : aspect < 5 / 4 ? aspect / (5 / 4) : 1;
    const unit = Math.min(factor, logicalHeight / 600);
    return { ...viewport, y: (logicalHeight * 135) / 480, height: unit * 200, unit };
  }
  const scale = Math.min(width / 640, logicalHeight / 480);
  return {
    x: width / 2 - 256 * scale,
    y: logicalHeight / 2 - 192 * scale,
    width: 512 * scale,
    height: 384 * scale,
    unit: 1,
  };
}

function sprite(layer: Layer, skin: Skin) {
  const key = layer.image
    ?.trim()
    .replaceAll('\\', '/')
    .replace(/(?:@2x)?\.[^./]+$/i, '')
    .toLowerCase();
  if (!key) return;
  const resolved = skin.images[key] ? key : key.split('/').at(-1)!;
  const image = skin.images[resolved];
  if (!image) return;
  const density = skin.density?.[resolved] ?? 1;
  return { image, width: image.naturalWidth / density, height: image.naturalHeight / density };
}

export function sceneText(layer: Layer, title: string, grade: string) {
  if (layer.name === 'BeatmapAttributeText') return title;
  if (layer.name === 'ScoreAttributeText') return grade;
  if (layer.name === 'PlayerName') return 'Studio';
  return layer.text;
}

export function scenePlacements(
  layers: Layer[],
  ratio: number,
  scene: LayoutScene,
  mode: number,
  skin: Skin,
  ctx?: CanvasRenderingContext2D,
  title = '',
  grade = '',
): Placement[] {
  const results = new Map<string, Placement>();
  const containers = new Set(layers.map((layer) => layer.parentId));
  const area = stageArea(logicalHeight * ratio, scene, mode);
  for (const layer of layers) {
    const parent = layer.parentId ? results.get(layer.parentId) : undefined;
    const frame = parent?.area ?? area;
    const matrix = parent?.matrix ?? identity;
    const [ax, ay] = anchorPoint(layer.anchor);
    const pivot = apply(matrix, [
      frame.x + ax * frame.width + layer.x * frame.unit,
      frame.y + ay * frame.height + layer.y * frame.unit,
    ]);
    const transform = attached(matrix, pivot, layer.rotation, [
      layer.scaleX * frame.unit,
      layer.scaleY * frame.unit,
    ]);
    const [ox, oy] = anchorPoint(layer.origin);
    const texture = sprite(layer, skin);
    const text = sceneText(layer, title, grade);
    const size = 26;
    let measured = text ? Math.max(24, text.length * 12) : 132;
    if (text && ctx) {
      ctx.save();
      ctx.font = skinFont(layer.font, layer.textWeight, size);
      measured = Math.max(24, ctx.measureText(text).width);
      ctx.restore();
    }
    const innerWidth =
      layer.width ??
      texture?.width ??
      (containers.has(layer.id) ? frame.width / frame.unit : measured);
    const innerHeight =
      layer.height ??
      (texture
        ? (texture.height * innerWidth) / texture.width
        : containers.has(layer.id)
          ? frame.height / frame.unit
          : layer.name.includes('Health')
            ? 12
            : size);
    const left = -ox * innerWidth,
      top = -oy * innerHeight;
    // Use the corner farthest from the origin so resizing works with any anchor,
    // including artwork whose origin is its bottom-right corner.
    const right = apply(transform, [left + innerWidth, top + innerHeight]);
    const handle = apply(transform, [
      left + (ox > 0.5 ? 0 : innerWidth),
      top + (oy > 0.5 ? 0 : innerHeight),
    ]);
    const corners = [
      apply(transform, [left, top]),
      apply(transform, [left + innerWidth, top]),
      apply(transform, [left, top + innerHeight]),
      right,
    ];
    results.set(layer.id, {
      layer,
      parent: matrix,
      matrix: transform,
      size: [innerWidth, innerHeight],
      anchor: pivot,
      handle,
      topLeft: [Math.min(...corners.map((p) => p[0])), Math.min(...corners.map((p) => p[1]))],
      bottomRight: [Math.max(...corners.map((p) => p[0])), Math.max(...corners.map((p) => p[1]))],
      area: { x: left, y: top, width: innerWidth, height: innerHeight, unit: 1 },
      image: texture?.image,
    });
  }
  return [...results.values()];
}

function closeDelta(
  values: readonly number[],
  targets: readonly number[],
  delta: number,
): number | undefined {
  let nearest: number | undefined;
  for (const value of values)
    for (const target of targets) {
      const diff = target - value - delta;
      if (Math.abs(diff) <= 12 && (nearest === undefined || Math.abs(diff) < Math.abs(nearest)))
        nearest = diff;
    }
  return nearest;
}

export function snapOffset(
  item: Placement,
  all: Placement[],
  x: number,
  y: number,
  ratio: number,
  snap: Snap,
): Point {
  const width = ratio * logicalHeight;
  if (snap === 'grid') {
    const stepX = width / 20,
      stepY = logicalHeight / 20;
    return [
      Math.round((item.anchor[0] + x) / stepX) * stepX - item.anchor[0],
      Math.round((item.anchor[1] + y) / stepY) * stepY - item.anchor[1],
    ];
  }
  if (snap !== 'align') return [x, y];
  const bounds = (placement: Placement, i: 0 | 1) => {
    const a = placement.topLeft[i],
      b = placement.bottomRight[i];
    return [a, (a + b) / 2, b];
  };
  const peers = all.filter(
    (p) =>
      p !== item &&
      !p.layer.id.startsWith(item.layer.id + '.') &&
      !item.layer.id.startsWith(p.layer.id + '.'),
  );
  const align = (i: 0 | 1, delta: number, extent: number) =>
    delta +
    (closeDelta(
      bounds(item, i),
      [0, extent / 2, extent, ...peers.flatMap((p) => bounds(p, i))],
      delta,
    ) ?? 0);
  return [align(0, x, width), align(1, y, logicalHeight)];
}

export function movePatch(item: Placement, x: number, y: number): Partial<Layer> {
  const [dx, dy] = inverseDelta(item.parent, x, y);
  return { x: Math.round(item.layer.x + dx), y: Math.round(item.layer.y + dy) };
}

export function resizePatch(item: Placement, x: number, y: number): Partial<Layer> {
  const { layer } = item;
  const [ox, oy] = anchorPoint(layer.origin);
  const [dx, dy] = inverseDelta(item.matrix, x, y);
  const [width, height] = item.size;
  const w = Math.max(1, width + dx / ((ox > 0.5 ? 0 : 1) - ox)),
    h = Math.max(1, height + dy / ((oy > 0.5 ? 0 : 1) - oy));
  if (layer.resizableWidth || layer.resizableHeight) {
    return {
      ...(layer.resizableWidth ? { width: Math.round(w) } : {}),
      ...(layer.resizableHeight ? { height: Math.round(h) } : {}),
    };
  }
  const factor = Math.max(
    0.05,
    Math.abs(dx) / width >= Math.abs(dy) / height ? w / width : h / height,
  );
  return { scaleX: layer.scaleX * factor, scaleY: layer.scaleY * factor };
}

export function drawSceneLayers(
  ctx: CanvasRenderingContext2D,
  placements: Placement[],
  title: string,
  grade: string,
) {
  const unit = ctx.canvas.height / logicalHeight;
  ctx.save();
  ctx.setTransform(unit, 0, 0, unit, 0, 0);
  for (const item of placements) {
    const { layer, matrix, area, image } = item;
    if (!layer.scaleX || !layer.scaleY) continue;
    const text = sceneText(layer, title, grade);
    ctx.save();
    ctx.transform(...matrix);
    ctx.globalAlpha = layer.opacity;
    if (image && layer.name === 'SkinnableSprite')
      ctx.drawImage(image, area.x, area.y, area.width, area.height);
    else if (layer.name === 'BoxElement' || layer.name === 'ArgonWedgePiece') {
      ctx.fillStyle = layer.color;
      ctx.fillRect(area.x, area.y, area.width, area.height);
    } else if (text) {
      ctx.font = skinFont(layer.font, layer.textWeight, 26);
      ctx.fillStyle = layer.color;
      ctx.textAlign = 'left';
      ctx.textBaseline = 'middle';
      ctx.fillText(text, area.x, area.y + area.height / 2);
    }
    ctx.restore();
  }
  ctx.restore();
}
