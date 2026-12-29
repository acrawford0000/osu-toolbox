// Diagnostic only. Reuse the decoded plays and skin files on the isolated
// grid WebView after the live trial, without CPU pixel readback between draws.
import { instrument, measure } from './native-grid/web/timestamps.mjs';
export async function profileGrid(page, plays, height, packed) {
  await page.evaluate(instrument, false);
  await page.evaluate(
    async ({ plays, height, packed }) => {
      const api = await import('/replay-wgpu/web_grid_probe.js');
      await api.default();
      const text = new TextEncoder();
      const players = plays.map(({ beatmap, replay }, i) => {
        const skin = window.fixtureSkins[i];
        const data = replay.auto ? [] : replay.frames.flat();
        const p = api.Player.from_view(
          text.encode(JSON.stringify(beatmap)),
          new Float64Array(data),
          text.encode(JSON.stringify(skin.rendererFiles)),
          0,
          !!replay.auto,
          replay.auto ? skin.client === 'stable' : !replay.lazer,
          960,
          height,
        );
        return p;
      });
      window.players = [];
      if (packed) {
        const beam = new api.Beam(...players);
        const canvas = new OffscreenCanvas(1920, height + 32 * Math.ceil(height / 32));
        await beam.connect(canvas);
        const times = new Float64Array(4);
        window.players.push({
          draw(ms) {
            beam.draw(times.fill(ms), 1, true);
            return { backend: 'webgpu' };
          },
          close() {
            beam.free();
          },
        });
      } else {
        for (const p of players) {
          const canvas = new OffscreenCanvas(960, height);
          await p.connect(canvas, false);
          p.options(1, true, 0);
          window.players.push({
            draw(ms) {
              p.draw(ms);
              return { backend: 'webgpu' };
            },
            close() {
              p.free();
            },
          });
        }
      }
    },
    { plays, height, packed },
  );
  return page.evaluate(measure, packed ? 1 : 4);
}
