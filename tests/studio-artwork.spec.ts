import { expect, test } from '@playwright/test';
import { build } from 'vite';
import {
  animationFps,
  animationGroups,
  animationTiming,
  renameAnimation,
  retimeFrames,
  setAnimationFps,
  staticAnimation,
} from '../modules/skin-studio/src/animation';
import { premultipliedBlend } from '../modules/skin-studio/src/artwork-pixels';
import { hdStats, removeHD } from '../modules/skin-studio/src/optimize';

const b64 = (text: string) => Buffer.from(text).toString('base64');
const read = (data: string) => Buffer.from(data, 'base64').toString();
const data = b64('assets are retained byte-for-byte');

test('animation groups match densities, joined names and nested folders while excluding custom fonts', () => {
  const f = {
    'Menu-Back-0.PNG': data,
    'menu-back-0@2x.png': data,
    'menu-back-1.png': data,
    'menu-back.png': data,
    'sliderb0.png': data,
    'taiko/pippidonidle0.png': data,
    'hit300-0.png': data,
    'hit300-2.png': data,
    'other/fancy-0.png': data,
    'other/fancy-1.png': data,
    'decor/Bounce-0.png': data,
    'decor/Bounce-1.png': data,
    'skin.ini': b64('[General]\r\nName: Test\r\n[Fonts]\r\nHitCirclePrefix: other/fancy'),
  };
  const groups = animationGroups(f);
  expect(groups.map((group) => group.id)).toEqual([
    'decor/bounce',
    'hit300',
    'menu-back',
    'sliderb',
    'taiko/pippidonidle',
  ]);
  const back = groups.find((g) => g.id === 'menu-back')!;
  expect(back.frames).toEqual([
    { index: 0, sd: 'Menu-Back-0.PNG', hd: 'menu-back-0@2x.png' },
    { index: 1, sd: 'menu-back-1.png' },
  ]);
  expect(back.static?.sd).toBe('menu-back.png');
  expect(back.filename(9, 2)).toBe('Menu-Back-9@2x.png');
  expect(animationTiming(back, f)).toEqual({ fps: 2, durationMs: 1000, activeFrames: 2 });
  const configured = setAnimationFps(f, 25);
  expect(animationTiming(back, configured).durationMs).toBe(80);
  expect(animationTiming(back, setAnimationFps(configured, -1)).durationMs).toBe(1000);
  expect(animationFps(configured)).toBe(25);
  expect(read(configured['skin.ini']!)).toContain('AnimationFramerate: 25\r\n');
  expect(
    animationTiming(
      groups.find((g) => g.id === 'hit300')!,
      configured,
    ),
  ).toMatchObject({ fps: 60, activeFrames: 1 });
  expect(
    animationTiming(
      groups.find((g) => g.id === 'sliderb')!,
      configured,
    ).fps,
  ).toBeUndefined();
  expect(
    retimeFrames({ durationMs: 400, fps: 30, interpolation: 'smooth' }, animationTiming(back, f)),
  ).toBe(12);
});

test('static selection and safe rename preserve bytes, update real references and prevent collisions', () => {
  const files = {
    'menu-back.png': b64('poster'),
    'menu-back-0.png': b64('zero'),
    'menu-back-1@2x.png': b64('one-dense'),
    'MainHUDComponents.json': b64(
      '{"Settings": {"sprite_name": "menu-back-0.png","label":"menu-back-0.png"}}',
    ),
    'skin.ini': b64('[Mania]\r\nKeyImage0: menu-back-1@2x  // artwork\r\nName: menu-back-1@2x\r\n'),
    'other.png': data,
  };
  const still = staticAnimation(files, 'menu-back', 1);
  expect(still['menu-back@2x.png']).toBe(b64('one-dense'));
  expect(still['menu-back.png']).toBeUndefined();
  expect(read(still['MainHUDComponents.json']!)).toContain('"sprite_name": "menu-back@2x.png"');
  expect(read(still['skin.ini']!)).toContain(
    'KeyImage0: menu-back@2x  // artwork\r\nName: menu-back-1@2x',
  );
  expect(still['other.png']).toBe(data);
  const renamed = renameAnimation(files, 'menu-back', 'afterglow');
  expect(renamed['afterglow-0.png']).toBe(files['menu-back-0.png']);
  expect(renamed['afterglow-1@2x.png']).toBe(files['menu-back-1@2x.png']);
  expect(renamed['afterglow.png']).toBe(files['menu-back.png']);
  expect(read(renamed['MainHUDComponents.json']!)).toContain(
    '"sprite_name": "afterglow-0.png","label":"menu-back-0.png"',
  );
  expect(() => renameAnimation(files, 'menu-back', 'other')).toThrow(/overwrite other\.png/);
  expect(() => renameAnimation(files, 'menu-back', '../change')).toThrow(/safe animation name/);
});

test('premultiplied interpolation avoids the tint of transparent pixels', () => {
  const a = Uint8ClampedArray.of(250, 0, 0, 0, 255, 0, 0, 255);
  const b = Uint8ClampedArray.of(0, 150, 200, 255, 0, 0, 255, 127);
  expect([...premultipliedBlend(a, b, 0.5)]).toEqual([0, 150, 200, 128, 170, 0, 85, 191]);
});

