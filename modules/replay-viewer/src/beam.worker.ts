import { bindings, material, standardStyle } from './shared-renderer';
import { playfield } from './playfield';
import { paintGridHud, type FieldStyle } from './paint';
import { restoreTile } from './tile-art';
import type { TileMessage } from './tile-renderer';
import type { Clock } from './unlimited';
import type { PaintView } from './model';

type Load = Extract<TileMessage, { type: 'load' }>;
export type DrawSet = {
  type: 'frame';
  continuous: boolean;
  offsets: number[];
  clock: Clock;
  cursorSize: number;
  analysisCursor?: boolean;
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
  const styles: FieldStyle[] = [];
  const hidden = games.reduce(
    (bits, g, i) => (playfield(g.map, g.replay).hidden ? bits | (1 << i) : bits),
    0,
  );
  let render: (data: DrawSet) => void;
  if (single) {
    const player = players[0]!;
    await player.connect(fields, false);
    styles.push({
      balls: player.viewer_style(...standardStyle(games[0]!.skin)),
      digits: player.has_combo_font(),
    });
    render = (data) => {
      player.options(data.cursorSize, data.trails, 0, 0, data.showHidden && !!hidden, true);
      player.draw(times[0]!);
    };
  } else {
    if (players.length !== 4) throw Error('Invalid view count');
    const engine = new api.Beam(players[0]!, players[1]!, players[2]!, players[3]!);
    await engine.connect(fields);
    for (const [i, game] of games.entries()) {
      const bits = engine.viewer_style(i, ...standardStyle(game.skin));
      styles.push({ balls: !!(bits & 1), digits: !!(bits & 2) });
    }
    render = (data) =>
      engine.draw(times, data.cursorSize, data.trails, data.showHidden ? hidden : 0);
  }
  const device = (fields.getContext('webgpu') as GPUCanvasContext | null)?.getConfiguration()
    ?.device;
  if (!device) throw Error('Missing grid queue');
  let lost = false;
  void device.lost.then(() => (lost = true));
  device.addEventListener('uncapturederror', () => (lost = true));
  // In refresh-paced mode the window draws every overlay onto the chosen
  // playfield at its sampled timestamp. Underlays and additive blends need
  // the original destination, so never flatten them onto a transparent HUD.
  const composed = layers ? undefined : new OffscreenCanvas(fields.width, fields.height);
  composed?.addEventListener('contextlost', () => {
    lost = true;
    fail();
  });
  const context = composed?.getContext('2d');
  if (composed && !context) throw Error('Missing HUD context');
  const ctx = context as unknown as CanvasRenderingContext2D;
  let previous = Promise.resolve(true);
  return (data: DrawSet) => {
    if (lost || context?.isContextLost()) throw Error('Grid context lost');
    // Sample after message delivery. A busy host can release several credits
    // in one task. Reusing their send times would draw duplicate old frames.
    const { clock } = data;
    const sampled = Math.min(
      clock.end,
      clock.time + Math.max(0, performance.timeOrigin + performance.now() - clock.at) * clock.rate,
    );
    for (let i = 0; i < times.length; i++) times[i] = sampled + data.offsets[i]!;
    render(data);
    // Transferred bitmaps carry their GPU dependencies. Waiting for the
    // *current* fence on the CPU costs a refresh if notification arrives
    // just after rAF. Paced delivery waits for the previous submission,
    // keeping GPU work bounded to two sets even on a slower adapter.
    // Unlimited replenishes credits only on actual queue completion.
    const submitted = device.queue.onSubmittedWorkDone().then(
      () => !lost,
      () => false,
    );
    const fence = data.continuous ? submitted : previous;
    previous = submitted;
    const bitmap = fields.transferToImageBitmap();
    if (!composed) return { bitmap, styles, fence, sampled };
    {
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
          analysisCursor: data.analysisCursor,
          trails: data.trails,
          showFlashlight: data.showFlashlight,
          showHidden: data.showHidden,
        },
        (i % 2) * x,
        (i >> 1) * y,
        width,
        height,
        styles[i]!,
      );
    }
    // transferToImageBitmap replaces the 2D backing store with transparent black.
    const output = composed.transferToImageBitmap();
    return { bitmap: output, styles: undefined, fence, sampled };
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
      const { bitmap, styles, fence, sampled } = draw(data);
      replies = replies
        .then(async () => {
          if (!(await fence)) {
            bitmap.close();
            fail();
            return;
          }
          self.postMessage({ bitmap, styles, sampled }, { transfer: [bitmap] });
        })
        .catch(fail);
    })
    .catch(fail);
};
