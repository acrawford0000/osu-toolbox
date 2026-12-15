// Adapted from osu! Score Explorer d4c00c2 (GPL-3.0-only). See THIRD_PARTY_NOTICES.md.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { formatTable, textWidth } from '../src/table-copy.ts';
test('copies displayed values in order with aligned numeric columns and a Discord code fence', () => {
  const table = formatTable(
    'Average stars',
    [{ label: 'Period' }, { label: 'Average', right: true }],
    [
      ['2017', '4.20'],
      ['2018', '—'],
    ],
  );
  assert.deepEqual(table.parts, [table.full]);
  assert.ok(table.full?.includes('2017   |    4.20'));
  assert.ok(table.full?.includes('2018   |       —'));
  assert.equal(table.full.startsWith('```\n'), true);
  assert.equal(table.full.endsWith('\n```'), true);
});
test('splits long tables into complete Discord messages with repeated headers and no missing rows', () => {
  const rows = Array.from({ length: 60 }, (_, i) => [`Map ${i}`, `${i}.50`]);
  const table = formatTable('Scores', [{ label: 'Map' }, { label: 'PP', right: true }], rows, 300);
  assert.ok(table.parts.length > 1);
  assert.equal(
    table.parts.every((p) => p.length <= 300 && p.includes('Map    |    PP')),
    true,
  );
  const copied = table.parts.flatMap((p) => p.split('\n').filter((s) => /^Map \d/.test(s)));
  assert.equal(copied?.length, 60);
  assert.ok(copied[0]?.includes('Map 0 '));
  assert.ok(copied.at(-1)?.includes('Map 59'));
});
test('keeps CJK and emoji padding readable and prevents embedded line breaks or code-fence escapes', () => {
  assert.equal(textWidth('曲A'), 3);
  assert.equal(textWidth('🎵'), 2);
  const table = formatTable(
    'Scores',
    [{ label: 'Map', maxWidth: 8 }],
    [['曲曲曲曲曲'], ['hello\n```@everyone']],
  );
  assert.ok(table.full?.includes('曲曲曲…'));
  assert.equal(table.full.match(/```/g)?.length, 2);
  assert.ok(!table.full.includes('\n@everyone'));
});
