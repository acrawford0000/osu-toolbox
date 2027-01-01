import type { MusicLibrary, Song, SongQuery } from '../music';

type LoadTrack = () => Promise<ArrayBuffer>;
type Selection = Pick<SongQuery, 'search' | 'collection'> & {
  label: string;
  total: number;
  revision?: string;
};

// Only a cursor is retained. The provider owns the stable ordering, including shuffles.
type Queue = Selection & {
  seed: number;
  index: number;
  offset: number;
  current: Song;
  first?: Song;
};
type Source = { track: Song; load: LoadTrack; queue?: Queue };

function seed() {
  return crypto.getRandomValues(new Uint32Array(1))[0] || 1;
}

const volumeKey = 'osu-toolbox.volume.v1';
const unavailable = 'This audio is unavailable or its format could not be played.';
const autoAttempts = 3;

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
  track = $state.raw<Song>();
  library = $state.raw<MusicLibrary>();
  revision = $state(0);
  // Score Explorer owns scan progress and drains its calculation updates.
  scanning = $state(false);
  queue = $state.raw<Queue>();
  canPrevious = $derived(
    !!this.queue && (this.queue.index > 0 || this.queue.current.id !== this.track?.id),
  );
  canNext = $derived(!!this.queue && this.queue.index + 1 < this.queue.total);
  playing = $state(false);
  loading = $state(false);
  position = $state(0);
  duration = $state(0);
  volume = $state(readVolume());
  problem = $state('');
  notice = $state('');
  expanded = $state(false);
  floating = $state(false);
  private audio?: HTMLAudioElement;
  private pending?: AbortController;
  private cancelOnChange = false;

  configure(provider: MusicLibrary) {
    if (this.library !== provider) this.cancelPending();
    this.library = provider;
    this.invalidate();
  }

  invalidate() {
    if (this.cancelOnChange) this.cancelPending();
    const revision = ++this.revision;
    const queue = this.queue;
    if (!this.library || !queue?.revision) {
      this.queue = undefined;
      return;
    }
    // A scores-only scan or an unrelated collection edit should not disturb
    // the user's place. Never resume from stale offsets in a changed library.
    void this.queueMatches(queue).then((matches) => {
      if (!matches && this.revision === revision && this.queue === queue) this.clearChangedQueue();
    });
  }

  private async queueMatches({ search, collection, revision, total }: Selection) {
    try {
      const page = await this.library?.songs({ search, collection, seed: 0, offset: 0, limit: 1 });
      return !!page && page.revision === revision && page.total === total;
    } catch {
      return false;
    }
  }

  private clearChangedQueue() {
    this.queue = undefined;
    this.notice = 'The library changed. Choose a new queue in Browse music.';
  }

  playSelection(selection: Selection, shuffle: boolean, offset = 0, song?: Song) {
    return this.playAt(
      { ...selection, seed: shuffle ? seed() : 0, offset, index: offset },
      1,
      song,
    );
  }

  shuffle() {
    const queue = this.queue;
    if (!queue || this.loading || queue.total < 2) return;
    // Keep the song already heard first, skipping its duplicate when the new order reaches it.
    this.queue = {
      ...queue,
      first: queue.current,
      seed: queue.seed ? 0 : seed(),
      index: 0,
      offset: -1,
    };
  }

  async advance(direction: 1 | -1, automatic = false) {
    const queue = this.queue;
    if (!queue || this.loading || !(direction > 0 ? this.canNext : this.canPrevious)) return;
    try {
      // An individual score may temporarily take over the player without replacing the queue.
      if (direction < 0 && queue.current.id !== this.track?.id) {
        await this.playAt(queue, direction, queue.current);
      } else {
        await this.playAt(
          { ...queue, index: queue.index + direction, offset: queue.offset + direction },
          direction,
          undefined,
          automatic,
        );
      }
    } catch {
      // The dock reports the error and keeps the previous track and cursor.
    }
  }

  private playAt(
    target: Omit<Queue, 'current'>,
    direction: 1 | -1,
    song?: Song,
    automatic = false,
  ) {
    const library = this.library;
    if (!library) return Promise.resolve(false);
    const { search, collection, seed, first } = target;
    let offset = target.offset;
    let index = target.index;
    return this.start(
      async (signal, attempt) => {
        if (attempt) {
          index++;
          offset++;
        }
        const lookup = async () => {
          if (offset === -1 && first) return first;
          const page = await library.songs({ search, collection, seed, offset, limit: 1 });
          signal.throwIfAborted();
          if (page.total !== target.total || page.revision !== target.revision || !page.tracks[0]) {
            if (this.queue?.revision === target.revision) this.clearChangedQueue();
            throw new Error('Library changed');
          }
          return page.tracks[0];
        };
        const ordered = async () => {
          const track = await lookup();
          if (offset < 0 || track.id !== first?.id) return track;
          offset += direction;
          return lookup();
        };
        let track = song ?? (await ordered());
        // A score can play the next item out of turn. Don't replay it when it finishes.
        if (automatic && track.id === this.track?.id && index + 1 < target.total) {
          offset++;
          index++;
          track = await ordered();
        }
        return {
          track,
          queue: { ...target, offset, index, current: track },
          load: () => library.track(track.id),
        };
      },
      !target.revision,
      automatic,
    );
  }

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
    this.queue = undefined;
    this.playing = this.expanded = this.floating = false;
    this.duration = this.position = 0;
    this.notice = this.problem = '';
  }

  cancelPending() {
    this.pending?.abort();
    this.pending = undefined;
    this.cancelOnChange = false;
    this.loading = false;
  }

  play(track: Song, load: LoadTrack): Promise<boolean> {
    return this.start(async () => ({ track, load }));
  }

  playSong(song: Song, whenMissing?: LoadTrack): Promise<boolean> {
    const library = this.library;
    if (!library) return Promise.reject(new Error('No music library is available.'));
    const load: LoadTrack = async () => {
      const bytes = await library.track(song.id);
      return !bytes.byteLength && whenMissing ? whenMissing() : bytes;
    };
    return this.start(async () => ({ track: song, load }), true);
  }

  async toggle() {
    try {
      await this.start();
    } catch {
      // The player already announces the safe error. Only external callers need it thrown.
    }
  }

  private async start(
    next?: (signal: AbortSignal, attempt: number) => Promise<Source>,
    cancelOnChange = false,
    automatic = false,
  ): Promise<boolean> {
    this.cancelPending();
    this.notice = this.problem = '';
    const previous = this.audio;
    if (!next && previous && this.playing) {
      previous.pause();
      this.playing = false;
      return true;
    }

    const request = new AbortController();
    this.pending = request;
    this.cancelOnChange = cancelOnChange;
    let checked = this.revision;
    this.loading = true;
    const timer = setTimeout(() => request.abort(), 8000);
    let resuming = false;
    const interrupted = new Promise<never>((_, reject) => {
      request.signal.addEventListener(
        'abort',
        () => {
          if (resuming) previous?.pause();
          reject();
        },
        { once: true },
      );
    });

    let message = unavailable;
    // A peer can publish an unrelated collection while the new song buffers.
    // Validate the pending selection, which can differ from the playing queue.
    const confirmQueue = async (queue: Queue) => {
      checked = this.revision;
      const matches = await Promise.race([this.queueMatches(queue), interrupted]);
      request.signal.throwIfAborted();
      if (!matches) {
        this.cancelPending();
        this.notice = 'The library changed. Choose a song again in Browse music.';
      }
    };
    try {
      // Auto-advance may skip missing files, but every attempt shares one cancellation and deadline.
      for (let attempt = 0; attempt < (automatic ? autoAttempts : 1); attempt++) {
        const source = next && (await Promise.race([next(request.signal, attempt), interrupted]));
        request.signal.throwIfAborted();
        if (!source || (source.track.id === this.track?.id && !previous?.error)) {
          if (!previous) return false;
          if (previous.paused && !automatic) {
            resuming = true;
            await Promise.race([previous.play(), interrupted]);
            request.signal.throwIfAborted();
          }
          if (source?.queue) {
            while (checked !== this.revision) {
              await confirmQueue(source.queue);
              request.signal.throwIfAborted();
            }
            this.queue = source.queue;
            this.notice = '';
          }
          return true;
        }
        let trial: HTMLAudioElement | undefined;
        try {
          const bytes = await Promise.race([source.load(), interrupted]);
          request.signal.throwIfAborted();
          if (!bytes.byteLength) {
            message = 'No local audio track was found.';
            throw new Error(message);
          }
          // A failed replacement never interrupts the previous song.
          trial = new Audio();
          trial.volume = 0;
          trial.src = URL.createObjectURL(new Blob([bytes]));
          await Promise.race([trial.play(), interrupted]);
          request.signal.throwIfAborted();
          while (source.queue && checked !== this.revision) {
            await confirmQueue(source.queue);
            request.signal.throwIfAborted();
          }
        } catch (error) {
          if (trial) release(trial);
          if (!automatic || !source.queue || request.signal.aborted) throw error;
          if (source.queue.index + 1 >= source.queue.total || attempt + 1 >= autoAttempts) {
            message = 'Playback stopped. The next songs are unavailable.';
            throw error;
          }
          continue;
        }
        if (previous) release(previous);
        this.attach(trial, source.track);
        if (source.queue) {
          this.queue = source.queue;
          this.notice = '';
        }
        if (attempt)
          this.notice =
            attempt === 1
              ? 'Skipped one unavailable song.'
              : 'Skipped ' + attempt + ' unavailable songs.';
        return true;
      }
      return false;
    } catch {
      if (this.pending !== request) return false;
      this.problem = request.signal.aborted ? 'Loading audio timed out. Try again.' : message;
      throw new Error(this.problem);
    } finally {
      clearTimeout(timer);
      if (this.pending === request) {
        this.pending = undefined;
        this.cancelOnChange = false;
        this.loading = false;
      }
    }
  }

  private attach(
    audio: HTMLAudioElement,
    { id, title, artist, titleReading, titleRomanized }: Song,
  ) {
    this.track = { id, title, artist, titleReading, titleRomanized };
    this.audio = audio;
    audio.volume = this.volume;
    const sync = () => {
      this.position = audio.currentTime || 0;
      this.duration = Number.isFinite(audio.duration) ? audio.duration : 0;
      this.playing = !audio.paused && !audio.ended;
    };
    audio.onplay = audio.onpause = sync;
    audio.onended = () => {
      if (this.audio !== audio) return;
      sync();
      if (this.canNext && !this.loading) void this.advance(1, true);
    };
    audio.ontimeupdate = audio.ondurationchange = sync;
    audio.onerror = () => {
      this.playing = false;
      this.problem = unavailable;
    };
    sync();
  }
}

export const playback = new Playback();
