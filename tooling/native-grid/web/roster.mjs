import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import assert from 'node:assert/strict';

function read(item) {
  const bytes = readFileSync(item.path);
  assert.equal(createHash('sha256').update(bytes).digest('hex'), item.sha256.toLowerCase());
  return bytes.toString('base64');
}

// Transfer fixture bytes once over the local debugging connection. The server
// never hosts game files. Return only checksums for paused-frame comparisons.
export async function roster(page, url, file, backend) {
  const { mayday } = JSON.parse(readFileSync(file, 'utf8').replace(/^\uFEFF/, ''));
  assert.equal(mayday.cells.length, 4);
  await page.goto(url);
  if (process.env.GRID_TIMESTAMPS) {
    const { instrument } = await import('./timestamps.mjs');
    await page.evaluate(instrument, backend === 'scalar');
  }
  const chart = read(mayday.chart);
  const cells = mayday.cells.map((c, i) => ({
    skin: read(c.skin),
    recording: i === 3 ? '' : read(c.replay),
  }));
  for (const [i, cell] of [cells[0], ...cells].entries()) {
    assert.equal(new URL(page.url()).origin, new URL(url).origin);
    await page.evaluate(
      async ({ i, chart, cell, backend }) => {
        const { start } = await import('/probe.js');
        window.players ??= [];
        window.players.push(
          await start(Uint8Array.fromBase64(chart), i ? 960 : 1122, i ? 540 : 631, backend, {
            skin: Uint8Array.fromBase64(cell.skin),
            recording: Uint8Array.fromBase64(cell.recording),
          }),
        );
      },
      { i, chart, cell, backend: process.env.GRID_TIMESTAMPS ? 'webgpu' : backend },
    );
  }
  if (process.env.GRID_TIMESTAMPS) {
    const { measure } = await import('./timestamps.mjs');
    console.log('timing', backend, await page.evaluate(measure));
    return;
  }
  for (const ms of [212000, 226959, 230662, 239950]) {
    const refs = process.env.GRID_REFERENCES
      ? ['main', 'grid'].map((name) =>
          readFileSync(join(process.env.GRID_REFERENCES, name + '-' + ms + '.png')).toString(
            'base64',
          ),
        )
      : [];
    const rows = await page.evaluate(
      async ({ ms, refs }) => {
        const images = await Promise.all(
          refs.map((data) =>
            createImageBitmap(new Blob([Uint8Array.fromBase64(data)], { type: 'image/png' })),
          ),
        );
        const result = [];
        for (const p of window.players) {
          const info = await p.draw(ms);
          const canvas = document.querySelectorAll('canvas')[result.length];
          const target = document.createElement('canvas');
          target.width = canvas.width;
          target.height = canvas.height;
          const ctx = target.getContext('2d');
          ctx.drawImage(canvas, 0, 0);
          const pixels = ctx.getImageData(0, 0, target.width, target.height).data;
          const hash = crypto.subtle.digest('SHA-256', pixels);
          let different = 0,
            max = 0,
            total = 0;
          if (images.length) {
            const i = result.length - 1;
            const reference = images[i < 0 ? 0 : 1];
            if (
              reference.width !== (i < 0 ? 1122 : 1920) ||
              reference.height !== (i < 0 ? 631 : 1080)
            )
              throw Error('Reference dimensions');
            ctx.drawImage(
              images[i < 0 ? 0 : 1],
              i < 0 ? 0 : -(i % 2) * 960,
              i < 0 ? 0 : -Math.floor(i / 2) * 540,
            );
            const ref = ctx.getImageData(0, 0, target.width, target.height).data;
            for (let j = 0; j < ref.length; j++) {
              const delta = Math.abs(pixels[j] - ref[j]);
              if (delta) different++;
              max = Math.max(max, delta);
              total += delta;
            }
          }
          result.push({ backend: info.backend, hash, different, max, total });
        }
        return Promise.all(
          result.map(async (r) => [
            r.backend,
            Array.from(new Uint8Array(await r.hash))
              .map((b) => b.toString(16).padStart(2, '0'))
              .join(''),
            r.different,
            r.max,
            r.total,
          ]),
        );
      },
      { ms, refs },
    );
    console.log('roster', backend, ms, JSON.stringify(rows));
    assert.equal(rows.length, 5);
    assert.ok(rows.every((r) => r[0] === backend));
    if (refs.length)
      for (const [i, row] of rows.entries()) {
        const channels = 4 * (i ? 960 * 540 : 1122 * 631);
        assert.ok(
          row[3] <= 3 && row[4] / channels <= 0.001,
          `${backend} at ${ms}ms, view ${i}: max channel error ${row[3]}, mean ${row[4] / channels}`,
        );
      }
  }
  await page.evaluate(() => window.players.forEach((p) => p.close()));
}
