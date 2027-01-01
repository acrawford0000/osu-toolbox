import type { Skin, Replay } from '@osu-toolbox/module-replay-viewer/desktop';
import { drawFlag } from '@osu-toolbox/module-replay-viewer/flags';
import { drawResultComponent, resultSize, scoreText, type ScorePreview } from './result-components';
import { spriteBounds } from './painted-bounds';
import { maps, examples } from './song-data';
import { beatmapText, progressSize, skinFont } from '@osu-toolbox/module-replay-viewer/skin-layout';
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
  corner: Point;
  topLeft: Point;
  bottomRight: Point;
  handle: Point;
  area: Area;
  stage: Area;
  text: string;
  fontSize: number;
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
  // The song skin is attached to lazer's screen stack, below the 40-unit
  // toolbar and above the 50-unit footer. Its own coordinate space is 768 high.
  if (scene === 'song-select') {
    const height = logicalHeight - 40 - 50;
    return { ...viewport, y: 40, height, unit: height / logicalHeight };
  }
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

export function sceneText(layer: Layer, title: string, grade: string, replay?: Replay | null) {
  if (layer.name === 'BeatmapAttributeText') {
    const index = examples.findIndex((s) => s.title === title);
    const example = examples[index],
      info = maps[index];
    return beatmapText(
      layer.attribute ?? 4,
      layer.template ?? '{Label}: {Value}',
      example && info
        ? [
            '4',
            '5',
            '7',
            '8',
            info.stars,
            example.title,
            example.artist,
            example.diff,
            'Studio',
            info.length,
            'Ranked',
            String(example.bpm),
            '—',
            info.pp,
          ]
        : ['—', '—', '—', '—', '—', title],
    );
  }
  if (layer.name === 'ScoreAttributeText') return scoreText(layer.settings, grade, replay);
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
  measure?: (layer: Layer, width: number, height: number) => Omit<Area, 'unit'> | undefined,
  shift = 0,
  replay?: Replay | null,
): Placement[] {
  const results = new Map<string, Placement>();
  const containers = new Set(layers.map((layer) => layer.parentId));
  const area = stageArea(logicalHeight * ratio, scene, mode);
  if (scene === 'playfield' && mode === 0) area.y += (shift * area.width) / 512;
  const gameplay = scene === 'hud' || scene === 'playfield';
  for (const layer of layers) {
    const parent = layer.parentId ? results.get(layer.parentId) : undefined;
    const frame = parent?.area ?? area;
    const matrix = parent?.matrix ?? identity;
    const [ax, ay] = anchorPoint(layer.anchor);
    const pivot = apply(matrix, [
      frame.x + ax * frame.width + layer.x * frame.unit,
      frame.y + ay * frame.height + layer.y * frame.unit,
    ]);
    const footer = scene === 'results' && layer.name === 'ArgonResultsFooter';
    if (footer) {
      pivot[0] = area.width / 2;
      pivot[1] = area.height;
    }
    const transform = attached(matrix, pivot, layer.rotation, [
      layer.scaleX * frame.unit,
      layer.scaleY * frame.unit,
    ]);
    const [ox, oy] = footer ? ([0.5, 1] as const) : anchorPoint(layer.origin);
    const result =
      scene === 'results' ? resultSize(layer.name, frame.width / frame.unit) : undefined;
    const texture = sprite(layer, skin);
    const text = sceneText(layer, title, grade, replay);
    const size = layer.name === 'BeatmapAttributeText' || layer.name === 'PlayerName' ? 40 : 26;
    // Native text sizes describe a line box. Use the same cap height for
    // fallback measurement, the editor hit rectangle and the painted label.
    const fontSize = size === 40 ? 32 : size;
    let metrics: TextMetrics | undefined;
    let measured = text ? Math.max(24, text.length * 12) : 132;
    if (text && ctx) {
      ctx.save();
      ctx.font = skinFont(layer.font, layer.textWeight, fontSize);
      ctx.textAlign = 'left';
      ctx.textBaseline = 'middle';
      metrics = ctx.measureText(text);
      measured = Math.max(24, metrics.width);
      ctx.restore();
    }
    const progress = progressSize(
      layer.name,
      layer.width,
      layer.settings ?? {},
      frame.width / frame.unit,
    );
    const region = frame.width / frame.unit;
    const health = gameplay && ['DefaultHealthDisplay', 'ArgonHealthDisplay'].includes(layer.name);
    const relative = layer.settings?.use_relative_size !== false;
    const bar = layer.settings?.bar_height;
    const box = gameplay && layer.name === 'BoxElement';
    const wedge = gameplay && layer.name === 'ArgonWedgePiece';
    const ink =
      !health && !containers.has(layer.id)
        ? measure?.(layer, region, frame.height / frame.unit)
        : undefined;
    const layoutWidth =
      ink?.width ??
      (health
        ? relative
          ? Math.min(2, Math.max(0, layer.width ?? 0.98)) * region
          : (layer.width ?? 300)
        : undefined) ??
      progress?.width ??
      layer.width ??
      result?.[0] ??
      (box || wedge
        ? 400
        : layer.name === 'PlayerAvatar'
          ? 48
          : layer.name === 'PlayerFlag'
            ? 40
            : undefined) ??
      texture?.width ??
      (containers.has(layer.id) ? frame.width / frame.unit : measured);
    const layoutHeight =
      ink?.height ??
      (health ? (typeof bar === 'number' ? Math.max(0, Math.min(64, bar)) : 20) : undefined) ??
      progress?.height ??
      layer.height ??
      result?.[1] ??
      (box
        ? 80
        : wedge
          ? 100
          : layer.name === 'PlayerAvatar'
            ? layoutWidth
            : layer.name === 'PlayerFlag'
              ? layoutWidth / 1.4
              : undefined) ??
      (texture
        ? (texture.height * layoutWidth) / texture.width
        : containers.has(layer.id)
          ? frame.height / frame.unit
          : layer.name.includes('Health')
            ? 12
            : size);
    const areaLocal = {
      x: -ox * layoutWidth,
      y: -oy * layoutHeight,
      width: layoutWidth,
      height: layoutHeight,
      unit: 1,
    };
    let { x: left, y: top, width: innerWidth, height: innerHeight } = ink ?? areaLocal;
    if (texture && ctx && layer.name === 'SkinnableSprite') {
      const bounds = spriteBounds(texture.image);
      if (bounds) {
        left += bounds.x * layoutWidth;
        top += bounds.y * layoutHeight;
        innerWidth *= bounds.width;
        innerHeight *= bounds.height;
      }
    } else if (
      !gameplay &&
      metrics &&
      metrics.actualBoundingBoxRight + metrics.actualBoundingBoxLeft > 0
    ) {
      left -= metrics.actualBoundingBoxLeft;
      top += layoutHeight / 2 - metrics.actualBoundingBoxAscent;
      innerWidth = metrics.actualBoundingBoxRight + metrics.actualBoundingBoxLeft;
      innerHeight = metrics.actualBoundingBoxAscent + metrics.actualBoundingBoxDescent;
    }
    if (wedge) {
      const shear = layer.settings?.invert_shear === true ? 0.8 : -0.8;
      transform[2] += shear * transform[0];
      transform[3] += shear * transform[1];
    }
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
      parent: frame.unit === 1 ? matrix : [frame.unit, 0, 0, frame.unit, 0, 0],
      stage: area,
      text,
      fontSize,
      matrix: transform,
      size: [innerWidth, innerHeight],
      anchor: pivot,
      handle,
      corner: corners[0]!,
      topLeft: [Math.min(...corners.map((p) => p[0])), Math.min(...corners.map((p) => p[1]))],
      bottomRight: [Math.max(...corners.map((p) => p[0])), Math.max(...corners.map((p) => p[1]))],
      area: areaLocal,
      image: texture?.image,
    });
  }
  return [...results.values()];
}

