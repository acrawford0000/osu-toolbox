import { lstatSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { join, basename } from 'node:path';
import { parseArgs } from 'node:util';
import { capture, capturePlan } from './screenshots.mjs';
import { prepareBuilds } from './browser-builds.mjs';
import { main, workDir } from './work-files.mjs';

export function matrix({ app = 'score-downloader', theme, viewport = '1280x800,800x600', ready }) {
  const plans = [capturePlan({ app, theme, viewport, ready })];
  if (!['toolbox', 'showcase'].includes(app))
    plans.push(capturePlan({ app: 'toolbox', route: '#' + app, theme, viewport, ready }));
  return plans;
}
export function differences(a, b) {
  if (a.length !== b.length || !a.length || a.length % 4) throw Error('Image sizes differ');
  let changed = 0;
  for (let i = 0; i < a.length; i += 4) {
    if (
      Math.max(
        Math.abs(a[i] - b[i]),
        Math.abs(a[i + 1] - b[i + 1]),
        Math.abs(a[i + 2] - b[i + 2]),
        Math.abs(a[i + 3] - b[i + 3]),
      ) > 16
    )
      changed++;
  }
  return (400 * changed) / a.length;
}
async function pixels(page, bytes) {
  return page
    .evaluate(async (data) => {
      const img = new Image();
      img.src = 'data:image/png;base64,' + data;
      await img.decode();
      if (img.width !== innerWidth || img.height !== innerHeight)
        throw Error('Baseline size differs');
      const canvas = document.createElement('canvas');
      canvas.width = img.width;
      canvas.height = img.height;
      const ctx = canvas.getContext('2d');
      ctx.drawImage(img, 0, 0);
      const bytes = ctx.getImageData(0, 0, img.width, img.height).data;
      let packed = '';
      for (let i = 0; i < bytes.length; i += 16384)
        packed += String.fromCharCode(...bytes.subarray(i, i + 16384));
      return btoa(packed);
    }, bytes.toString('base64'))
    .then((data) => Buffer.from(data, 'base64'));
}
async function run() {
  const str = { type: 'string' },
    flag = { type: 'boolean' };
  const { values: o } = parseArgs({
    options: {
      app: str,
      theme: str,
      viewport: str,
      ready: str,
      baseline: str,
      threshold: str,
      plan: flag,
      reuse: flag,
      help: flag,
    },
  });
  if (o.help)
    return console.log(
      'pnpm ui:review --app score-downloader [--theme dark,light] [--viewport 1280x800,800x600] [--baseline folder --threshold 0.5] [--ready selector] [--plan] [--reuse]',
    );
  const plans = matrix(o);
  const threshold = Number(o.threshold ?? 0.5);
  if (!(threshold >= 0 && threshold <= 100) || (o.threshold && !o.baseline))
    throw Error('Supply a baseline and a percentage from 0 to 100');
  if (o.plan) return console.log(JSON.stringify(plans, null, 2));
  if (o.baseline && !lstatSync(o.baseline).isDirectory()) throw Error('Invalid baseline');
  if (
    !prepareBuilds(
      plans.map((plan) => plan.app),
      o.reuse,
    )
  )
    return;
  const output = mkdtempSync(join(workDir('ui-review'), 'review-'));
  const rows = [];
  console.log('Review folder', output);
  for (const plan of plans)
    await capture(plan, async ({ page, image, output: path }) => {
      const name = (o.app ?? 'score-downloader') + '-' + plan.app + '-' + basename(path);
      writeFileSync(join(output, name), image, { flag: 'wx' });
      const issues = await page.evaluate(() => {
        const result = [];
        const root = document.documentElement;
        if (root.scrollWidth > innerWidth + 1)
          result.push('page horizontal overflow ' + (root.scrollWidth - innerWidth) + 'px');
        for (const el of document.querySelectorAll(
          'main,button,input,select,textarea,[role=button]',
        )) {
          const box = el.getBoundingClientRect();
          if (
            !box.width ||
            !box.height ||
            box.bottom < 0 ||
            box.top >= innerHeight ||
            getComputedStyle(el).visibility === 'hidden'
          )
            continue;
          if (box.x < -1 || box.right > innerWidth + 1) {
            if (el.closest('[aria-hidden=true],[inert]')) continue;
            let parent = el.parentElement;
            while (
              parent &&
              parent !== document.body &&
              !['auto', 'scroll'].includes(getComputedStyle(parent).overflowX)
            )
              parent = parent.parentElement;
            if (!parent || parent === document.body)
              result.push(el.tagName + ' outside viewport at ' + Math.round(box.x));
          }
        }
        return result.slice(0, 10);
      });
      let delta;
      if (o.baseline) {
        const old = join(o.baseline, name),
          stat = lstatSync(old, { throwIfNoEntry: false });
        if (!stat?.isFile() || stat.size > 40 << 20) issues.push('Missing or invalid baseline');
        else {
          delta = differences(await pixels(page, image), await pixels(page, readFileSync(old)));
          if (delta > threshold) issues.push('visual change above ' + threshold + '%');
        }
      }
      rows.push({ name, delta, issues });
      console.log(
        name,
        delta === undefined ? '' : delta.toFixed(3) + '%',
        issues.join(', ') || 'OK',
      );
    });
  writeFileSync(join(output, 'review.json'), JSON.stringify(rows, null, 2));
  if (rows.some((r) => r.issues.length)) process.exitCode = 1;
}
if (main(import.meta.url)) await run();
