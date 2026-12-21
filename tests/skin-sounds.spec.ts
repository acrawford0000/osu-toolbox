import { expect, test } from '@playwright/test';
import { build } from 'vite';

test('gameplay skin samples preserve deliberate silence and share decoded fallback clips', async ({
  page,
}) => {
  const packed = await build({
    configFile: false,
    logLevel: 'error',
    build: {
      write: false,
      lib: {
        entry: 'modules/replay-viewer/src/skin.ts',
        name: 'SkinSounds',
        formats: ['iife'],
      },
    },
  });
  const bundle = Array.isArray(packed) ? packed[0] : packed;
  if (!bundle || !('output' in bundle)) throw Error('Expected a browser bundle');
  await page.addScriptTag({ content: bundle.output[0].code });
  const result = await page.evaluate(async () => {
    const { parseSkin } = Reflect.get(
      window,
      'SkinSounds',
    ) as typeof import('../modules/replay-viewer/src/skin.ts');
    const wave = new Uint8Array(46);
    const view = new DataView(wave.buffer);
    wave.set(new TextEncoder().encode('RIFF'));
    view.setUint32(4, 38, true);
    wave.set(new TextEncoder().encode('WAVEfmt '), 8);
    view.setUint32(16, 16, true);
    view.setUint16(20, 1, true);
    view.setUint16(22, 1, true);
    view.setUint32(24, 16000, true);
    view.setUint32(28, 32000, true);
    view.setUint16(32, 2, true);
    view.setUint16(34, 16, true);
    wave.set(new TextEncoder().encode('data'), 36);
    view.setUint32(40, 2, true);
    view.setInt16(44, 2345, true);
    const compressed = btoa('legacy-codec-fixture');
    const calls: string[] = [];
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        invoke: (command: string, args: { encoded: string; gameplay: boolean }) => {
          calls.push(command);
          if (args.encoded === compressed && args.gameplay) return Promise.resolve(wave.buffer);
          return Promise.reject(Error('damaged source'));
        },
      },
    });
    const context = new AudioContext({ sampleRate: 16000 });
    try {
      view.setUint32(40, 0, true);
      const empty = btoa(String.fromCharCode(...wave.subarray(0, 44)));
      view.setUint32(40, 2, true);
      const skin = await parseSkin(
        {
          'skin.ini': btoa('Name: Sound test'),
          '__MACOSX/._cursor.png': 'AAUWBwACAAA=',
          'normal-hitnormal.wav': '',
          'normal-hitclap.wav': empty,
          'soft-hitclap.ogg': '',
          'normal-hitfinish.ogg': compressed,
          'soft-hitfinish.ogg': compressed,
          'drum-hitfinish.wav': btoa('damaged input'),
          'unused-menu-jingle.mp3': btoa('different damaged input'),
        },
        context,
      );
      return {
        muted: skin.sounds['normal-hitnormal']?.getChannelData(0)[0],
        sharedSilence:
          skin.sounds['normal-hitnormal'] === skin.sounds['normal-hitclap'] &&
          skin.sounds['soft-hitclap'] === skin.sounds['normal-hitclap'],
        decoded: skin.sounds['normal-hitfinish']?.getChannelData(0)[0],
        shared: skin.sounds['normal-hitfinish'] === skin.sounds['soft-hitfinish'],
        warnings: skin.warnings,
        calls,
      };
    } finally {
      await context.close();
    }
  });
  expect(result.muted).toBe(0);
  expect(result.sharedSilence).toBe(true);
  expect(result.decoded).toBeCloseTo(2345 / 32768);
  expect(result.shared).toBe(true);
  expect(result.calls).toEqual(['viewer_skin_sound', 'viewer_skin_sound']);
  expect(result.warnings).toEqual(['Could not decode gameplay sounds: drum-hitfinish.wav.']);
});
