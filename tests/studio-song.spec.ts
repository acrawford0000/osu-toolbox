import { expect, test } from '@playwright/test';
import { SongScene } from '../modules/skin-studio/src/song';
import type { Skin } from '../modules/replay-viewer/src/model';

import { readLegacy } from '../modules/replay-viewer/src/skin-layout';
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
  expect(view.click(0.63, 0.55, 65)).toBe('select-difficulty');
  expect(view.click(0.63, 0.46, 100)).toBe('select-expand');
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
  expect(view.click(0.26, 0.925, 100)).toBe('select-expand');
  expect(view.phase(100)).toBe('mods');
  expect(view.click(0.281, 0.287, 100)).toBe('check-on');
  expect([...view.selectedMods]).toEqual(['easy']);
  expect(view.click(0.281, 0.412, 100)).toBe('check-on');
  expect([...view.selectedMods]).toEqual(['hardrock']);
  expect(view.click(0.281, 0.412, 100)).toBe('check-off');
  expect(view.selectedMods.size).toBe(0);
  expect(view.click(0.5, 0.807, 100)).toBe('menuback');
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
  expect(view.click(0.193, 0.926, 100)).toBe('select-expand');
  expect(view.phase(100)).toBe('mode');
  expect(view.click(0.224, 0.315, 150)).toBe('click-short-confirm');
  view.mods();
  view.draw(ctx, skin, 0, 180);
  expect(calls.some((call) => call.method === 'fillText' && call.args[0] === 'osu!mania')).toBe(
    true,
  );
  expect(calls.some((call) => call.method === 'fillText' && call.args[0] === 'FI')).toBe(true);
  calls.length = 0;
  view.draw(ctx, skin, 1, 180);
  expect(calls.some((call) => call.method === 'fillText' && call.args[0] === 'osu!taiko')).toBe(
    true,
  );
  expect(calls.some((call) => call.method === 'fillText' && call.args[0] === 'FI')).toBe(false);
});

test('stable footer targets the skin grid, draws SD and HD art at matching sizes, and pulses the cookie', () => {
  for (const w of [1024, 1366, 1920]) {
    const view = new SongScene();
    const { ctx, calls } = canvas(w, 768);
    const sd = { naturalWidth: 77, naturalHeight: 90 } as HTMLImageElement;
    const hd = { naturalWidth: 154, naturalHeight: 180 } as HTMLImageElement;
    const selected = {
      ...skin,
      images: { 'selection-mods': sd, 'selection-random': hd },
      density: { 'selection-random': 2 },
    };
    view.draw(ctx, selected, 0, 0);
    const image = (asset: HTMLImageElement) =>
      calls.find((c) => c.method === 'drawImage' && c.args[0] === asset)?.args.slice(1);
    expect(image(sd)).toEqual([expect.closeTo(316, 6), 678, 77, 90]);
    expect(image(hd)).toEqual([expect.closeTo(393, 6), 678, 77, 90]);
    const pulse = () =>
      calls.find((c) => c.method === 'arc' && Math.abs(Number(c.args[0]) - (w - 62)) < 0.1)
        ?.args[2] as number;
    const peak = pulse();
    calls.length = 0;
    view.draw(ctx, selected, 0, 170);
    expect(pulse()).toBeLessThan(peak);
    expect(view.click(0.75, 0.93, 200)).toBeUndefined();
    expect(view.click(353 / w, 0.93, 210)).toBe('select-expand');
    expect(view.phase(210)).toBe('mods');
    view.close();
    expect(view.click((w - 62) / w, 0.942, 220)).toBe('select-expand');
    expect(view.phase(220)).toBe('loading');
  }
});
test('native text colors stay distinct, including mixed case skin.ini keys', () => {
  const parsed = readLegacy(
    '[Colours]\nSongSelectActiveText: 191, 192, 234\nSongSelectinActiveText: 200,200,200',
  );
  expect(parsed.songSelectActiveText).toBe('#bfc0ea');
  expect(parsed.songSelectInactiveText).toBe('#c8c8c8');
});

test('the skin tile includes the thumbnail inset in the shared song list', () => {
  const { ctx, calls } = canvas(1920, 1080);
  const art = { naturalWidth: 1448, naturalHeight: 254 } as HTMLImageElement;
  new SongScene().draw(
    ctx,
    {
      ...skin,
      images: { 'menu-button-background': art },
      density: { 'menu-button-background': 2 },
    },
    0,
    0,
  );
  const active = calls.filter((c) => c.method === 'drawImage' && c.args[0] === art)[3];
  expect(active?.args.slice(1)).toEqual([
    expect.closeTo(0.552 * 1920 - 9 * (1080 / 768), 6),
    expect.closeTo(0.46 * 1080 - (127 / 2) * (1080 / 768), 6),
    724 * (1080 / 768),
    127 * (1080 / 768),
  ]);
});

test('the skin header extends its right edge without stretching its main art', () => {
  const { ctx, calls } = canvas(1600, 768);
  const top = { naturalWidth: 1024, naturalHeight: 120 } as HTMLImageElement;
  new SongScene().draw(ctx, { ...skin, images: { 'songselect-top': top } }, 0, 0);
  expect(calls.filter((c) => c.method === 'drawImage').map((c) => c.args)).toEqual([
    [top, 1023, 0, 1, 120, 1024, 0, 576, 120],
    [top, 0, 0, 1024, 120],
  ]);
});

test('full-height mode art stays behind dynamic song and dropdown text at both densities', () => {
  for (const density of [1, 2]) {
    const { ctx, calls } = canvas(1920, 1080);
    const icon = {
      naturalWidth: 2200 * density,
      naturalHeight: 1450 * density,
    } as HTMLImageElement;
    new SongScene().draw(
      ctx,
      { ...skin, images: { 'mode-osu-small': icon }, density: { 'mode-osu-small': density } },
      0,
      0,
    );
    const layer = calls.findIndex((c) => c.method === 'drawImage' && c.args[0] === icon);
    expect(layer).toBeGreaterThan(-1);
    for (const text of [
      'Paper Skies [Beyond]',
      'No Grouping',
      'By Title',
      'Local Ranking',
      'Type to search!',
    ]) {
      const labels = calls.filter(
        (c) => c.method === 'fillText' && String(c.args[0]).includes(text),
      );
      expect(labels).toHaveLength(text === 'No Grouping' ? 2 : 1);
      for (const label of labels) expect(calls.indexOf(label)).toBeGreaterThan(layer);
    }
  }
});
