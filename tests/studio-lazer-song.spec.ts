import { expect, test } from '@playwright/test';
import { drawLazerSong, hitLazerSong } from '../modules/skin-studio/src/lazer-song';
import { SongScene } from '../modules/skin-studio/src/song';
import { examples } from '../modules/skin-studio/src/song-data';
import type { Skin } from '../modules/replay-viewer/src/model';

const skin: Skin = {
  name: 'Synthetic menu',
  colors: ['#123456'],
  flat: false,
  images: { 'songselect-top': { naturalWidth: 720, naturalHeight: 80 } as HTMLImageElement },
  sounds: {},
};

function canvas() {
  const text: string[] = [];
  const images: unknown[] = [];
  let depth = 0;
  const source = {
    canvas: { width: 1280, height: 720 },
    createLinearGradient: () => ({ addColorStop() {} }),
    fillText: (value: string) => text.push(value),
    drawImage: (value: unknown) => images.push(value),
    save: () => depth++,
    restore: () => depth--,
  };
  const ctx = new Proxy(source, {
    get(target, key, receiver) {
      return Reflect.get(target, key, receiver) ?? (() => {});
    },
  }) as unknown as CanvasRenderingContext2D;
  return { ctx, text, images, depth: () => depth };
}

test('lazer carousel moves its neighbors and keeps covered rows out of hit testing', () => {
  const hit = (x: number, y: number, i = 0) => hitLazerSong(x / 1920, y / 1080, i);
  expect(hit(1400, 388)).toBe(examples.length - 2);
  expect(hit(1400, 480)).toBe(examples.length - 1);
  expect(hit(1400, 717)).toBe(1);
  expect(hit(1400, 717, examples.length - 1)).toBe(0);
  expect(hit(1400, 832, 1)).toBe(3);
  expect(hit(1300, 546)).toBe('open');
  expect(hit(1300, 612)).toBe('open');
  expect(hit(1811, 943)).toBe('open');
  expect(hitLazerSong(1796 / 1920, 880 / 1080, 0, 4 / 3)).toBe(3);
  expect(hitLazerSong(1660 / 1920, 1019 / 1080, 0, 21 / 9)).toBeUndefined();
  expect(hit(200, 1020)).toBe('back');
  expect(hit(680, 1020)).toBe(1);
  expect(hit(1400, 215)).toBeUndefined();
  expect(hit(1400, 1010)).toBeUndefined();
  expect(hit(519, 1020)).toBeUndefined();
  expect(hit(990, 620)).toBeUndefined();
});

test('lazer draws its own menu and loading scene beneath the editable skin', () => {
  const { ctx, text, images, depth } = canvas();
  for (const [i, song] of examples.entries()) {
    text.length = 0;
    drawLazerSong(ctx, skin, 123, i % 4, i, false);
    expect(text).toContain(song.title);
    expect(text).toContain('Ranking');
    expect(text).toContain('Star Rating');
    expect(text).toContain(['Circles', 'Hits', 'Fruits', 'Notes'][i % 4]);
    expect(text).toContain(['Circle Size', 'Scroll Speed', 'Juice Streams', 'Key Count'][i % 4]);
    if (i % 4 === 2) expect(text).not.toContain('Accuracy');
    expect(depth()).toBe(0);
  }
  text.length = 0;
  drawLazerSong(ctx, skin, 375, 0, 1, true);
  expect(text).toContain(examples[1]!.title);
  expect(text).toContain('Audio settings');
  expect(text).not.toContain('Ranking');
  expect(images).toEqual([]);
  expect(depth()).toBe(0);
});

test('the shared song scene routes lazer input without entering the legacy drawer', () => {
  const scene = new SongScene();
  const { ctx, text } = canvas();
  scene.draw(ctx, skin, 2, 0, true);
  expect(scene.click(0.74, 0.67, 10, true)).toBe('select-difficulty');
  expect(scene.sampleTitle).toBe(examples[1]!.title);
  expect(scene.phase(10, true)).toBe('songs');
  expect(scene.click(0.266, 0.94, 20, true)).toBeUndefined();
  expect(scene.phase(20, true)).toBe('songs');
  expect(scene.click(0.735, 0.6, 30, true)).toBe('select-expand');
  text.length = 0;
  scene.draw(ctx, skin, 2, 40, true);
  expect(text).toContain('Input settings');
  expect(text).not.toContain('Show HUD');
  expect(scene.click(0.1, 0.94, 50, true)).toBe('menuback');
  expect(scene.phase(50, true)).toBe('songs');
});

test('lazer reuses native art between frames but redraws on state or aspect changes', () => {
  const front = canvas();
  const back = canvas();
  Object.assign(front.ctx.canvas, {
    ownerDocument: { createElement: () => back.ctx.canvas },
  });
  Object.assign(back.ctx.canvas, { getContext: () => back.ctx });
  const draw = (mode = 0, index = 0, loading = false) =>
    drawLazerSong(front.ctx, skin, 500, mode, index, loading);
  draw();
  back.text.length = 0;
  draw();
  expect(front.images).toEqual([back.ctx.canvas, back.ctx.canvas]);
  expect(back.text).toEqual([]);
  draw(3);
  expect(back.text).toContain('Notes');
  draw(3, 1);
  expect(back.text).toContain(examples[1]!.diff);
  draw(3, 1, true);
  expect(back.text).toContain('Visual settings');
  front.ctx.canvas.width = 960;
  draw(3, 1, true);
  expect(back.ctx.canvas.width).toBe(960);
  expect(front.depth()).toBe(0);
  expect(back.depth()).toBe(0);
});
