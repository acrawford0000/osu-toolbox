import { prepareShared } from './shared-renderer';
import { paint } from './paint';
import { replayAcceleration, setReplayAcceleration, sharedPreference } from './gpu';
import { installWorkerFlag } from './flags';
import type { TileMessage, TileResult } from './tile-renderer';
import type { PaintView, Skin } from './model';

let game: Pick<PaintView, 'map' | 'replay' | 'skin'>;
const buffer = new OffscreenCanvas(1, 1);
const ctx = buffer.getContext('2d')!;
self.onmessage = async ({ data }: MessageEvent<TileMessage>) => {
  if (data.type === 'load') {
    const { skin, replay, map, flag, badge } = data;
    // The shared sprite routines read intrinsic image dimensions, never DOM
    // layout. Supply those aliases on this worker's transferred bitmaps.
    for (const img of Object.values(skin.images)) {
      Object.defineProperties(img, {
        naturalWidth: { value: img.width },
        naturalHeight: { value: img.height },
      });
    }
    const images = skin.images as unknown as Skin['images'];
    const animations = Object.fromEntries(
      Object.entries(skin.animations).map(([k, keys]) => [k, keys.map((key) => images[key]!)]),
    );
    game = { map, replay, skin: { ...skin, images, animations, sounds: {} } };
    installWorkerFlag(replay, flag, badge);
    return;
  }
  if (buffer.width !== data.width) buffer.width = data.width;
  if (buffer.height !== data.height) buffer.height = data.height;
  setReplayAcceleration(data.acceleration);
  const view = { ...game, ...data.view, second: null };
  const ready = sharedPreference() && prepareShared(buffer, view, data.width, data.height);
  if (ready) await ready;
  const context = ctx as unknown as CanvasRenderingContext2D;
  paint(context, view);
  // A failed WebGPU submission starts a fresh WebGL binding. Resolve that
  // once before sending the only bitmap that a paused preview requested.
  if (ready && replayAcceleration().shared === 'fallback') {
    const retry = prepareShared(buffer, view, data.width, data.height);
    if (retry && retry !== ready) {
      await retry;
      paint(context, view);
    }
  }
  const bitmap = buffer.transferToImageBitmap();
  self.postMessage({ bitmap, stats: replayAcceleration() } satisfies TileResult, {
    transfer: [bitmap],
  });
};
