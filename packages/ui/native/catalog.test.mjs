import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import test from 'node:test';

const repo = resolve(import.meta.dirname, '../../..');
const command = 'packages/ui/native/catalog.mjs';

function run(cwd, ...args) {
  const result = spawnSync(process.execPath, [command, ...args], { cwd, encoding: 'utf8' });
  if (result.error) throw result.error;
  return result;
}

test('lookup gives a direct import, source line and offline example', () => {
  const { status, stdout, stderr } = run(
    repo,
    'pager',
    '--from',
    'modules/medal-browser/native/view.slint',
    '--json',
  );
  assert.equal(status, 0, stderr);
  const items = JSON.parse(stdout);
  assert.equal(items.length, 1);
  assert.equal(items[0].import, 'import { Pager } from "../../../packages/ui/native/pager.slint";');
  assert.ok(items[0].line > 0);
  assert.ok(items[0].consumers.includes('packages/ui/native/results-gallery.slint'));
});

test('search distinguishes public controls and example windows', () => {
  const { status, stdout, stderr } = run(repo, '--json');
  assert.equal(status, 0, stderr);
  const entries = JSON.parse(stdout);
  assert.ok(entries.some((x) => x.name === 'PickerGallery' && x.kind === 'gallery' && !x.import));
  assert.ok(
    entries
      .find((x) => x.name === 'Palette')
      .consumers.includes('packages/ui/native/gallery.slint'),
  );
  assert.equal(run(repo, 'no-such-native-control').status, 1);
});

test('stale guide, missing import and gallery use fail without touching the checkout', (t) => {
  const root = mkdtempSync(join(tmpdir(), 'slint-catalog-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const native = join(root, 'packages/ui/native');
  mkdirSync(native, { recursive: true });
  copyFileSync(join(repo, command), join(root, command));
  writeFileSync(
    join(native, 'demo.slint'),
    'export component Demo inherits Window {}\nexport component NewControl inherits Rectangle {}',
  );
  writeFileSync(join(native, 'README.md'), '- [Demo Missing](demo.slint) — Example\n');
  mkdirSync(join(root, 'apps/native'), { recursive: true });
  writeFileSync(
    join(root, 'apps/native/window.slint'),
    'import { Demo, Missing as Old } from "../../packages/ui/native/demo.slint";',
  );
  const { status, stderr } = run(root, '--json');
  assert.equal(status, 1);
  for (const message of [
    'Stale catalog entry Missing',
    'Document NewControl',
    'Add a gallery example or consumer for NewControl',
    'imports missing Missing',
    'imports the Demo example window',
  ])
    assert.ok(stderr.includes(message), stderr);
});
