// Rebuild the small, data-only catalog. No network or asset execution.
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { deepStrictEqual, ok } from 'node:assert/strict';
import { join } from 'node:path';
const root = import.meta.dirname;
const ids = new Set(['orbit', 'needle', 'delta', 'split', 'ribbon', 'mono']);
const items = [];
for (const kind of ['tosu', 'jkps']) {
  for (const dir of readdirSync(join(root, kind), { withFileTypes: true }).sort((a, b) =>
    a.name.localeCompare(b.name, 'en'),
  )) {
    if (!dir.isDirectory()) continue;
    const row = JSON.parse(readFileSync(join(root, kind, dir.name, 'design.json'), 'utf8'));
    const { id, name, style, color, text } = row;
    deepStrictEqual(row, { id, name, style, color, text });
    ok(
      id === dir.name &&
        /^[a-z][a-z0-9-]{0,23}$/.test(id) &&
        !id.startsWith('custom-') &&
        !ids.has(id),
      dir.name,
    );
    ok(
      typeof name === 'string' &&
        name.trim() &&
        Buffer.byteLength(name) <= 48 &&
        /^[\p{L}\p{N} ._-]+$/u.test(name),
      id,
    );
    ok((kind === 'jkps' ? ['jkps'] : ['classic', 'sakura', 'triangles']).includes(style), id);
    for (const tint of [color, text])
      ok(typeof tint === 'string' && /^#[\da-f]{6}$/i.test(tint), id);
    ids.add(id);
    items.push(row);
  }
}
ok(items.length > 0 && items.length <= 128);
const index = join(root, 'index.json');
const data = { version: 1, items };
if (process.argv.includes('--check')) {
  const saved = JSON.parse(readFileSync(index, 'utf8'));
  saved.items.sort((a, b) => a.id.localeCompare(b.id, 'en'));
  items.sort((a, b) => a.id.localeCompare(b.id, 'en'));
  deepStrictEqual(saved, data);
} else writeFileSync(index, JSON.stringify(data, null, 2) + '\n');
console.log('Checked', items.length, 'counter and theme files.');
