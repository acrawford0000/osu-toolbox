import { expect, test } from '@playwright/test';
import type { Skin } from '../modules/replay-viewer/src/model';
import { drawStableMods, hitMod, modShortcut } from '../modules/skin-studio/src/stable-mods';

const none = new Set<string>();
const aspect = 16 / 9;

test('stable slot clicks and hotkeys cycle the same variants, then toggle off the last one', () => {
  for (const [mode, key, x, y, variants] of [
    [0, 'S', 0.359, 0.412, ['suddendeath', 'perfect']],
    [1, 'D', 0.436, 0.412, ['doubletime', 'nightcore']],
    [2, 'v', 0.359, 0.537, ['autoplay', 'cinema']],
    [3, 'f', 0.513, 0.412, ['fadein', 'hidden']],
    [
      3,
      'z',
      0.281,
      0.537,
      ['key4', 'key5', 'key6', 'key7', 'key8', 'key9', 'key1', 'key2', 'key3'],
    ],
  ] as const) {
    const active = new Set<string>();
    for (const expected of [...variants, variants.at(-1)]) {
      expect(modShortcut(key, mode, active)).toBe(expected);
      expect(hitMod(x, y, aspect, mode, active)).toBe(expected);
      if (expected && !active.delete(expected)) {
        active.clear();
        active.add(expected);
      }
    }
    expect(active.size).toBe(0);
  }
});

test('stable groups, direct keys and commands stay in scope for each mode', () => {
  for (const mode of [0, 1, 2, 3]) {
    expect(Array.from('qweasdgVB', (key) => modShortcut(key, mode, none))).toEqual([
      'easy',
      'nofail',
      'halftime',
      'hardrock',
      'suddendeath',
      'doubletime',
      'flashlight',
      'autoplay',
      'scorev2',
    ]);
    expect(modShortcut('x', mode, none)).toBe(['relax2', undefined, undefined, 'random'][mode]);
    expect(modShortcut('c', mode, none)).toBe(mode === 0 ? 'spunout' : undefined);
    expect(modShortcut('7', mode, none)).toBe(mode === 3 ? 'key7' : undefined);
    expect(modShortcut('1', mode, none)).toBe('reset');
    expect(modShortcut('2', mode, none)).toBe('close');
    expect(modShortcut('Escape', mode, none)).toBe('close');
    expect(modShortcut('Tab', mode, none)).toBeUndefined();
  }
  expect(hitMod(0.359, 0.537, aspect, 3, none)).toBe('keycoop');
  expect(hitMod(0.436, 0.537, aspect, 3, none)).toBe('mirror');
  expect(hitMod(0.514, 0.537, aspect, 1, none)).toBeUndefined();
  expect(hitMod(0.281, 0.412, aspect, 0, none)).toBe('hardrock');
  expect(hitMod(0.5, 0.704, aspect, 3, none)).toBe('reset');
  expect(hitMod(0.5, 0.808, aspect, 0, none)).toBe('close');
  expect(hitMod(0.5, 0.758, aspect, 0, none)).toBeUndefined();
  expect(hitMod(0.98, 0.81, aspect, 0, none)).toBeUndefined();
  for (const ratio of [4 / 3, 9 / 16]) {
    expect(hitMod(0.375, 0.288, ratio, 3, none)).toBe('easy');
    expect(hitMod(0.891, 0.537, ratio, 3, none)).toBe('scorev2');
  }
});

function render(mode: number, active: string[], hover?: [number, number]) {
  const image = (naturalWidth: number, naturalHeight: number) =>
    ({ naturalWidth, naturalHeight }) as HTMLImageElement;
  const images = {
    'selection-mod-nightcore': image(128, 100),
    'selection-mod-easy': image(64, 50),
    'button-left': image(12, 60),
    'button-middle': image(1, 60),
    'button-right': image(12, 60),
  };
  const skin: Skin = {
    name: 'Sample',
    flat: false,
    images,
    colors: [],
    sounds: {},
    density: { 'selection-mod-nightcore': 2 },
  };
  const labels: string[] = [];
  const frames: { img: HTMLImageElement; width: number; height: number }[] = [];
  const context = new Proxy(
    {
      canvas: { width: 1366, height: 768 },
      drawImage(img: HTMLImageElement, _x: number, _y: number, width: number, height: number) {
        frames.push({ img, width, height });
      },
      fillText(label: string) {
        labels.push(label);
      },
      measureText(label: string) {
        return { width: label.length * 10 };
      },
    },
    {
      get: (target, prop) => Reflect.get(target, prop) ?? (() => {}),
    },
  ) as unknown as CanvasRenderingContext2D;
  drawStableMods(
    context,
    skin,
    mode,
    new Set(active),
    [
      { key: 'easy', short: 'EZ', title: 'Easy' },
      { key: 'nightcore', short: 'NC', title: 'Nightcore' },
      { key: 'doubletime', short: 'DT', title: 'Double Time' },
      { key: 'hardrock', short: 'HR', title: 'Hard Rock' },
    ],
    hover,
  );
  return { labels, frames, images };
}

test('selected art respects density, fallback labels and hover follow the visible variant', () => {
  const { labels, frames, images } = render(0, ['nightcore'], [0.436, 0.412]);
  expect(labels).toContain('HR');
  expect(labels).not.toContain('DT');
  expect(labels).not.toContain('NC');
  expect(labels.some((label) => label.includes('Nightcore (D)'))).toBe(true);
  const [easy, nightcore] = frames;
  expect(easy).toEqual({ img: images['selection-mod-easy'], width: 64, height: 50 });
  expect(nightcore).toEqual({
    img: images['selection-mod-nightcore'],
    width: 64 * 1.2,
    height: 50 * 1.2,
  });
  for (const part of ['button-left', 'button-middle', 'button-right'] as const)
    expect(frames.filter((frame) => frame.img === images[part])).toHaveLength(2);
});

test('multipliers combine before rounding and apply the selected ruleset', () => {
  for (const [mode, mods, score] of [
    [0, [], '1.00'],
    [0, ['easy', 'halftime'], '0.15'],
    [0, ['hardrock', 'nightcore'], '1.19'],
    [0, ['relax2'], '0.00'],
    [1, ['doubletime'], '1.12'],
    [2, ['hardrock'], '1.12'],
    [2, ['doubletime'], '1.06'],
    [3, ['hidden', 'doubletime'], '1.00'],
    [3, ['halftime'], '0.50'],
  ] as const)
    expect(render(mode, [...mods]).labels).toContain('Score Multiplier: ' + score + 'x');
});
