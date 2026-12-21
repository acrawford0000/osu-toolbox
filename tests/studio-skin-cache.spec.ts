import { expect, test } from '@playwright/test';
import { build } from 'vite';

type Parser = typeof import('../modules/replay-viewer/src/skin.ts');

test.beforeEach(async ({ page }) => {
  const buildOutput = await build({
    configFile: false,
    logLevel: 'error',
    build: {
      write: false,
      lib: {
        entry: 'modules/replay-viewer/src/skin.ts',
        name: 'CachedSkin',
        formats: ['iife'],
      },
    },
  });
  const output = Array.isArray(buildOutput) ? buildOutput[0] : buildOutput;
  if (!output || !('output' in output)) throw Error('Expected a browser bundle');
  await page.addScriptTag({ content: output.output[0].code });
});

test('layout changes reuse exactly the decoded files while refreshing changed variants', async ({
  page,
}) => {
  const response = await page.evaluate(async () => {
    const { parseSkin, skinImage, animated } = Reflect.get(window, 'CachedSkin') as Parser;
    const image = (size: number, color: string) => {
      const canvas = document.createElement('canvas');
      canvas.width = canvas.height = size;
      const ctx = canvas.getContext('2d')!;
      ctx.fillStyle = color;
      ctx.fillRect(0, 0, size, size);
      return canvas.toDataURL().split(',')[1]!;
    };
    const audio = new AudioContext({ sampleRate: 16000 });
    const another = new AudioContext({ sampleRate: 22050 });
    try {
      const png = image(10, '#123456');
      const wave = new Uint8Array(46);
      const view = new DataView(wave.buffer);
      for (const [offset, label] of [
        [0, 'RIFF'],
        [8, 'WAVEfmt '],
        [36, 'data'],
      ] as const)
        wave.set(new TextEncoder().encode(label), offset);
      view.setUint32(4, 38, true);
      view.setUint32(16, 16, true);
      view.setUint16(20, 1, true);
      view.setUint16(22, 1, true);
      view.setUint32(24, 16000, true);
      view.setUint32(28, 32000, true);
      view.setUint16(32, 2, true);
      view.setUint16(34, 16, true);
      view.setUint32(40, 2, true);
      view.setInt16(44, 1234, true);
      const files = {
        'skin.ini': btoa('Name: Studio'),
        'Assets/Sea Mist.V1.png': png,
        'Assets/Sea Mist.V1@2x.png': image(20, '#234567'),
        'pulse-0.png': png,
        'pulse-1.png': image(10, '#654321'),
        'normal-hitnormal.wav': btoa(String.fromCharCode(...wave)),
      };
      const preview = await parseSkin(files, audio);
      const layout = { ...files, 'skin.ini': btoa('Name: Layout changed') };
      const updated = await parseSkin(layout, audio, { files, skin: preview });
      const art = skinImage(updated, 'Assets\\Sea Mist.V1.png')!;
      const animation = animated(updated, 'pulse', 700, true);
      const editArt = { ...layout, 'Assets/Sea Mist.V1@2x.png': image(24, '#998877') };
      const edited = await parseSkin(editArt, audio, { files: layout, skin: updated });
      const fallbackFiles = { ...editArt, 'Assets/Sea Mist.V1@2x.png': 'broken' };
      const fallback = await parseSkin(fallbackFiles, audio, { files: editArt, skin: edited });
      const differentAudio = await parseSkin(layout, another, { files, skin: preview });
      return {
        name: updated.name,
        artReused: art.image === skinImage(preview, 'Assets/Sea Mist.V1.png')?.image,
        dimensions: [art.width, art.height],
        animationReused: animation === animated(preview, 'pulse', 700, true),
        soundReused: updated.sounds['normal-hitnormal'] === preview.sounds['normal-hitnormal'],
        changedArt: skinImage(edited, 'Assets/Sea Mist.V1.png')?.width,
        fallbackArt: skinImage(fallback, 'Assets/Sea Mist.V1.png')?.width,
        fallbackWarning: fallback.warnings?.some((warning) =>
          warning.includes('could not be decoded'),
        ),
        differentRate: differentAudio.sounds['normal-hitnormal']?.sampleRate,
      };
    } finally {
      await audio.close();
      await another.close();
    }
  });
  expect(response).toEqual({
    name: 'Layout changed',
    artReused: true,
    dimensions: [10, 10],
    animationReused: true,
    soundReused: true,
    changedArt: 12,
    fallbackArt: 10,
    fallbackWarning: true,
    differentRate: 22050,
  });
});

test('cached images still count against the decoded pixel budget', async ({ page }) => {
  const result = await page.evaluate(async () => {
    const { parseSkin } = Reflect.get(window, 'CachedSkin') as Parser;
    for (const dimension of ['naturalWidth', 'naturalHeight']) {
      Object.defineProperty(HTMLImageElement.prototype, dimension, {
        configurable: true,
        get: () => 4000,
      });
    }
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 1;
    const png = canvas.toDataURL().split(',')[1]!;
    const audio = new AudioContext();
    try {
      const files = { 'cached.png': png };
      const previous = await parseSkin(files, audio);
      const updated = await parseSkin({ 'first.png': png, 'second.png': png, ...files }, audio, {
        files,
        skin: previous,
      });
      return { images: Object.keys(updated.images), warnings: updated.warnings };
    } finally {
      await audio.close();
    }
  });
  expect(result.images).toEqual(['first', 'second']);
  expect(result.warnings).toContain('Some images exceeded the decoded pixel budget.');
});