/** CSS applies translation in screen space, then the local basis around this corner. */
export function previewBounds(item: Placement, ratio: number, displayRatio = ratio) {
  const width = ratio * logicalHeight;
  const [a, b, c, d] = item.matrix;
  return {
    x: item.corner[0] / width,
    y: item.corner[1] / logicalHeight,
    width: item.size[0] / width,
    height: item.size[1] / logicalHeight,
    matrix: [a, (b * ratio) / displayRatio, (c * displayRatio) / ratio, d] as [
      number,
      number,
      number,
      number,
    ],
    handleX: item.handle[0] / width,
    handleY: item.handle[1] / logicalHeight,
  };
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
      [
        0,
        extent / 2,
        extent,
        ...(i === 1
          ? [item.stage.y, item.stage.y + item.stage.height, item.stage.y + item.stage.height / 2]
          : []),
        ...peers.flatMap((p) => bounds(p, i)),
      ],
      delta,
    ) ?? 0);
  return [align(0, x, width), align(1, y, logicalHeight)];
}

export function movePatch(item: Placement, x: number, y: number): Partial<Layer> {
  const [dx, dy] = inverseDelta(item.parent, x, y);
  // Keep sub-unit nudges in scaled and rotated containers.
  return { x: +(item.layer.x + dx).toFixed(4), y: +(item.layer.y + dy).toFixed(4) };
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
      ...(layer.resizableWidth ? { width: +w.toFixed(4) } : {}),
      ...(layer.resizableHeight ? { height: +h.toFixed(4) } : {}),
    };
  }
  // A trimmed sprite or text run need not start at the layer origin.
  const [hx, hy] = inverseDelta(
    item.matrix,
    item.handle[0] - item.anchor[0],
    item.handle[1] - item.anchor[1],
  );
  const fx = hx ? dx / hx : 0;
  const fy = hy ? dy / hy : 0;
  const factor = Math.max(0.05, 1 + (Math.abs(fx) >= Math.abs(fy) ? fx : fy));
  return { scaleX: layer.scaleX * factor, scaleY: layer.scaleY * factor };
}

