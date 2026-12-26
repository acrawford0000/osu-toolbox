import {
  chart,
  playfield,
  sample,
  skinLayer,
  type Beatmap,
  type Replay,
  type Skin,
} from '@osu-toolbox/module-replay-viewer/studio';
import { paintedBounds } from './painted-bounds';
import { anchorPoint, type Layer } from './layout';

// Measure counters and composite HUD widgets in their own local space. Reuse
// the playback painter so estimates, digit skins, live labels and offsets agree.
// Never read pixels back from the live (possibly accelerated) gameplay canvas.
export function hudBoundsReader() {
  const canvas = document.createElement('canvas');
  canvas.width = 512;
  canvas.height = 192;
  const ctx = canvas.getContext('2d', { willReadFrequently: true });
  return (skin: Skin, map: Beatmap, replay: Replay, time: number) => {
    if (!ctx) return;
    const field = playfield(map, replay);
    const data = chart(map);
    const frame = sample(replay, time);
    let remaining = 64;
    return (layer: Layer, width: number, height: number) => {
      const { name, settings, rotation, scaleX, scaleY } = layer;
      if (
        !remaining ||
        !scaleX ||
        !scaleY ||
        !/Counter|Meter|Display|Text|PlayerName|PlayerTeamFlag/.test(name)
      )
        return;
      remaining--;
      const origin = anchorPoint(layer.origin);
      const anchor = anchorPoint(layer.anchor);
      const viewport = {
        x: -width * anchor[0] - layer.x,
        y: -height * anchor[1] - layer.y,
        width,
        height,
        unit: 1,
      };
      // Leave room on either side for components with internal offsets.
      const x = Math.round(64 + 384 * origin[0]),
        y = Math.round(32 + 128 * origin[1]);
      // Tall meters and long labels can exceed the buffer. Retry at lower
      // density when paint touches its edge, keeping scratch memory constant.
      for (const density of [1, 0.5, 0.125]) {
        ctx.resetTransform();
        ctx.clearRect(0, 0, canvas.width, canvas.height);
        ctx.translate(x, y);
        ctx.scale(density, density);
        ctx.lineCap = ctx.lineJoin = 'round';
        // Cancel the outer basis only. Some widgets counter-rotate their own labels.
        ctx.scale(1 / scaleX, 1 / scaleY);
        ctx.rotate((-rotation * Math.PI) / 180);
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
            frames: [frame, null],
            second: null,
            cursorSize: 1,
            colors: ['', ''],
            hidden: false,
            trails: false,
            showHidden: false,
            showFlashlight: false,
          },
          [
            {
              name,
              settings: settings ?? {},
              rotation,
              width: layer.width,
              height: layer.height,
              scale: [scaleX, scaleY],
              offset: [layer.x, layer.y],
              anchor,
              origin,
              children: [],
            },
          ],
          viewport,
        );
        const bounds = paintedBounds(ctx);
        if (!bounds) return;
        if (
          bounds.x &&
          bounds.y &&
          bounds.x + bounds.width < canvas.width &&
          bounds.y + bounds.height < canvas.height
        )
          return {
            width: bounds.width / density,
            height: bounds.height / density,
            x: (bounds.x - x) / density,
            y: (bounds.y - y) / density,
          };
      }
    };
  };
}
