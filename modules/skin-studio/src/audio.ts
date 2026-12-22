import {
  decodeSkinSound,
  encodedSoundSize as encodedSize,
  maxSkinSoundBytes as maxAssetBytes,
} from '@osu-toolbox/module-replay-viewer/skin-sounds';

import { maxSkinBytes, maxSkinMiB } from './skin-limits';

const maxSelection = 128;
// Audition can play more PCM than a draft WAV can store. Bound retained
// buffers and the peak scan even for highly compressed menu tracks.
const maxAuditionValues = 120 * 48_000 * 2;
const waveHeader = 44;
const peakTarget = 10 ** (-1 / 20);

function checkGain(gain: number) {
  if (!Number.isFinite(gain) || gain < 0 || gain > 2) {
    throw Error('Sound volume must be between 0 and 200%.');
  }
}

async function decode(ctx: AudioContext, base64: string, filename: string, signal?: AbortSignal) {
  signal?.throwIfAborted();
  if (encodedSize(base64) > maxAssetBytes) {
    throw Error('The sound exceeds the editable size limit.');
  }
  let audio: AudioBuffer;
  try {
    audio = await decodeSkinSound(ctx, base64, { filename, signal });
  } catch {
    signal?.throwIfAborted();
    throw Error('This sound could not be decoded. Choose a valid WAV, MP3 or OGG file.');
  }
  signal?.throwIfAborted();
  return audio;
}

function peak(audio: AudioBuffer) {
  let result = 0;
  for (let channel = 0; channel < audio.numberOfChannels; channel++) {
    const samples = audio.getChannelData(channel);
    for (const value of samples) {
      if (Number.isFinite(value)) result = Math.max(result, Math.abs(value));
    }
  }
  return result;
}

function factor(audio: AudioBuffer, gain: number, normalize: boolean) {
  const amplitude = peak(audio);
  if (!amplitude) return gain;
  const multiplier = normalize ? (peakTarget / amplitude) * gain : gain;
  return Math.min(multiplier, 1 / amplitude);
}

function wave(audio: AudioBuffer, gain: number): string {
  const channels = Array.from({ length: audio.numberOfChannels }, (_, i) =>
    audio.getChannelData(i),
  );
  const block = channels.length * 2;
  const size = audio.length * block;
  const view = new DataView(new ArrayBuffer(waveHeader + size));
  function id(at: number, value: string) {
    for (let i = 0; i < value.length; i++) view.setUint8(at + i, value.charCodeAt(i));
  }
  id(0, 'RIFF');
  view.setUint32(4, 36 + size, true);
  id(8, 'WAVE');
  id(12, 'fmt ');
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, channels.length, true);
  view.setUint32(24, audio.sampleRate, true);
  view.setUint32(28, audio.sampleRate * block, true);
  view.setUint16(32, block, true);
  view.setUint16(34, 16, true);
  id(36, 'data');
  view.setUint32(40, size, true);
  let offset = waveHeader;
  for (let i = 0; i < audio.length; i++) {
    for (const channel of channels) {
      const source = channel[i]!;
      const sample = Number.isFinite(source) ? Math.max(-1, Math.min(1, source * gain)) : 0;
      view.setInt16(offset, Math.round(sample * (sample < 0 ? 32768 : 32767)), true);
      offset += 2;
    }
  }
  const bytes = new Uint8Array(view.buffer);
  const parts: string[] = [];
  for (let i = 0; i < bytes.length; i += 16384) {
    parts.push(String.fromCharCode(...bytes.subarray(i, i + 16384)));
  }
  return btoa(parts.join(''));
}

/** Audition with the same gain and peak limiter as the exported asset. */
export async function audition(
  ctx: AudioContext,
  base64: string,
  gain: number,
  normalize: boolean,
  signal?: AbortSignal,
  filename = '',
): Promise<AudioBufferSourceNode> {
  checkGain(gain);
  signal?.throwIfAborted();
  if (ctx.state === 'suspended') await ctx.resume();
  const audio = await decode(ctx, base64, filename, signal);
  if (audio.duration > 120 || audio.length * audio.numberOfChannels > maxAuditionValues) {
    throw Error('Sound previews support up to two minutes of stereo audio at 48 kHz.');
  }
  const source = ctx.createBufferSource();
  const volume = ctx.createGain();
  source.buffer = audio;
  volume.gain.value = factor(audio, gain, normalize);
  source.connect(volume);
  volume.connect(ctx.destination);
  const stop = () => source.stop();
  source.onended = () => {
    source.disconnect();
    volume.disconnect();
    signal?.removeEventListener('abort', stop);
  };
  source.start();
  signal?.addEventListener('abort', stop, { once: true });
  return source;
}

function audioStem(name: string) {
  const split = name.lastIndexOf('.');
  if (split < 0 || !['wav', 'mp3', 'ogg'].includes(name.slice(split + 1).toLowerCase())) {
    return null;
  }
  return name.slice(0, split);
}

/** Apply an all-or-nothing sound edit to the draft and return a new file dictionary. */
export async function processAudio(
  ctx: AudioContext,
  files: Record<string, string>,
  selected: string[],
  gain: number,
  normalize: boolean,
  signal?: AbortSignal,
): Promise<Record<string, string>> {
  checkGain(gain);
  signal?.throwIfAborted();
  const distinct = [...new Set(selected)];
  if (distinct.length > maxSelection) {
    throw Error('Select up to 128 sounds at a time.');
  }
  if (!distinct.length) return files;
  const stems = new Map<string, string[]>();
  let size = 0;
  for (const [name, base64] of Object.entries(files)) {
    size += encodedSize(base64);
    const stem = audioStem(name)?.toLowerCase();
    if (stem === undefined) continue;
    const matching = stems.get(stem);
    if (matching) matching.push(name);
    else stems.set(stem, [name]);
  }
  const replacements = distinct.map((name) => {
    const stem = audioStem(name);
    if (stem === null || !Object.hasOwn(files, name)) {
      throw Error('Choose a WAV, MP3 or OGG file already in this draft.');
    }
    const competing = stems.get(stem.toLowerCase());
    if (competing?.length !== 1) {
      throw Error(
        `Choose one format for ${stem} before editing. Files with the same name can hide each other in osu!.`,
      );
    }
    return { name, destination: stem + '.wav' };
  });

  const result = { ...files };
  for (const { name, destination } of replacements) {
    const audio = await decode(ctx, files[name]!, name, signal);
    // Long compressed menu music can be auditioned without creating a WAV.
    if (audio.length * audio.numberOfChannels * 2 + waveHeader > maxAssetBytes) {
      throw Error('The edited WAV would exceed 16 MiB.');
    }
    const encoded = wave(audio, factor(audio, gain, normalize));
    size += encodedSize(encoded) - encodedSize(files[name]!);
    if (size > maxSkinBytes) throw Error(`The adjusted skin would exceed ${maxSkinMiB} MiB.`);
    delete result[name];
    result[destination] = encoded;
  }
  return result;
}
