// Diagnostic only. Reuse the decoded plays and skin files on the isolated
// grid WebView after the live trial, without CPU pixel readback between draws.
import { resolve } from 'node:path';
import { build } from 'vite';
import { instrument, measure } from './native-grid/web/timestamps.mjs';
export async function profileGrid(page, plays, height, packed) {
  const [{ output }] = await build({
    configFile: false,
    logLevel: 'error',
    define: { __REPLAY_WASM__: 'true' },
    build: {
      write: false,
      lib: {
        entry: resolve('modules/replay-viewer/src/shared-renderer.ts'),
        formats: ['iife'],
        name: 'FieldProfile',
      },
    },
  });
  await page.evaluate(output[0].code + ';window.fieldProfile=FieldProfile;void 0');
  await page.evaluate(instrument, false);
  await page.evaluate(
    async ({ plays, height, packed }) => {
      const api = await import('/replay-wgpu/web_grid_probe.js');
      await api.default();
      const { material, standardStyle } = window.fieldProfile;
      const players = plays.map(({ beatmap, replay }, i) =>
        material({ map: beatmap, replay, skin: window.fixtureSkins[i], width: 960, height }, api),
      );
      const styles = window.fixtureSkins.map(standardStyle);
      window.players = [];
      if (packed) {
        const beam = new api.Beam(...players);
        const canvas = new OffscreenCanvas(1920, height + 32 * Math.ceil(height / 32));
        await beam.connect(canvas);
        styles.forEach((style, i) => beam.viewer_style(i, ...style));
        const times = new Float64Array(4);
        window.players.push({
          draw(ms) {
            beam.draw(times.fill(ms), 1, true, 0);
            return { backend: 'webgpu' };
          },
          close() {
            beam.free();
          },
        });
      } else {
        for (const [i, p] of players.entries()) {
          const canvas = new OffscreenCanvas(960, height);
          await p.connect(canvas, false);
          p.viewer_style(...styles[i]);
          p.options(1, true, 0, false, false, true);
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
