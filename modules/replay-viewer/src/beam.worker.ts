import { bindings, material } from './shared-renderer';
import { paintGridHud } from './paint';
import { restoreTile } from './tile-art';
import type { TileMessage } from './tile-renderer';
import type { PaintView } from './model';

type Load = Extract<TileMessage, { type: 'load' }>;
export type DrawSet = {
  type: 'frame';
  times: number[];
  cursorSize: number;
  trails: boolean;
  colors: PaintView['colors'][];
  showHidden: boolean;
  showFlashlight: boolean;
};
export type BeamRequest =
  | DrawSet
  | {
      type: 'load';
      tiles: Load[];
      layers: boolean;
      width: number;
      height: number;
    };

async function open({ width, height, tiles, layers }: Extract<BeamRequest, { type: 'load' }>) {
  const api = await bindings();
  const games = tiles.map(restoreTile);
  const players = games.map((game) => material({ ...game, width, height }, api));
  const single = players.length === 1;
  const x = single ? 0 : Math.ceil(width / 32) * 32;
  const y = single ? 0 : Math.ceil(height / 32) * 32;
  const fields = new OffscreenCanvas(width + x, height + y);
  const times = new Float64Array(players.length);
  let render: (data: DrawSet) => void;
  if (single) {
    const player = players[0]!;
    await player.connect(fields, false);
    render = (data) => {
      player.options(data.cursorSize, data.trails, 0);
      player.draw(times[0]!);
    };
  } else {
    if (players.length !== 4) throw Error('Invalid view count');
    const engine = new api.Beam(players[0]!, players[1]!, players[2]!, players[3]!);
    await engine.connect(fields);
    render = (data) => engine.draw(times, data.cursorSize, data.trails);
  }
  const device = (fields.getContext('webgpu') as GPUCanvasContext | null)?.getConfiguration()
    ?.device;
  if (!device) throw Error('Missing grid queue');
  let lost = false;
  void device.lost.then(() => (lost = true));
  device.addEventListener('uncapturederror', () => (lost = true));
  const composed = new OffscreenCanvas(fields.width, fields.height);
  composed.addEventListener('contextlost', () => {
    lost = true;
    fail();
  });
  const context = composed.getContext('2d');
  if (!context) throw Error('Missing HUD context');
  const ctx = context as unknown as CanvasRenderingContext2D;
  return (data: DrawSet) => {
    if (lost || context.isContextLost()) throw Error('Grid context lost');
    times.set(data.times);
    render(data);
    // Arm the real playfield queue before composing. No other device or synthetic fence.
    const fence = device.queue.onSubmittedWorkDone().then(
      () => !lost,
      () => false,
    );
    const bitmap = fields.transferToImageBitmap();
    if (!layers) {
      try {
        ctx.drawImage(bitmap, 0, 0);
      } finally {
        bitmap.close();
      }
    }
    for (const [i, game] of games.entries()) {
      paintGridHud(
        ctx,
        {
          ...game,
          second: null,
          time: times[i]!,
          colors: data.colors[i]!,
          cursorSize: data.cursorSize,
          trails: data.trails,
          showFlashlight: data.showFlashlight,
          showHidden: data.showHidden,
        },
        (i % 2) * x,
        (i >> 1) * y,
        width,
        height,
      );
    }
    // transferToImageBitmap replaces the 2D backing store with transparent black.
    const output = composed.transferToImageBitmap();
    return layers ? { bitmap, hud: output, fence } : { bitmap: output, hud: undefined, fence };
  };
}

let rendering: ReturnType<typeof open> | undefined;
let replies = Promise.resolve();
function fail() {
  self.postMessage({ failed: true });
}
self.onmessage = ({ data }: MessageEvent<BeamRequest>) => {
  if (data.type === 'load') {
    rendering = open(data);
    void rendering.catch(fail);
    return;
  }
  if (!rendering) return fail();
  void rendering
    .then((draw) => {
      const { bitmap, hud, fence } = draw(data);
      replies = replies
        .then(async () => {
          if (!(await fence)) {
            hud?.close();
            bitmap.close();
            fail();
            return;
          }
          self.postMessage({ bitmap, hud }, { transfer: hud ? [bitmap, hud] : [bitmap] });
        })
        .catch(fail);
    })
    .catch(fail);
};
