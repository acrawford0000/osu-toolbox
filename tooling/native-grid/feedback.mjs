// Inspect real chart events through the shipped viewer. Keep artwork and
// captures outside the checkout. These readbacks are never timing samples.
import assert from 'node:assert/strict';
import { writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { createHash } from 'node:crypto';

export async function feedback(page, dir, backend, sample) {
  const { mode, groups } = await page.evaluate((sample) => {
    const { map, replay } = window.cells[0].play;
    const { events, heads } = window.TestSkin.analysisFor(map, replay);
    const nearest = (hits) =>
      hits.sort((a, b) => Math.abs(a.time - sample) - Math.abs(b.time - sample))[0];
    const groups = [];
    if (replay.mode === 3) {
      const grades = events.filter((e) => e.counts);
      for (const [grade, name] of [
        [3, '300'],
        [5, 'max'],
      ]) {
        const found = nearest(
          grades.filter(
            (e, i) => e.result === grade && (grades[i + 1]?.time ?? Infinity) - e.time >= 40,
          ),
        );
        if (found) groups.push({ name, hit: found.time, offsets: [-24, 25, 80, 170, 300, 25] });
      }
    } else if (replay.mode === 1 || replay.mode === 0) {
      const found = nearest(
        heads.filter((e, i) => e?.result > 0 && map.objects[i]?.kind === 'circle'),
      );
      if (found)
        groups.push({
          name: 'strike',
          hit: found.time,
          offsets:
            replay.mode === 1
              ? [-32, 20, 140, 300, 600, 815, 20]
              : [-32, 20, 98, 170, 260, 520, 20],
        });
    }
    return { mode: replay.mode, groups };
  }, sample);
  assert.equal(groups.length, mode === 3 ? 2 : 1, 'Expected real replay judgements');
  const rows = [];
  for (const { name, hit, offsets } of groups) {
    const digests = [];
    for (const [i, offset] of offsets.entries()) {
      const time = hit + offset;
      const paint = (flyingNotes) =>
        page.evaluate(
          async ({ time, flyingNotes }) => {
            const { map, replay } = window.cells[0].play;
            const grades = window.TestSkin.analysisFor(map, replay).events;
            const result = grades.findLast((e) => e.counts && e.time <= time)?.result;
            const surface = document.querySelector('canvas[data-renderer]');
            const draw = CanvasRenderingContext2D.prototype.drawImage;
            let lights = 0;
            const sprites = [];
            const names = window.feedbackNames;
            CanvasRenderingContext2D.prototype.drawImage = function (source, ...args) {
              if (this.canvas === surface) {
                if (this.globalCompositeOperation === 'lighter' && this.globalAlpha > 0) lights++;
                const key = source instanceof HTMLImageElement ? names.get(source.src) : null;
                if (key) sprites.push(key);
              }
              return draw.call(this, source, ...args);
            };
            try {
              const done = new Promise((resolve, reject) => {
                const timeout = setTimeout(() => reject(Error('No preview paint')), 4500);
                const clear = CanvasRenderingContext2D.prototype.clearRect;
                CanvasRenderingContext2D.prototype.clearRect = function (...args) {
                  if (this.canvas === surface) {
                    CanvasRenderingContext2D.prototype.clearRect = clear;
                    clearTimeout(timeout);
                    requestAnimationFrame(() => requestAnimationFrame(resolve));
                  }
                  return clear.call(this, ...args);
                };
              });
              window.channel.postMessage({ ...window.lastTick, time, flyingNotes });
              await done;
              return {
                image: surface.toDataURL().split(',')[1],
                lights,
                sprites: [...new Set(sprites)].filter((id) =>
                  /hit|judg|perfect|great|marvel|300/i.test(id),
                ),
                result,
              };
            } finally {
              CanvasRenderingContext2D.prototype.drawImage = draw;
            }
          },
          { time, flyingNotes },
        );
      const { image, lights, sprites, result } = await paint(true);
      if (mode === 1 && offset === 140) {
        const off = await paint(false);
        assert.notEqual(off.image, image, 'Flying notes did not update while paused');
        assert.equal(off.result, result);
        assert.equal(off.lights, lights);
        assert.equal(
          (await paint(true)).image,
          image,
          'Flying notes did not restore the same frame',
        );
        writeFileSync(resolve(dir, backend + '-grounded.png'), Buffer.from(off.image, 'base64'));
      }
      const data = Buffer.from(image, 'base64');
      const digest = createHash('sha256').update(data).digest('hex');
      digests.push(digest);
      const file = backend + '-' + name + '-' + i + '.png';
      writeFileSync(resolve(dir, file), data);
      rows.push({ file, hit, time, offset, result, lights, sprites, digest });
      if (mode === 3 && i === 1) {
        assert.equal(result, name === '300' ? 3 : 5);
        if (process.argv.includes('--stepmania')) {
          assert.ok(
            sprites.includes(name === '300' ? 'perfect' : 'marvelous'),
            'Wrong Stepmania judgement sprite',
          );
          assert.ok(lights > 0, 'No additive lighting at judgement');
        }
      }
    }
    assert.ok(new Set(digests).size >= 4, 'Expected animated frames');
    if (mode === 3) assert.equal(digests[1], digests.at(-1), 'Mania return-seek drift');
    console.log({ backend, mode, name, hit, restored: digests[1] === digests.at(-1) });
  }
  writeFileSync(resolve(dir, 'feedback-' + backend + '.json'), JSON.stringify(rows, null, 2));
  if (mode === 3)
    assert.ok(
      rows.some((r) => r.lights > 0),
      'No additive hit lighting',
    );
}
