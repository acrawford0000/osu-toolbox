import { expect, test } from '@playwright/test';
import type { Skin } from '../modules/replay-viewer/src/model';
import { SongScene } from '../modules/skin-studio/src/song';

type Draw = { asset: HTMLImageElement; opacity: number; width: number; height: number };

function target(width = 1280, height = 720) {
  const frames: Draw[] = [];
  const labels: string[] = [];
  const alpha: number[] = [];
  const target = {
    canvas: { width, height },
    globalAlpha: 1,
    save() {
      alpha.push(target.globalAlpha);
    },
    restore() {
      target.globalAlpha = alpha.pop() ?? 1;
    },
    createLinearGradient: () => ({ addColorStop() {} }),
    drawImage(asset: HTMLImageElement, _x: number, _y: number, width: number, height: number) {
      frames.push({ asset, width, height, opacity: target.globalAlpha });
    },
    fillText(label: string) {
      labels.push(label);
    },
  };
  const ctx = new Proxy(target, {
    get(source, key, receiver) {
      return Reflect.has(source, key) ? Reflect.get(source, key, receiver) : () => {};
    },
  }) as unknown as CanvasRenderingContext2D;
  return { ctx, frames, labels };
}

const image = (width = 64, height = 64) =>
  ({ naturalWidth: width, naturalHeight: height }) as HTMLImageElement;
const modsButton = image(180, 60);
const modArt = (items: string[]): Skin =>
  ({
    name: 'Test stable skin',
    colors: ['#ffd199'],
    sounds: {},
    flat: false,
    images: {
      'selection-mods': modsButton,
      ...Object.fromEntries(items.map((key, i) => ['selection-mod-' + key, image(128, 64 + i)])),
    },
  }) satisfies Skin;

test('stable mode rosters keep special options in the right rulesets and expose each supplied icon', () => {
  const scene = new SongScene();
  const common = [
    'nofail',
    'easy',
    'halftime',
    'hidden',
    'hardrock',
    'doubletime',
    'nightcore',
    'flashlight',
    'autoplay',
    'cinema',
    'perfect',
    'suddendeath',
    'scorev2',
  ];
  const standard = [...common, 'relax', 'relax2', 'spunout', 'target', 'touchdevice'];
  const mania = [
    ...common,
    'fadein',
    'random',
    'mirror',
    'keycoop',
    ...Array.from({ length: 9 }, (_, i) => 'key' + (i + 1)),
  ];
  for (const [mode, keys] of [
    standard,
    [...common, 'relax'],
    [...common, 'relax'],
    mania,
  ].entries()) {
    scene.showMods(mode);
    expect(
      scene
        .availableMods()
        .map((item) => item.key)
        .sort(),
    ).toEqual(keys.sort());
    const skin = modArt(keys);
    const { ctx, frames } = target();
    scene.draw(ctx, skin, mode, 150);
    for (const key of keys) {
      const asset = skin.images['selection-mod-' + key]!;
      if (['touchdevice', 'target'].includes(key)) {
        expect(frames.some((draw) => draw.asset === asset)).toBe(false);
        continue;
      }
      if (!frames.some((draw) => draw.asset === asset)) {
        // Variant icons replace their base icon when cycled.
        scene.toggleMod(key);
        scene.draw(ctx, skin, mode, 150);
      }
      const frame = frames.find((draw) => draw.asset === asset);
      expect(frame?.opacity).toBeCloseTo(1);
      expect(frame!.width / frame!.height).toBeCloseTo(asset.naturalWidth / asset.naturalHeight);
    }
  }
  scene.showMods(0);
  expect(scene.availableMods().find((mod) => mod.key === 'touchdevice')?.previewOnly).toBe(true);
  expect(scene.toggleMod('touchdevice')).toBeUndefined();
  expect(scene.toggleMod('freemodallowed')).toBeUndefined();
});

