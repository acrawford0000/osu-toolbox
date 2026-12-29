// Compare the decoded RGBA channels of real committed grid snapshots after timing.
import { chromium } from '@playwright/test';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
const [left, right, out] = process.argv.slice(2);
const live = (dir) => JSON.parse(readFileSync(join(dir, 'live.json'), 'utf8'));
const first = live(left),
  second = live(right);
const browser = await chromium.launch({ args: ['--disable-gpu'] });
try {
  const page = await browser.newPage();
  const rows = [];
  for (const [i, frame] of first.entries()) {
    if (frame.time !== second[i].time || frame.beam || !second[i].beam)
      throw Error('Not a paired renderer capture');
    if (!!frame.main !== !!second[i].main) throw Error('Unmatched main capture');
    for (const j of frame.main ? [0, 1, 2, 3, 'main'] : [0, 1, 2, 3]) {
      const file = i + '-' + frame.time + '-' + j + '.png';
      const encoded = [left, right].map((d) => readFileSync(join(d, file)).toString('base64'));
      const metrics = await page.evaluate(async (pair) => {
        const [a, b] = await Promise.all(
          pair.map(async (data) => {
            const img = new Image();
            img.src = 'data:image/png;base64,' + data;
            await img.decode();
            const c = document.createElement('canvas');
            c.width = img.width;
            c.height = img.height;
            const ctx = c.getContext('2d', { willReadFrequently: true });
            ctx.drawImage(img, 0, 0);
            return ctx.getImageData(0, 0, c.width, c.height);
          }),
        );
        if (a.width !== b.width || a.height !== b.height || (a.width !== 960 && a.width !== 1122))
          throw Error('Wrong canvas size');
        let sum = 0,
          changed = 0,
          max = 0,
          over16 = 0,
          premultipliedMax = 0,
          premultipliedOver2 = 0,
          ink = 0,
          hud = 0;
        for (let i = 0; i < a.data.length; i += 4) {
          let peak = 0,
            visible = 0;
          // A one-step coverage difference in a nearly transparent pixel can
          // change unassociated RGB by 255. Also compare in premultiplied space.
          const channel = (image, k) =>
            k === 3 ? image.data[i + 3] : Math.round((image.data[i + k] * image.data[i + 3]) / 255);
          for (let k = 0; k < 4; k++) {
            const d = Math.abs(a.data[i + k] - b.data[i + k]);
            peak = Math.max(peak, d);
            visible = Math.max(visible, Math.abs(channel(a, k) - channel(b, k)));
            sum += d;
          }
          if (visible > 2) premultipliedOver2++;
          premultipliedMax = Math.max(visible, premultipliedMax);
          if (peak) changed++;
          if (peak > 16) over16++;
          max = Math.max(max, peak);
          if (b.data[i + 3]) {
            ink++;
            if (i / 4 / a.width < 0.15 * a.height) hud++;
          }
        }
        return {
          pixels: a.width * a.height,
          changed,
          max,
          over16,
          premultipliedMax,
          premultipliedOver2,
          ink,
          hud,
          mae: sum / a.data.length,
        };
      }, encoded);
      if (
        (j === 'main' && metrics.pixels !== 1122 * 631) ||
        (j !== 'main' && ![960 * 540, 960 * 455].includes(metrics.pixels))
      )
        throw Error('Wrong comparison size');
      if (!metrics.ink) throw Error('Empty candidate');
      rows.push({ time: frame.time, tile: j, ...metrics });
    }
  }
  writeFileSync(out, JSON.stringify(rows, null, 2) + '\n');
  console.log(
    'Compared',
    rows.length,
    'targets. Max channel',
    Math.max(...rows.map((r) => r.max)),
    'average MAE',
    rows.reduce((s, r) => s + r.mae, 0) / rows.length,
    'changed pixels',
    rows.reduce((s, r) => s + r.changed, 0),
    'over 16',
    rows.reduce((s, r) => s + r.over16, 0),
    'premultiplied max',
    Math.max(...rows.map((r) => r.premultipliedMax)),
    'over 2',
    rows.reduce((s, r) => s + r.premultipliedOver2, 0),
  );
} finally {
  await browser.close();
}
