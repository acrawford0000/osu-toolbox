// Run node tooling/score-preview.mjs after changing the fictional Score Explorer library.
import assert from 'node:assert/strict';
import { readFile, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { format, resolveConfig } from 'prettier';
import { runnerImport } from 'vite';

const root = fileURLToPath(new URL('../', import.meta.url));
const output = fileURLToPath(
  new URL('../modules/score-explorer/native/preview.json', import.meta.url),
);
// Vite resolves the same artwork glob and TypeScript imports as the browser preview.
const { module: library } = await runnerImport('./modules/score-explorer/src/preview.ts', {
  root,
  configFile: false,
});
const scores = library.preview();
const covers = new Set();
for (const score of scores) {
  const cover = library.illustration(score);
  assert.equal(Boolean(cover), score.hasArtwork, score.id);
  if (cover) covers.add(cover);
}
assert.equal(new Set(scores.map((score) => score.id)).size, scores.length);

if (process.argv.includes('--check')) {
  assert.deepEqual(JSON.parse(await readFile(output, 'utf8')), JSON.parse(JSON.stringify(scores)));
} else {
  const json = await format(JSON.stringify(scores), {
    ...(await resolveConfig(output)),
    filepath: output,
  });
  await writeFile(output, json);
}
console.log(`${scores.length} scores, ${covers.size} covers`);
