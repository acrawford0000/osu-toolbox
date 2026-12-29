// Compare already captured, same-clock frames. This is an offline visual
// diagnostic. Never include screenshots or pixel readbacks in timing trials.
import { chromium } from '@playwright/test';
import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import assert from 'node:assert/strict';

const [web, native, standard, destination] = process.argv.slice(2);
assert.ok(
  web && native && standard && destination,
  'Expected web, native, standard and report paths',
);
const read = (path) => JSON.parse(readFileSync(path, 'utf8').replace(/^\uFEFF/, ''));
const png = (path) => readFileSync(path).toString('base64');
const browser = await chromium.launch({ args: ['--disable-gpu'] });
const rows = [];
try {
  const page = await browser.newPage();
  for (const [id, folder] of [
    ['mania4', 'mania'],
    ['triumph', 'mania-1'],
    ['regret', 'mania-2'],
    ['taiko', 'taiko'],
    ['standard', 'standard'],
  ]) {
    const reference = resolve(web, folder);
    const canvas = read(resolve(reference, 'feedback-canvas.json'));
    const gpu = read(resolve(reference, 'feedback-auto.json'));
    assert.equal(canvas.length, gpu.length);
    for (const [i, row] of canvas.entries()) {
      const other = gpu[i];
      const key = row.file.slice(7, -4);
      assert.match(key, /^[a-z0-9]+-[0-9]+$/);
      assert.equal(row.time, other.time);
      assert.equal(row.result, other.result);
      assert.equal(row.file.replace(/^canvas-/, 'auto-'), other.file);
      const paths = [
        resolve(reference, row.file),
        resolve(reference, other.file),
        id === 'standard'
          ? resolve(standard, key, 'main.png')
          : resolve(native, id + '-' + key + '-vulkan-skin-main.png'),
      ];
      const [webStats, nativeStats] = await page.evaluate(async (sources) => {
        const frames = [];
        const w = 960,
          h = 540;
        for (const [index, src] of sources.entries()) {
          const image = new Image();
          image.src = 'data:image/png;base64,' + src;
          await image.decode();
          const surface = document.createElement('canvas');
          surface.width = w;
          surface.height = h;
          const ctx = surface.getContext('2d');
          if (index === 2) {
            if (image.width !== 1150 || image.height !== 733)
              throw Error('Check Slint playfield bounds');
            ctx.drawImage(image, 14, 43, 1122, 631, 0, 0, w, h);
          } else {
            if (Math.abs(image.width / image.height - 16 / 9) > 0.01)
              throw Error('Check WebView playfield bounds');
            // The standalone WebView exports lighting over transparency.
            // The native window already includes the fallback background.
            ctx.save();
            ctx.scale(w * 0.5, h * 1.2);
            const shade = ctx.createRadialGradient(1, 1, 0, 1, 1, Math.SQRT2 * 0.76);
            shade.addColorStop(0, '#2b1931');
            shade.addColorStop(1, '#090d1f');
            ctx.fillStyle = shade;
            ctx.fillRect(0, 0, 2, 1);
            ctx.restore();
            ctx.drawImage(image, 0, 0, w, h);
          }
          frames.push(ctx.getImageData(0, 0, w, h).data);
        }
        return frames.slice(1).map((frame) => {
          const diff = new Uint32Array(256);
          let sum = 0,
            changed = 0,
            large = 0,
            active = 0,
            activeLarge = 0;
          const ref = frames[0];
          for (let k = 0; k < ref.length; k += 4) {
            const r = Math.abs(ref[k] - frame[k]),
              g = Math.abs(ref[k + 1] - frame[k + 1]),
              b = Math.abs(ref[k + 2] - frame[k + 2]);
            const peak = Math.max(r, g, b);
            const content =
              Math.max(ref[k], ref[k + 1], ref[k + 2], frame[k], frame[k + 1], frame[k + 2]) > 64;
            diff[peak]++;
            sum += r + g + b;
            changed += peak > 8;
            large += peak > 32;
            active += content;
            activeLarge += content && peak > 32;
          }
          let count = 0,
            p99 = 0;
          for (let k = 0; k < 256; k++) {
            count += diff[k];
            if (count >= w * h * 0.99) {
              p99 = k;
              break;
            }
          }
          return {
            mae: +(sum / (w * h * 3)).toFixed(3),
            p99,
            above8: changed,
            above32: large,
            active,
            activeAbove32: activeLarge,
          };
        });
      }, paths.map(png));
      rows.push({ id, key, ms: row.time, grade: row.result, web: webStats, native: nativeStats });
    }
    const group = rows.filter((r) => r.id === id);
    for (const side of ['web', 'native']) {
      const sum = (k) => group.reduce((s, r) => s + r[side][k], 0);
      console.log(
        id,
        side,
        group.length,
        'frames, mean absolute RGB error',
        (sum('mae') / group.length).toFixed(3),
        'of 255, active >32',
        ((100 * sum('activeAbove32')) / Math.max(sum('active'), 1)).toFixed(2) + '%',
      );
    }
  }
  writeFileSync(destination, JSON.stringify(rows, null, 2), { flag: 'wx' });
} finally {
  await browser.close();
}