export function drawSceneLayers(
  ctx: CanvasRenderingContext2D,
  placements: Placement[],
  replay?: Replay | null,
  result?: ScorePreview,
) {
  const unit = ctx.canvas.height / logicalHeight;
  ctx.save();
  ctx.setTransform(unit, 0, 0, unit, 0, 0);
  const stage = placements[0]?.stage;
  if (stage) {
    ctx.beginPath();
    ctx.rect(stage.x, stage.y, stage.width, stage.height);
    ctx.clip();
  }
  for (const item of placements) {
    const { layer, matrix, area, image, text, fontSize } = item;
    if (!layer.scaleX || !layer.scaleY) continue;
    ctx.save();
    ctx.transform(...matrix);
    ctx.globalAlpha = layer.opacity;
    if (result && drawResultComponent(ctx, item, result)) {
      ctx.restore();
      continue;
    }
    if (layer.name === 'PlayerFlag' && replay)
      drawFlag(ctx, replay, area.x, area.y, area.width, area.height);
    else if (image && layer.name === 'SkinnableSprite')
      ctx.drawImage(image, area.x, area.y, area.width, area.height);
    else if (!image && layer.name === 'SkinnableSprite' && layer.image) {
      ctx.fillStyle = '#fff';
      ctx.font = skinFont(1, 700, 32);
      ctx.textAlign = 'center';
      ctx.fillText('?', area.x + area.width / 2, area.y);
      ctx.font = skinFont(1, 400, 12);
      ctx.fillText('Missing: ' + layer.image, area.x + area.width / 2, area.y + 18);
    } else if (layer.name === 'BoxElement' || layer.name === 'ArgonWedgePiece') {
      ctx.fillStyle = layer.color;
      ctx.fillRect(area.x, area.y, area.width, area.height);
    } else if (text) {
      ctx.font = skinFont(layer.font, layer.textWeight, fontSize);
      ctx.fillStyle = layer.color;
      ctx.textAlign = 'left';
      ctx.textBaseline = 'middle';
      ctx.fillText(text, area.x, area.y + area.height / 2);
    }
    ctx.restore();
  }
  ctx.restore();
}
