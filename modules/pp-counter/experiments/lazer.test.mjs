import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readLazer } from '../../replay-viewer/src/skin-layout.ts';
import { study, candidates } from '../src/lazer.mjs';

for (const id of candidates) {
  test(id + ' resolves in the existing Toolbox lazer reader for all modes', () => {
    const { fragment, losses } = study(id);
    const warnings = new Set();
    const roundTrip = JSON.parse(JSON.stringify(fragment));
    const result = readLazer({ InstantiationInfo: 'ArgonSkin' }, roundTrip, null, warnings);
    assert.equal(warnings.size, 0);
    assert.equal(result.hud.length, 4);
    for (const mode of result.hud) {
      const count = (name) => mode.filter((item) => item.name === name).length;
      assert.equal(count('ArgonPerformancePointsCounter'), 1);
      if (id === 'mono') continue; // Unspecified mode scopes can inherit the base combo.
      assert.equal(count('ArgonAccuracyCounter'), 1);
      assert.equal(count('ArgonComboCounter'), 1);
      assert.equal(count('BoxElement'), id === 'needle' ? 4 : 2);
    }
    assert(!fragment.DrawableInfo.global.some((d) => d.Type.includes('ComboCounter')));
    if (id === 'orbit') assert(losses.some((x) => x.includes('arc')));
  });
}
test('offsets move the whole group without changing sibling modes or introducing scripts', () => {
  const a = study('needle', 0, 0).fragment.DrawableInfo;
  const b = study('needle', 130, 65).fragment.DrawableInfo;
  for (const scope of Object.keys(a)) {
    for (const [i, d] of a[scope].entries()) {
      const pos = b[scope][i].Position;
      assert.deepEqual(pos, { X: d.Position.X + 130, Y: d.Position.Y + 65 });
      assert.match(d.Type, /^osu\.Game\.[A-Za-z.]+, osu\.Game$/);
    }
  }
  b.osu[0].Position.X = 0;
  assert.equal(b.mania[0].Position.X, 432);
  assert.throws(() => study('https://example.invalid/'), RangeError);
  assert.throws(() => study('needle', NaN, 0), RangeError);
});
