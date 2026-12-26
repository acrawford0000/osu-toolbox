// Each source belongs to the operator window. No identifiers, titles or permissions are persisted.
export type Feed = {
  video: HTMLVideoElement;
  stream: MediaStream;
  close: () => void;
};

export function available(feed?: Feed) {
  if (!feed) return false;
  const track = feed.stream.getVideoTracks()[0];
  return !!(track && track.readyState === 'live' && !track.muted && feed.video.readyState >= 2);
}

export function sound(feed?: Feed) {
  return feed?.stream.getAudioTracks().find((track) => track.readyState === 'live' && !track.muted);
}

export async function pickWindow(
  withAudio: boolean,
  signal: AbortSignal,
  change: (ended: boolean) => void,
): Promise<Feed> {
  const options = {
    video: { displaySurface: 'window', frameRate: { ideal: 30, max: 30 } },
    audio: withAudio,
    systemAudio: 'exclude',
    windowAudio: withAudio ? 'window' : 'exclude',
    monitorTypeSurfaces: 'exclude',
    selfBrowserSurface: 'exclude',
    surfaceSwitching: 'exclude',
  };
  const stream = await navigator.mediaDevices.getDisplayMedia(options);
  const video = document.createElement('video');
  const track = stream.getVideoTracks()[0];
  const watch = new AbortController();
  function close() {
    watch.abort();
    signal.removeEventListener('abort', close);
    for (const t of stream.getTracks()) t.stop();
    video.pause();
    video.srcObject = null;
  }
  try {
    signal.throwIfAborted();
    signal.addEventListener('abort', close, { once: true });
    if (
      !track ||
      track.getSettings().displaySurface !== 'window' ||
      /osu! (Toolbox|Tournament Client)/i.test(track.label)
    ) {
      throw new Error('Choose a game window. Screens, tabs and Toolbox windows are excluded.');
    }
    if (!withAudio) for (const audio of stream.getAudioTracks()) audio.stop();
    video.muted = true;
    video.playsInline = true;
    video.srcObject = stream;
    await video.play();
    signal.throwIfAborted();
    if (track.readyState !== 'live') throw new Error('Window closed. Choose another window.');
    for (const t of stream.getTracks()) {
      for (const event of ['mute', 'unmute', 'ended']) {
        t.addEventListener(event, () => change(track.readyState === 'ended'), {
          signal: watch.signal,
        });
      }
    }
    return { stream, video, close };
  } catch (error) {
    close();
    throw error;
  }
}