test('cleaning paired high-density art preserves standalone originals and follows surviving SD', async () => {
  const input = {
    'foo/cursor.PNG': data,
    'foo/cursor@2x.jpg': data,
    'menu-back-0@2x.png': data,
    readme: data,
    'Results.json': b64('{"Settings":{"sprite_name":"foo/cursor@2x.jpg"}}'),
  };
  expect(hdStats(input)).toMatchObject({
    pairs: 1,
    orphaned: 1,
    bytes: 2 * Buffer.from(data, 'base64').length,
  });
  const after = await removeHD(input, { downsample: false });
  expect(after['foo/cursor@2x.jpg']).toBeUndefined();
  expect(after['menu-back-0@2x.png']).toBe(data);
  expect(after['readme']).toBe(data);
  expect(read(after['Results.json']!)).toContain('foo/cursor.PNG');
});

test('browser artwork tools retime, resize, tint, downsample and bake recoverable instant fade', async ({
  page,
}) => {
  for (const name of ['artwork', 'animation', 'optimize', 'artwork-pixels']) {
    const bundle = await build({
      configFile: false,
      logLevel: 'error',
      build: {
        write: false,
        lib: {
          entry: 'modules/skin-studio/src/' + name + '.ts',
          name: 'Studio_' + name.replace('-', '_'),
          formats: ['iife'],
        },
      },
    });
    const source = Array.isArray(bundle) ? bundle[0] : bundle;
    if (!source || !('output' in source)) throw Error('Missing Studio artwork browser fixture.');
    await page.addScriptTag({ content: source.output[0].code });
  }
  const out = await page.evaluate(async () => {
    const { resizeArtwork, tintArtwork, instantFade } = Reflect.get(
      window,
      'Studio_artwork',
    ) as typeof import('../modules/skin-studio/src/artwork');
    const { retimeAnimation } = Reflect.get(
      window,
      'Studio_animation',
    ) as typeof import('../modules/skin-studio/src/animation');
    const { artworkSize, drawing, decodeArtwork, encodePNG } = Reflect.get(
      window,
      'Studio_artwork_pixels',
    ) as typeof import('../modules/skin-studio/src/artwork-pixels');
    const { removeHD } = Reflect.get(
      window,
      'Studio_optimize',
    ) as typeof import('../modules/skin-studio/src/optimize');
    async function sample(w: number, h: number, fill: string) {
      const { canvas, ctx } = drawing(w, h);
      ctx.fillStyle = fill;
      ctx.fillRect(0, 0, w, h);
      return encodePNG(canvas);
    }
    async function pixel(name: string, files: Record<string, string>) {
      const { ctx } = drawing(1, 1);
      const img = await decodeArtwork(name, files[name]!);
      try {
        ctx.drawImage(img, 0, 0);
        return [...ctx.getImageData(0, 0, 1, 1).data];
      } finally {
        img.close();
      }
    }
    const transparent = await sample(2, 2, 'transparent'),
      green = await sample(2, 2, '#008000');
    const white = await sample(8, 8, '#fff');
    const original = {
      'menu-back-0.png': transparent,
      'menu-back-1.png': green,
      'cursor@2x.png': white,
      'hitcircle.png': green,
      'Playfield.json': btoa('{"Settings":{"sprite_name":"cursor@2x.png"}}'),
      'skin.ini': btoa('[General]\r\nName: Fictional\r\nVersion: 1.0\r\n'),
    };
    const resized = await resizeArtwork(original, 'cursor@2x.png', { width: 16, height: 12 });
    const tinted = await tintArtwork(original, 'cursor@2x.png', '#80345a');
    const pruned = await removeHD(original, { downsample: true });
    const smooth = await retimeAnimation(original, 'menu-back', {
      frames: 3,
      interpolation: 'smooth',
    });
    const held = await retimeAnimation(original, 'menu-back', { frames: 3, interpolation: 'hold' });
    const fade = await instantFade(original);
    return {
      resized: artworkSize('cursor@2x.png', resized['cursor@2x.png']!),
      tinted: await pixel('cursor@2x.png', tinted),
      pruned: artworkSize('cursor.png', pruned['cursor.png']!),
      isHDRemoved: !pruned['cursor@2x.png'],
      references: atob(pruned['Playfield.json']!),
      smooth: await pixel('menu-back-1.png', smooth),
      held: held['menu-back-1.png'] === transparent && held['menu-back-2.png'] === green,
      frames: Object.keys(smooth).filter((q) => q.startsWith('menu-back')).length,
      ini: atob(fade['skin.ini']!),
      sprite: await pixel('hitcircle.png', fade),
      originalCap: fade['sliderstartcircle.png'] === green && fade['sliderendcircle.png'] === green,
      glyphs: Object.keys(fade).filter((q) => q.startsWith('studio-instant-')).length,
      restoredBytes: original['hitcircle.png'] === green,
    };
  });
  expect(out.resized).toEqual({ width: 16, height: 12 });
  expect(out.tinted).toEqual([128, 52, 90, 255]);
  expect(out.pruned).toEqual({ width: 4, height: 4 });
  expect(out.isHDRemoved).toBe(true);
  expect(out.references).toContain('"sprite_name":"cursor.png"');
  expect(out.smooth[1]).toBeCloseTo(128, -1);
  expect(out.smooth[3]).toBe(128);
  expect(out.frames).toBe(3);
  expect(out.held).toBe(true);
  expect(out.ini).toContain('Version: 2.7');
  expect(out.ini).toContain('HitCirclePrefix: studio-instant');
  expect(out.originalCap).toBe(true);
  expect(out.glyphs).toBe(10);
  expect(out.sprite[3]).toBe(0);
  expect(out.restoredBytes).toBe(true);
});
