import { invoke, isTauri } from '@tauri-apps/api/core';

export const maxSkinSoundBytes = 16 << 20;
const maxCachedChars = 2 << 20;
const maxCachedSounds = 128;
const mute = new WeakMap<AudioContext, AudioBuffer>();
type Cache = { recent: Map<string, WeakRef<AudioBuffer>>; chars: number };
const caches = new WeakMap<AudioContext, Cache>();
const withBase64 = Uint8Array as Uint8ArrayConstructor & {
  fromBase64?: (base64: string) => Uint8Array<ArrayBuffer>;
};

export function base64Bytes(base64: string) {
  if (withBase64.fromBase64) return withBase64.fromBase64(base64);
  const text = atob(base64);
  const bytes = new Uint8Array(text.length);
  for (let i = 0; i < text.length; i++) bytes[i] = text.charCodeAt(i);
  return bytes;
}

export function encodedSoundSize(base64: string) {
  return (
    Math.floor((base64.length * 3) / 4) - (base64.endsWith('==') ? 2 : base64.endsWith('=') ? 1 : 0)
  );
}

// Only these short clips can be scheduled by the replay and menu renderers.
// The Sounds screen decodes other sound files individually when requested.
const previewSample =
  /^(?:(?:taiko-)?(?:(?:normal|soft|drum)-)?(?:hitnormal|hitfinish|hitwhistle|hitclap|slidertick)|menuback|select-expand|select-difficulty|check-on|check-off|click-short-confirm)$/;
export function isPreviewSample(stem: string) {
  return previewSample.test(stem);
}

function silent(ctx: AudioContext) {
  const stored = mute.get(ctx);
  if (stored) return stored;
  const sample = ctx.createBuffer(1, 1, ctx.sampleRate);
  mute.set(ctx, sample);
  return sample;
}

// Existing stable skins sometimes use a PCM header with no data, or one
// zero byte in lieu of its entire data section, as a mute override.
function emptyWave(bytes: Uint8Array<ArrayBuffer>) {
  if (bytes.length !== 44 && bytes.length !== 45) return false;
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  return (
    view.getUint32(0) === 0x52494646 && // RIFF
    view.getUint32(8) === 0x57415645 && // WAVE
    view.getUint32(12) === 0x666d7420 && // fmt
    view.getUint32(16, true) === 16 &&
    view.getUint16(20, true) === 1 &&
    view.getUint32(36) === 0x64617461 && // data
    (bytes.length === 44 ? view.getUint32(40, true) === 0 : bytes[44] === 0)
  );
}

function remember(ctx: AudioContext, key: string, sample: AudioBuffer) {
  if (key.length > maxCachedChars) return;
  let cache = caches.get(ctx);
  if (!cache) {
    cache = { recent: new Map(), chars: 0 };
    caches.set(ctx, cache);
  }
  if (cache.recent.delete(key)) cache.chars -= key.length;
  for (const old of cache.recent.keys()) {
    if (cache.chars + key.length <= maxCachedChars && cache.recent.size < maxCachedSounds) break;
    cache.recent.delete(old);
    cache.chars -= old.length;
  }
  cache.recent.set(key, new WeakRef(sample));
  cache.chars += key.length;
}

/** Reuse a decoded sample across both previews and audio editing. */
export async function decodeSkinSound(
  ctx: AudioContext,
  encoded: string,
  options: { filename: string; gameplay?: boolean; signal?: AbortSignal },
): Promise<AudioBuffer> {
  const { filename, gameplay = false, signal } = options;
  const limit = gameplay ? 1 << 20 : maxSkinSoundBytes;
  signal?.throwIfAborted();
  if (encodedSoundSize(encoded) > limit) throw Error('The sound exceeds the supported file size.');
  if (!encoded) {
    if (/\.(wav|ogg|mp3)$/i.test(filename)) return silent(ctx);
    throw Error('The audio file is empty.');
  }
  const remembered = caches.get(ctx)?.recent.get(encoded)?.deref();
  if (remembered) return remembered;
  const decoded = base64Bytes(encoded);
  if (emptyWave(decoded)) return silent(ctx);
  let sound: AudioBuffer;
  try {
    sound = await ctx.decodeAudioData(decoded.buffer);
  } catch (error) {
    signal?.throwIfAborted();
    if (!isTauri()) throw error;
    const result = await invoke<ArrayBuffer | number[]>('viewer_skin_sound', {
      encoded,
      gameplay,
    });
    sound = await ctx.decodeAudioData(
      result instanceof ArrayBuffer ? result : Uint8Array.from(result).buffer,
    );
  }
  signal?.throwIfAborted();
  remember(ctx, encoded, sound);
  return sound;
}
