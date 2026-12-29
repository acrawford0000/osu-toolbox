import type { Skin } from './model';
import { installWorkerFlag } from './flags';
import type { TileMessage } from './tile-renderer';

export function restoreTile(data: Extract<TileMessage, { type: 'load' }>) {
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
  installWorkerFlag(replay, flag, badge);

  return { map, replay, skin: { ...skin, images, animations, sounds: {} } };
}
