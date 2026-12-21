import { expect, test } from '@playwright/test';
import { build } from 'vite';

function sample(amplitude: number) {
  const frames = 1600;
  const bytes = Buffer.alloc(44 + frames * 4);
  bytes.write('RIFF');
  bytes.writeUInt32LE(36 + frames * 4, 4);
  bytes.write('WAVEfmt ', 8);
  bytes.writeUInt32LE(16, 16);
  bytes.writeUInt16LE(1, 20);
  bytes.writeUInt16LE(2, 22);
  bytes.writeUInt32LE(16000, 24);
  bytes.writeUInt32LE(64000, 28);
  bytes.writeUInt16LE(4, 32);
  bytes.writeUInt16LE(16, 34);
  bytes.write('data', 36);
  bytes.writeUInt32LE(frames * 4, 40);
  // Separate signs and levels verify that export preserves stereo placement.
  for (let i = 0; i < frames; i++) {
    bytes.writeInt16LE(amplitude, 44 + i * 4);
    bytes.writeInt16LE(-amplitude / 2, 46 + i * 4);
  }
  return bytes.toString('base64');
}

test.beforeEach(async ({ page }) => {
  const packed = await build({
    configFile: false,
    logLevel: 'error',
    build: {
      write: false,
      lib: {
        entry: 'modules/skin-studio/src/audio.ts',
        name: 'StudioAudio',
        formats: ['iife'],
      },
    },
  });
  const output = Array.isArray(packed) ? packed[0] : packed;
  if (!output || !('output' in output)) throw Error('Expected a browser bundle');
  await page.addScriptTag({ content: output.output[0].code });
});

test('sound editing writes protected stereo PCM and keeps unrelated assets', async ({ page }) => {
  const files = { 'samples/Kit.WAV': sample(12000), 'quiet.wav': sample(2000), 'skin.ini': 'aW5p' };
  const output = await page.evaluate(async (files) => {
    const { processAudio } = Reflect.get(
      window,
      'StudioAudio',
    ) as typeof import('../modules/skin-studio/src/audio.ts');
    const ctx = new AudioContext({ sampleRate: 16000 });
    try {
      return {
        gained: await processAudio(ctx, files, ['samples/Kit.WAV', 'quiet.wav'], 1.5, false),
        normalized: await processAudio(ctx, files, ['samples/Kit.WAV'], 1, true),
        limited: await processAudio(ctx, files, ['samples/Kit.WAV'], 2, true),
      };
    } finally {
      await ctx.close();
    }
  }, files);

  const gained = Buffer.from(output.gained['samples/Kit.wav']!, 'base64');
  expect(gained.subarray(0, 4).toString()).toBe('RIFF');
  expect(gained.length).toBe(44 + 1600 * 4);
  expect(gained.readUInt16LE(22)).toBe(2);
  expect(gained.readUInt32LE(24)).toBe(16000);
  expect(Math.abs(gained.readInt16LE(44) - 18000)).toBeLessThanOrEqual(1);
  expect(Math.abs(gained.readInt16LE(46) + 9000)).toBeLessThanOrEqual(1);
  expect(output.normalized['skin.ini']).toBe(files['skin.ini']);
  expect(output.normalized['quiet.wav']).toBe(files['quiet.wav']);
  expect(output.normalized['samples/Kit.WAV']).toBeUndefined();
  const normalized = Buffer.from(output.normalized['samples/Kit.wav']!, 'base64');
  expect(normalized.readInt16LE(44) / 32767).toBeCloseTo(0.89125, 4);
  const limited = Buffer.from(output.limited['samples/Kit.wav']!, 'base64');
  expect(limited.readInt16LE(44)).toBe(32767);
  expect(Math.abs(limited.readInt16LE(46) + 16384)).toBeLessThanOrEqual(1);
});

test('a compressed song can be previewed even if the edited WAV would be too large', async ({
  page,
}) => {
  const result = await page.evaluate(async () => {
    const { audition, processAudio } = Reflect.get(
      window,
      'StudioAudio',
    ) as typeof import('../modules/skin-studio/src/audio.ts');
    const ctx = new AudioContext({ sampleRate: 48000 });
    try {
      const clip = ctx.createBuffer(2, 1 << 22, ctx.sampleRate);
      ctx.decodeAudioData = async () => clip;
      const data = btoa('compressed song');
      const source = await audition(ctx, data, 0, false, undefined, 'applause.mp3');
      source.stop();
      const message = await processAudio(
        ctx,
        { 'applause.mp3': data },
        ['applause.mp3'],
        1,
        false,
      ).then(
        () => '',
        (e) => String(e),
      );
      return { preview: source.buffer === clip, message };
    } finally {
      await ctx.close();
    }
  });
  expect(result.preview).toBe(true);
  expect(result.message).toContain('16 MiB');
});

test('an oversized decoded preview is refused before the peak scan', async ({ page }) => {
  const message = await page.evaluate(async () => {
    const { audition } = Reflect.get(
      window,
      'StudioAudio',
    ) as typeof import('../modules/skin-studio/src/audio.ts');
    const ctx = new AudioContext();
    try {
      ctx.decodeAudioData = async () =>
        ({ duration: 121, length: 121 * 48_000, numberOfChannels: 2 }) as AudioBuffer;
      return await audition(ctx, btoa('long'), 1, true, undefined, 'menu.mp3').then(
        () => '',
        (e) => String(e),
      );
    } finally {
      await ctx.close();
    }
  });
  expect(message).toContain('two minutes');
});

test('sound edits reject competing formats and cancelled work', async ({ page }) => {
  const result = await page.evaluate(async (encoded) => {
    const { processAudio, audition } = Reflect.get(
      window,
      'StudioAudio',
    ) as typeof import('../modules/skin-studio/src/audio.ts');
    const ctx = new AudioContext({ sampleRate: 16000 });
    const files = { 'normal-hitnormal.wav': encoded, 'Normal-Hitnormal.ogg': encoded };
    const controller = new AbortController();
    try {
      const collision = await processAudio(ctx, files, ['normal-hitnormal.wav'], 1, true).then(
        () => '',
        (error: Error) => error.message,
      );
      const source = await audition(ctx, encoded, 0, false, controller.signal);
      const stopped = new Promise<boolean>((resolve) => {
        source.addEventListener('ended', () => resolve(true), { once: true });
      });
      controller.abort();
      const cancelled = await processAudio(
        ctx,
        files,
        ['missing.wav'],
        1,
        false,
        controller.signal,
      ).then(
        () => false,
        (error: DOMException) => error.name === 'AbortError',
      );
      return { collision, stopped: await stopped, cancelled };
    } finally {
      await ctx.close();
    }
  }, sample(1000));
  expect(result.collision).toContain('Files with the same name');
  expect(result.stopped).toBe(true);
  expect(result.cancelled).toBe(true);
});
