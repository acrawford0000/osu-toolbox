import { expect, test } from '@playwright/test';
import { SongScene } from '../modules/skin-studio/src/song';
import type { Skin } from '../modules/replay-viewer/src/model';

const sampleImage = { naturalWidth: 720, naturalHeight: 360 } as HTMLImageElement;
const skin: Skin = {
  name: 'Fictional example',
  colors: ['#ed92be'],
  flat: false,
  images: { 'menu-background': sampleImage, 'selection-mod-hardrock': sampleImage },
  sounds: {},
};
function canvas(width: number, height: number) {
  const calls: { method: string; args: unknown[] }[] = [];
  const source = {
    canvas: { width, height },
    createLinearGradient: () => ({ addColorStop() {} }),
    globalAlpha: 1,
  };
  const ctx = new Proxy(source, {
    get(target, name, receiver) {
      if (Reflect.has(target, name)) return Reflect.get(target, name, receiver);
      return (...args: unknown[]) => {
        calls.push({ method: String(name), args });
      };
    },
  }) as unknown as CanvasRenderingContext2D;
  return { ctx, calls };
}

test('a sample map opens the interactive visual settings for exactly 2.5 seconds', () => {
  const view = new SongScene();
  expect(view.click(0.63, 0.383, 100)).toBe('select-expand');
  expect(view.selectedSong).toBe(1);
  expect(view.phase(100)).toBe('loading');
  expect(view.click(0.23, 0.31, 300)).toBe('check-off');
  expect(view.dimBackground).toBe(false);
  expect(view.click(0.24, 0.36, 500)).toBe('check-off');
  expect(view.showHud).toBe(false);
  expect(view.phase(2599)).toBe('loading');
  expect(view.phase(2600)).toBe('songs');
  view.open(3000);
  expect(view.phase(3001)).toBe('loading');
  expect(view.click(0.97, 0.7, 3001)).toBe('menuback');
  expect(view.phase(3001)).toBe('songs');
});

test('mod buttons cover selection, mutually exclusive choices, and returning to the song list', () => {
  const view = new SongScene();
  expect(view.click(0.76, 0.925, 100)).toBe('select-expand');
  expect(view.phase(100)).toBe('mods');
  expect(view.click(0.26, 0.3, 100)).toBe('check-on');
  expect([...view.selectedMods]).toEqual(['easy']);
  expect(view.click(0.65, 0.3, 100)).toBe('check-on');
  expect([...view.selectedMods]).toEqual(['hardrock']);
  expect(view.click(0.65, 0.3, 100)).toBe('check-off');
  expect(view.selectedMods.size).toBe(0);
  expect(view.click(0.871, 0.183, 100)).toBe('menuback');
  expect(view.phase(100)).toBe('songs');
});

test('the scene draws supplied art without stretching it at narrow or wide aspect ratios', () => {
  const view = new SongScene();
  view.mods();
  for (const [width, height] of [
    [1280, 720],
    [960, 720],
  ]) {
    const { ctx, calls } = canvas(width!, height!);
    view.draw(ctx, skin, 0, 123);
    const images = calls.filter((call) => call.method === 'drawImage');
    expect(images.length).toBe(2);
    for (const { args } of images) {
      const [, x, y, w, h] = args as [unknown, number, number, number, number];
      expect([x, y, w, h].every(Number.isFinite)).toBe(true);
      expect(w / h).toBeCloseTo(2);
    }
  }
});

test('mode menu uses a local preview mode and external mode changes reset its selection', () => {
  const view = new SongScene();
  const { ctx, calls } = canvas(1280, 720);
  expect(view.click(0.61, 0.926, 100)).toBe('select-expand');
  expect(view.phase(100)).toBe('mode');
  expect(view.click(0.62, 0.814, 150)).toBe('click-short-confirm');
  view.mods();
  view.draw(ctx, skin, 0, 180);
  expect(calls.some((call) => call.method === 'fillText' && call.args[0] === 'osu!mania')).toBe(
    true,
  );
  expect(calls.some((call) => call.method === 'fillText' && call.args[0] === 'Fade In')).toBe(true);
  calls.length = 0;
  view.draw(ctx, skin, 1, 180);
  expect(calls.some((call) => call.method === 'fillText' && call.args[0] === 'osu!taiko')).toBe(
    true,
  );
  expect(calls.some((call) => call.method === 'fillText' && call.args[0] === 'Fade In')).toBe(
    false,
  );
});
