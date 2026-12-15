type Track = { id: string; title: string; artist: string };
type LoadTrack = () => Promise<ArrayBuffer>;

const volumeKey = 'osu-toolbox.volume.v1';
const unavailable = 'This audio is unavailable or its format could not be played.';

function readVolume() {
  try {
    const saved = localStorage.getItem(volumeKey);
    if (saved?.trim() && Number.isFinite(Number(saved)))
      return Math.max(0, Math.min(1, Number(saved)));
  } catch {
    // Restricted webviews can still adjust the volume for this session.
  }
  return 0.5;
}

function release(audio: HTMLAudioElement) {
  const url = audio.src;
  audio.onplay = audio.onpause = audio.onended = audio.onerror = null;
  audio.ontimeupdate = audio.ondurationchange = null;
  audio.pause();
  audio.removeAttribute('src');
  audio.load();
  URL.revokeObjectURL(url);
}

// Own the audio in the window, independently of the active program and its sidebar.
class Playback {
  track = $state.raw<Track>();
  playing = $state(false);
  loading = $state(false);
  position = $state(0);
  duration = $state(0);
  volume = $state(readVolume());
  problem = $state('');
  expanded = $state(false);
  floating = $state(false);
  private audio?: HTMLAudioElement;
  private pending?: AbortController;

  setVolume(value: number) {
    if (!Number.isFinite(value)) return;
    this.volume = Math.min(1, Math.max(0, value));
    if (this.audio) this.audio.volume = this.volume;
    try {
      localStorage.setItem(volumeKey, String(this.volume));
    } catch {
      // Keep the current volume even if storage is disabled.
    }
  }

  seek(seconds: number) {
    if (!this.audio || !this.duration || !Number.isFinite(seconds)) return;
    this.audio.currentTime = Math.min(this.duration, Math.max(0, seconds));
    this.position = this.audio.currentTime;
  }

  stop() {
    this.cancelPending();
    if (this.audio) release(this.audio);
    this.audio = undefined;
    this.track = undefined;
    this.playing = this.expanded = this.floating = false;
    this.duration = this.position = 0;
    this.problem = '';
  }

  cancelPending() {
    this.pending?.abort();
    this.pending = undefined;
    this.loading = false;
  }

  play(track: Track, load: LoadTrack): Promise<boolean> {
    const current = track.id === this.track?.id && !this.audio?.error;
    return this.start(current ? undefined : { track, load });
  }

  async toggle() {
    try {
      await this.start();
    } catch {
      // The player already announces the safe error. Only external callers need it thrown.
    }
  }

  private async start(next?: { track: Track; load: LoadTrack }): Promise<boolean> {
    this.cancelPending();
    this.problem = '';
    const previous = this.audio;
    if (!next && previous && this.playing) {
      previous.pause();
      this.playing = false;
      return true;
    }

    const request = new AbortController();
    this.pending = request;
    this.loading = true;
    const timer = setTimeout(() => request.abort(), 8000);
    const interrupted = new Promise<never>((_, reject) => {
      request.signal.addEventListener(
        'abort',
        () => {
          if (!next) previous?.pause();
          reject();
        },
        { once: true },
      );
    });

    let trial: HTMLAudioElement | undefined;
    let message = unavailable;
    try {
      if (next) {
        const bytes = await Promise.race([next.load(), interrupted]);
        request.signal.throwIfAborted();
        if (!bytes.byteLength) {
          message = 'No local audio track was found.';
          throw new Error(message);
        }
        // Decode and start in silence. A failed replacement leaves the current song intact.
        trial = new Audio();
        trial.volume = 0;
        trial.src = URL.createObjectURL(new Blob([bytes]));
      }
      const audio = trial ?? previous;
      if (!audio) return false;
      await Promise.race([audio.play(), interrupted]);
      request.signal.throwIfAborted();
      if (next) {
        if (previous) release(previous);
        this.attach(audio, next.track);
      }
      this.playing = true;
      return true;
    } catch {
      if (this.pending !== request) return false;
      this.problem = request.signal.aborted ? 'Loading audio timed out. Try again.' : message;
      throw new Error(this.problem);
    } finally {
      clearTimeout(timer);
      if (trial && trial !== this.audio) release(trial);
      if (this.pending === request) {
        this.pending = undefined;
        this.loading = false;
      }
    }
  }

  private attach(audio: HTMLAudioElement, { id, title, artist }: Track) {
    this.track = { id, title, artist };
    this.audio = audio;
    audio.volume = this.volume;
    const sync = () => {
      this.position = audio.currentTime || 0;
      this.duration = Number.isFinite(audio.duration) ? audio.duration : 0;
      this.playing = !audio.paused && !audio.ended;
    };
    audio.onplay = audio.onpause = audio.onended = sync;
    audio.ontimeupdate = audio.ondurationchange = sync;
    audio.onerror = () => {
      this.playing = false;
      this.problem = unavailable;
    };
    sync();
  }
}

export const playback = new Playback();