test('the stable drawer opens through Mods, uses skinned active and inactive choices, and resets or returns', () => {
  const scene = new SongScene();
  const skin = modArt(['easy', 'hardrock', 'nightcore', 'doubletime']);
  expect(scene.click(0.26, 0.93, 50)).toBe('select-expand');
  expect(scene.phase(50)).toBe('mods');
  expect(scene.click(0.281, 0.287, 51)).toBe('check-on');
  const easy = target();
  scene.draw(easy.ctx, skin, 0, 51);
  expect(easy.frames.find((f) => f.asset === skin.images['selection-mod-easy'])?.opacity).toBe(1);
  expect(
    easy.frames.find((f) => f.asset === skin.images['selection-mod-hardrock'])?.opacity,
  ).toBeCloseTo(1);

  expect(scene.click(0.281, 0.412, 52)).toBe('check-on');
  expect([...scene.selectedMods]).toEqual(['hardrock']);
  expect(scene.toggleMod('doubletime')).toBe('check-on');
  expect(scene.toggleMod('nightcore')).toBe('check-on');
  expect([...scene.selectedMods]).toEqual(['hardrock', 'nightcore']);
  expect(scene.toggleMod('halftime')).toBe('check-on');
  expect([...scene.selectedMods]).toEqual(['hardrock', 'halftime']);
  expect(scene.click(0.5, 0.704, 54)).toBe('check-off');
  expect(scene.phase(54)).toBe('mods');
  expect(scene.selectedMods.size).toBe(0);
  expect(scene.click(0.5, 0.808, 56)).toBe('menuback');
  expect(scene.phase(56)).toBe('songs');
  expect(scene.showMods(0)).toBe('select-expand');
  expect(scene.showMods(0)).toBeUndefined();
  expect(scene.mods()).toBe('menuback');
});

test('mode changes keep incompatible choices separate and trim narrow artwork without stretching', () => {
  const scene = new SongScene();
  scene.showMods(3);
  scene.toggleMod('hidden');
  scene.toggleMod('fadein');
  scene.toggleMod('key7');
  scene.toggleMod('keycoop');
  expect([...scene.selectedMods]).toEqual(['fadein', 'key7', 'keycoop']);
  scene.showMods(0);
  expect(scene.selectedMods.size).toBe(0);
  expect(scene.toggleMod('keycoop')).toBeUndefined();
  scene.toggleMod('relax');
  scene.showMods(3);
  expect([...scene.selectedMods]).toEqual(['fadein', 'key7', 'keycoop']);
  const narrow = target(510, 900);
  const skin = modArt(['keycoop']);
  scene.draw(narrow.ctx, skin, 3, 100);
  const solo = narrow.frames.find((frame) => frame.asset === skin.images['selection-mod-keycoop']);
  expect(solo?.opacity).toBe(1);
  expect(solo!.width / solo!.height).toBeCloseTo(2);
});

test('lazer never renders or opens stable mod controls, even in a shared comparison', () => {
  const scene = new SongScene();
  expect(scene.showMods(3, true)).toBeUndefined();
  expect(scene.availableMods(true)).toEqual([]);
  expect(scene.click(0.26, 0.93, 80, true)).toBeUndefined();
  expect(scene.phase(80, true)).toBe('songs');

  scene.showMods(0);
  const skin = modArt(['hardrock']);
  const { ctx, frames, labels } = target();
  scene.draw(ctx, skin, 0, 80, true);
  expect(frames).toHaveLength(0);
  expect(labels).not.toContain('Game modifiers');
  expect(labels).toContain('Mods');
  expect(scene.phase(80, true)).toBe('songs');
  expect(scene.toggleMod('hardrock', true)).toBeUndefined();
  expect(scene.phase(80)).toBe('mods');
  scene.toggleMod('hardrock');
  const stable = target();
  scene.draw(stable.ctx, skin, 0, 80);
  expect(
    stable.frames.some((rendered) => rendered.asset === skin.images['selection-mod-hardrock']),
  ).toBe(true);
});
