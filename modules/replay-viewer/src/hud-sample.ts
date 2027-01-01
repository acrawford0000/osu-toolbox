import { type Beatmap, type Skin, sample } from './model.ts';
import { autoReplay } from './auto.ts';
import { lastEnd } from './clock.ts';
import { playfield, chart } from './playfield.ts';
import { skinLayer } from './skin-hud.ts';
import { finite, type Drawable } from './skin-layout.ts';
import { skinImage } from './skin.ts';
import { applyReplicaFlag } from './flags.ts';

type Widget = Pick<Drawable, 'name' | 'settings' | 'width' | 'height' | 'rotation' | 'scale'>;

// Fit actual rendered pixels, including transparent padding, rotated meters
// and custom-width fonts. Only the Element library pays for this readback.
function fit(source: CanvasRenderingContext2D, target: HTMLCanvasElement) {
  const { width, height } = source.canvas;
  const destination = target.getContext('2d');
  if (!destination) return false;
  destination.clearRect(0, 0, target.width, target.height);
  const data = new Uint32Array(source.getImageData(0, 0, width, height).data.buffer);
  let left = width,
    top = height,
    right = -1,
    bottom = -1;
  for (let i = 0; i < data.length; i++) {
    if (!data[i]) continue;
    const x = i % width,
      y = Math.floor(i / width);
    if (x < left) left = x;
    if (x > right) right = x;
    if (y < top) top = y;
    bottom = y;
  }
  if (right < 0) return false;
  const w = right - left + 1,
    h = bottom - top + 1;
  const scale = 0.83 * Math.min(target.width / w, target.height / h);
  destination.imageSmoothingQuality = 'high';
  destination.drawImage(
    source.canvas,
    left,
    top,
    w,
    h,
    (target.width - w * scale) / 2,
    (target.height - h * scale) / 2,
    w * scale,
    h * scale,
  );
  return true;
}

/** One small Auto chart, analysis and scratch buffer per open library.
 * The original playback, asset graph and layout never receive sample state. */
export function createHudSampler(map: Beatmap) {
  const replay = autoReplay(map, 'demo:hud');
  replay.player = 'Player';
  const field = playfield(map, replay);
  const data = chart(map);
  const buffer = document.createElement('canvas');
  buffer.width = 1024;
  buffer.height = 640;
  const ctx = buffer.getContext('2d', { willReadFrequently: true });
  const end = lastEnd(map);
  const start = map.objects[0]!.time;
  return (target: HTMLCanvasElement, skin: Skin, widget: Widget, fraction: number) => {
    if (!ctx) return false;
    const time = start + (end - start) * fraction;
    const { name, settings } = widget;
    if (name === 'PlayerFlag') applyReplicaFlag(replay, 'JP');
    const sprite =
      name === 'SkinnableSprite'
        ? skinImage(skin, String(settings.sprite_name ?? ''))
        : name === 'LegacyHealthDisplay'
          ? skinImage(skin, 'scorebar-bg')
          : undefined;
    const width = finite(widget.width) || undefined;
    const height = finite(widget.height) || undefined;
    const sx = finite(widget.scale[0], 1, 100),
      sy = finite(widget.scale[1], 1, 100);
    const scale = Math.max(Math.abs(sx), Math.abs(sy), 0.01);
    const drawable: Drawable = {
      ...widget,
      width,
      height,
      settings,
      rotation: finite(widget.rotation),
      scale: [sx / scale, sy / scale],
      offset: [0, 0],
      anchor: [0.5, 0.5],
      origin: [0.5, 0.5],
      children: [],
    };
    const span = Math.max(470, width ?? sprite?.width ?? 0, height ?? sprite?.height ?? 0);
    const unit = Math.min(1.8, (drawable.rotation ? 565 : 910) / span);
    const viewport = {
      x: 512 - 225 * unit,
      y: 320 - 135 * unit,
      width: 450 * unit,
      height: 270 * unit,
      unit,
    };
    ctx.resetTransform();
    ctx.clearRect(0, 0, buffer.width, buffer.height);
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';
    skinLayer(
      {
        ctx,
        replay,
        map,
        time,
        skin,
        field,
        data,
        viewport,
        previewHud: true,
        frames: [sample(replay, time), null],
        second: null,
        cursorSize: 1,
        colors: ['', ''],
        hidden: false,
        trails: false,
        showHidden: false,
        showFlashlight: false,
      },
      [drawable],
      viewport,
    );
    return fit(ctx, target);
  };
}
