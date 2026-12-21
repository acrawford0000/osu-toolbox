import { playback } from '@osu-toolbox/ui';
import { ReplayFilters } from './library.svelte';
import { autoReplay } from './auto';
import { pitchFollowsRate, playbackStart, rateAt } from './clock';
import { Soundtrack } from './audio';
import { builtins, parseSkin, saveSkin, type SavedSkin } from './skin';
import {
  fixedGeometry,
  compatible,
  effectiveReplay,
  nearby,
  analysisFor,
  stepTime,
  stamp,
} from './review';
import type {
  ComparisonView,
  Beatmap,
  Replay,
  Viewer,
  Loaded,
  Skin,
  SkinFiles,
  InstalledSkin,
} from './model';
type Voice = { skin: Skin; gain: number; bus: string; second?: boolean };
type Layout = 'study' | 'theater' | 'compare';
export type Page = 'viewer' | 'recent' | 'skins' | 'bookmarks' | 'settings';
type Mark = { time: number; label: string };
const defaults: [string, string] = ['#ffd368', '#63e8fc'];
function stored<T>(key: string, fallback: T): T {
  try {
    return JSON.parse(localStorage.getItem('replay.' + key) ?? 'null') ?? fallback;
  } catch {
    return fallback;
  }
}
export function save(key: string, value: unknown) {
  try {
    localStorage.setItem('replay.' + key, JSON.stringify(value));
  } catch {
    /* User storage may be disabled. */
  }
}
export function message(e: unknown) {
  return typeof e === 'string'
    ? e
    : e instanceof Error
      ? e.message
      : 'This action needs the desktop app.';
}
function level(key: string, fallback: number) {
  const n = stored(key, fallback);
  return Number.isFinite(n) && n >= 0 && n <= 1 ? n : fallback;
}

export class Player {
  page = $state<Page>('viewer');
  private view = $state<Layout>('study');
  get layout() {
    return this.view;
  }
  set layout(value: Layout) {
    const previous = this.end;
    this.view = value;
    this.reconcileDuration(previous);
  }
  replay = $state.raw<Replay | null>(null);
  comparison = $state.raw(new ReplayFilters());
  map = $state.raw<Beatmap | null>(null);
  secondary = $state.raw<Replay | null>(null);
  hideSecond = $state(false);
  time = $state(0);
  private original = $state.raw<Replay | null>(null);
  private otherOriginal = $state.raw<Replay | null>(null);
  private generated = new WeakMap<Replay, Replay>();
  canSwitch = $derived(!!this.replay && (!this.replay.auto || !!this.original));
  canSwitchB = $derived(!!this.secondary && (!this.secondary.auto || !!this.otherOriginal));
  autoAvailable = $derived(
    !!this.map?.objects.length && !!this.replay && fixedGeometry(this.replay),
  );
  comparisonView = $state<ComparisonView>('overlay');
  division = $state(0.5);
  visibleSecond = $derived(this.view === 'compare' && !this.hideSecond ? this.secondary : null);
  primaryEnd = $derived(Math.max(1, this.replay?.frames.at(-1)?.[0] ?? 1));
  // A hidden B can still be playing in its own linked window.
  end = $derived(
    this.view === 'compare' && this.secondary
      ? Math.max(this.primaryEnd, this.secondary.frames.at(-1)?.[0] ?? 0)
      : this.primaryEnd,
  );
  density = $derived.by(() => {
    if (this.primaryEnd === this.end || !this.map) return this.analysis?.density;
    const bins = Array<number>(300).fill(0);
    for (const object of this.map.objects) {
      if (object.time > this.end) break;
      const i = Math.max(0, Math.min(299, Math.floor((300 * object.time) / this.end)));
      bins[i] = bins[i]! + 1;
    }
    return bins;
  });
  playing = $state(false);
  rate = $state('1');
  mapRate = $derived(this.replay && this.map ? rateAt(this.map, this.replay, this.time) : 1);
  private shiftPitch = $derived(this.replay ? pitchFollowsRate(this.replay) : false);
  speed = $derived(Math.min(4, Math.max(0.0625, this.mapRate * Number(this.rate))));
  a = $state<number>();
  b = $state<number>();
  loop = $state(false);
  background = $state('');
  silent = $state(false);
  waveform = $state.raw<number[] | null>(null);
  readingWave = $state(false);
  showWave = $state(false);
  private waveJob = 0;
  async toggleWave() {
    if (this.waveform || this.showWave) {
      this.showWave = !this.showWave;
      return;
    }
    if (!this.replay || !this.map || this.readingWave) return;
    const id = ++this.waveJob;
    this.readingWave = true;
    try {
      const data = await this.viewer.waveform(this.replay.hash, this.end, this.map.offset ?? 0);
      if (id === this.waveJob && data.length === 300) {
        this.waveform = data;
        this.showWave = true;
      }
    } catch (e) {
      if (id === this.waveJob) this.problem = message(e);
    } finally {
      if (id === this.waveJob) this.readingWave = false;
    }
  }
  private resetWave() {
    this.waveJob++;
    this.readingWave = false;
    this.waveform = null;
    this.showWave = false;
  }
  dim = $state(0.55);
  // Storage profiles and live gains belong to one player. Opening Viewer must
  // never take the transport or mix away from a detached Studio session.
  private levels = $state({ master: 0.7, music: 0.8, hits: 0.25 });
  private readonly prefix: string;
  get volume() {
    return this.levels.master;
  }
  set volume(v: number) {
    this.levels.master = v;
    save(this.prefix + 'master', v);
  }
  get music() {
    return this.levels.music;
  }
  set music(v: number) {
    this.levels.music = v;
    save(this.prefix + 'music', v);
  }
  get effects() {
    return this.levels.hits;
  }
  set effects(v: number) {
    this.levels.hits = v;
    save(this.prefix + 'hits', v);
  }
  mix = $state.raw<Voice[] | null>(null);
  reference = $state.raw<Skin>();
  trails = $state(true);
  showHidden = $state(false);
  showFlashlight = $state(false);
  cursorSize = $state(1);
  colors = $state<[string, string]>(stored('colors', defaults).slice() as [string, string]);
  skins = $state.raw<Skin[]>(builtins);
  skinId = $state('0');
  skin = $derived(this.skins[Number(this.skinId)] ?? builtins[0]!);
  skinBusy = $state(false);
  private analyze(source: Replay | null) {
    return this.map && source ? analysisFor(this.map, source) : null;
  }
  analysis = $derived(this.analyze(this.replay));
  private otherAnalysis = $derived(this.analyze(this.secondary));
  marker = $state(-1);
  markers = $derived(this.analysis?.misses.map((m) => m.time) ?? []);
  active = $derived(
    this.marker >= 0
      ? this.marker
      : Math.min(nearby(this.analysis?.misses ?? [], this.time - 0.001), this.markers.length - 1),
  );
  summary = $derived(
    this.replay?.auto
      ? 'Auto preview · Generated inputs'
      : this.analysis?.available
        ? this.markers.length +
          (this.markers.length === 1 ? ' estimated miss' : ' estimated misses') +
          (this.analysis.breaks.length
            ? ' · ' +
              this.analysis.breaks.length +
              (this.analysis.breaks.length === 1 ? ' estimated break' : ' estimated breaks')
            : '')
        : 'Miss estimates unavailable',
  );
  marks = $state<Mark[]>([]);
  problem = $state('');
  pending = $state(false);
  notice = $state('');
  audio = new Soundtrack();
  private generation = 0;
  private mediaId = 0;
  private raf = 0;
  private last = 0;
  private resume = false;
  private mediaHash = '';
  private bookmarkKey = '';
  private viewer: Viewer;
  constructor(
    viewer: Viewer,
    private readonly manageSkins = true,
  ) {
    this.viewer = viewer;
    this.prefix = manageSkins ? '' : 'studio.';
    for (const name of ['master', 'music', 'hits'] as const) {
      this.levels[name] = level(this.prefix + name, level(name, this.levels[name]));
    }
  }
  private skinGeneration = 0;
  private selectedBeforePlayback = false;
  private pendingSkin?: SavedSkin;
  async initSkins() {
    const generation = ++this.skinGeneration;
    const mode = this.replay?.mode;
    this.skins = builtins;
    this.preference();
    try {
      const saved =
        (await saveSkin(undefined, mode)) ?? (mode !== undefined ? await saveSkin() : undefined);
      if (saved && this.skinGeneration === generation) {
        const skin = await parseSkin(saved.files, this.audio.audio);
        skin.installed = saved.installed;
        if (this.skinGeneration !== generation) return;
        if (mode === undefined) this.pendingSkin = saved;
        this.skins = [...builtins, skin];
        if (!this.selectedBeforePlayback) this.preference();
      }
    } catch {
      /* Browsers can disable persistent storage. Built-in skins always work. */
    }
  }
  preference() {
    const id = stored('skin.' + (this.replay?.mode ?? 'start'), '0');
    this.skinId = this.skins[Number(id)] ? id : '0';
  }
  selectSkin(id: string) {
    this.selectedBeforePlayback = !this.replay;
    this.skinId = id;
    save('skin.' + (this.replay?.mode ?? 'start'), id);
  }
  async importSkin(load: () => Promise<SkinFiles | null>, installed?: InstalledSkin) {
    if (this.skinBusy) return;
    const generation = ++this.skinGeneration;
    this.skinBusy = true;
    this.problem = '';
    try {
      const files = await load();
      if (files) {
        const skin = await parseSkin(files, this.audio.audio);
        if (this.skinGeneration !== generation) return;
        skin.installed = installed;
        const saved = { files, installed };
        if (!this.replay) this.pendingSkin = saved;
        this.skins = [...builtins, skin];
        this.selectSkin(String(builtins.length));
        this.notice =
          'Applied ' +
          skin.name +
          (installed ? ' · osu!' + installed.source : '') +
          '.' +
          (skin.warnings?.length ? ' Some elements use fallbacks. See Skins for details.' : '');
        try {
          await saveSkin(saved, this.replay?.mode);
        } catch {
          this.notice = 'This skin will be available for this session only.';
        }
      }
    } catch (e) {
      this.problem = message(e);
    } finally {
      this.skinBusy = false;
    }
  }
  resetColors() {
    this.colors = [...defaults];
  }
  cancel() {
    this.generation++;
    this.pending = false;
    void this.viewer.cancel().catch(() => {});
  }
  private autoFor(attempt: Replay) {
    let result = this.generated.get(attempt);
    if (!result) {
      result = autoReplay(this.map!, attempt.hash, attempt);
      this.generated.set(attempt, result);
    }
    return result;
  }
  // A view change never reloads the recording, skin, map or soundtrack.
  toggleAuto(second = false) {
    const active = second ? this.secondary : this.replay;
    if (
      !active ||
      !this.autoAvailable ||
      this.pending ||
      !(second ? this.canSwitchB : this.canSwitch)
    )
      return;
    const duration = this.end;
    if (second) {
      this.secondary = this.otherOriginal ?? this.autoFor(active);
      this.otherOriginal = active.auto ? null : active;
    } else {
      this.replay = this.original ?? this.autoFor(active);
      this.original = active.auto ? null : active;
      this.marker = -1;
    }
    this.audio.stopHits();
    this.reconcileDuration(duration);
  }
  removeSecond() {
    const duration = this.end;
    this.secondary = this.otherOriginal = null;
    this.hideSecond = false;
    this.audio.stopHits();
    this.reconcileDuration(duration);
  }
  private reconcileDuration(previous: number) {
    if (this.end === previous) return;
    const waveform = this.showWave || this.readingWave;
    this.resetWave();
    if (waveform) void this.toggleWave();
    if ((this.a ?? 0) > this.end || (this.b ?? 0) > this.end) this.clearLoop();
    if (this.time >= this.end) {
      this.pause();
      this.time = this.end;
      this.notice = 'Playback paused at the last available frame · ' + stamp(this.end);
    }
  }
  preview(hash: string, second = false) {
    return this.load(async () => {
      const beatmap =
        second && this.replay?.hash === hash && this.map
          ? this.map
          : await this.viewer.beatmap(hash);
      return {
        beatmap,
        replay:
          second && this.replay && this.map === beatmap
            ? this.autoFor(this.replay)
            : autoReplay(beatmap, hash),
      };
    }, second);
  }
  async load(fetch: () => Promise<Loaded | null>, second = false, keep?: boolean) {
    const switchAttempt = keep !== undefined;
    const id = ++this.generation;
    this.pending = true;
    this.problem = '';
    try {
      const data = await fetch();
      if (!data || id !== this.generation) return;
      const { beatmap } = data;
      const replay = effectiveReplay(data.replay);
      if (!replay.frames.length) throw Error('This replay has no recorded frames.');
      if (beatmap && beatmap.mode !== 0 && beatmap.mode !== replay.mode)
        throw Error('The map does not support this replay’s game mode.');
      if ((second || switchAttempt) && this.replay && this.map) {
        const error = compatible(this.map, this.replay, replay);
        if (error) throw Error(error);
        if (second) {
          const duration = this.end;
          this.audio.stopHits();
          this.secondary = replay;
          this.otherOriginal = null;
          this.hideSecond = false;
          this.view = 'compare';
          this.reconcileDuration(duration);
          this.page = 'viewer';
          return;
        }
      }
      const same = this.replay?.hash === replay.hash;
      const oldMap = this.map;
      const previousMode = this.replay?.mode;
      this.pause();
      if (!same || previousMode !== replay.mode) this.comparison = new ReplayFilters();
      this.original = null;
      this.replay = replay;
      this.resetWave();
      if (!switchAttempt) {
        this.secondary = this.otherOriginal = null;
        this.comparisonView = replay.mode === 1 || replay.mode === 3 ? 'split' : 'overlay';
        this.division = 0.5;
      }
      this.map = same ? (oldMap ?? beatmap) : beatmap;
      this.time = keep ? Math.min(this.time, this.end) : playbackStart(this.map, replay);
      if (!keep || this.end < (this.b ?? 0)) this.clearLoop();
      if (!switchAttempt) this.view = 'study';
      this.page = 'viewer';
      this.marker = -1;
      this.notice = '';
      this.bookmarkKey = 'bookmarks.' + replay.hash + '.' + replay.mode;
      this.marks = stored<Mark[]>(this.bookmarkKey, []);
      if (this.selectedBeforePlayback) {
        this.selectSkin(this.skinId);
        if (this.pendingSkin && Number(this.skinId) >= builtins.length) {
          void saveSkin(this.pendingSkin, replay.mode).catch(() => {
            this.notice = 'This skin will be available for this session only.';
          });
        }
      } else if (this.manageSkins && previousMode !== replay.mode) void this.initSkins();
      this.pendingSkin = undefined;
      if (!same || this.mediaHash !== replay.hash) void this.fetchMedia();
    } catch (e) {
      if (id === this.generation) this.problem = message(e);
    } finally {
      if (id === this.generation) this.pending = false;
    }
  }
  async locate() {
    if (!this.replay) return;
    const id = ++this.generation;
    this.pending = true;
    this.problem = '';
    try {
      const map = await this.viewer.locate(this.replay.hash, this.replay.mode);
      if (map && id === this.generation) {
        if (map.mode !== 0 && map.mode !== this.replay.mode)
          throw Error('The map does not support this replay’s game mode.');
        this.map = map;
        this.time = playbackStart(map, this.replay);
        void this.fetchMedia();
      }
    } catch (e) {
      if (id === this.generation) this.problem = message(e);
    } finally {
      if (id === this.generation) this.pending = false;
    }
  }
  private suspended = false;
  suspendMedia() {
    this.pause();
    this.mediaId++;
    this.audio.detach();
    if (this.background) URL.revokeObjectURL(this.background);
    this.background = '';
    this.mediaHash = '';
    this.suspended = true;
  }
  resumeMedia() {
    if (this.suspended) {
      this.suspended = false;
      void this.fetchMedia();
    }
  }
  private async fetchMedia() {
    const id = ++this.mediaId;
    this.audio.detach();
    this.silent = false;
    if (this.background) URL.revokeObjectURL(this.background);
    this.background = '';
    this.mediaHash = '';
    if (!this.replay || !this.map || this.replay.hash.startsWith('demo:')) return;
    const hash = this.replay.hash,
      offset = this.map.offset;
    this.mediaHash = hash;
    void this.viewer
      .media(hash, 'background')
      .then((data) => {
        if (id === this.mediaId && data.byteLength)
          this.background = URL.createObjectURL(new Blob([data]));
      })
      .catch(() => {});
    try {
      const data = await this.viewer.media(hash, 'audio');
      if (id !== this.mediaId) return;
      if (!data.byteLength) throw Error();
      this.audio.attach(data, offset ?? 0, () => {
        this.silent = true;
      });
      this.audio.volumes(this.volume, this.music);
      this.sync(true);
    } catch {
      if (id === this.mediaId) this.silent = true;
    }
  }
  swap() {
    if (!this.secondary || !this.replay) return;
    const a = this.replay;
    this.replay = this.secondary;
    [this.original, this.otherOriginal] = [this.otherOriginal, this.original];
    this.secondary = a;
    this.colors = [this.colors[1], this.colors[0]];
    this.marker = -1;
    this.hideSecond = false;
    if (this.end < (this.b ?? 0)) this.clearLoop();
    this.seek(this.time);
  }
  private sync(force = false) {
    const id = this.mediaId;
    void this.audio.sync(this.time, this.speed, this.playing, force, this.shiftPitch).catch((e) => {
      if (this.playing && id === this.mediaId && e?.name !== 'AbortError') {
        this.silent = true;
        this.audio.available = false;
        this.audio.silence();
      }
    });
  }
  private advance = (at: number) => {
    const { replay, map } = this;
    if (!this.playing || !replay || !map) return;
    const next = this.time + Math.max(0, at - this.last) * this.speed;
    this.last = at;
    if (this.loop && this.a !== undefined && this.b !== undefined && next >= this.b) {
      this.seek(this.a + ((next - this.b) % (this.b - this.a)));
    } else {
      for (const voice of this.mix ?? [{ skin: this.skin, gain: 1, bus: 'main' }]) {
        const source = voice.second ? this.secondary : replay;
        if (!source || voice.gain <= 0) continue;
        const until = Math.min(next, source.frames.at(-1)![0]);
        if (until <= this.time) continue;
        this.audio.hits(
          (voice.second ? this.otherAnalysis : this.analysis)?.sounds ?? [],
          this.time,
          until,
          voice.skin,
          1,
          source,
          map,
          voice.bus,
        );
      }
      this.time = Math.min(next, this.end);
      if (next >= this.end) {
        this.pause();
        return;
      }
      this.sync();
    }
    this.raf = requestAnimationFrame(this.advance);
  };
  play() {
    if (!this.replay || !this.map || this.playing) return;
    if (playback.playing) void playback.toggle();
    if (
      this.loop &&
      this.a !== undefined &&
      (this.time < this.a || this.time >= (this.b ?? this.end))
    )
      this.time = this.a;
    else if (this.time >= this.end) this.time = playbackStart(this.map, this.replay);
    void this.audio.audio.resume().catch(() => {});
    this.audio.volumes(this.volume, this.music);
    this.playing = true;
    this.last = performance.now();
    this.sync(true);
    this.raf = requestAnimationFrame(this.advance);
  }
  pause() {
    this.playing = false;
    cancelAnimationFrame(this.raf);
    this.audio.silence();
  }
  toggle() {
    if (this.playing) this.pause();
    else this.play();
  }
  seek(t: number) {
    if (!Number.isFinite(t)) return;
    this.time = Math.max(0, Math.min(this.end, t));
    this.last = performance.now();
    if (this.loop && (this.time < (this.a ?? 0) || this.time > (this.b ?? this.end)))
      this.loop = false;
    this.audio.silence();
    this.sync(true);
  }
  scrub(active: boolean) {
    if (active) {
      this.resume = this.playing;
      this.pause();
    } else if (this.resume) {
      this.resume = false;
      this.play();
    }
  }
  step(dir: number) {
    if (!this.replay) return;
    this.pause();
    const source =
      this.time >= this.primaryEnd && this.end > this.primaryEnd && this.secondary
        ? this.secondary
        : this.replay;
    this.seek(stepTime(source, this.time, dir));
  }
  jump(index: number, lead = 0) {
    const t = this.markers[index];
    if (t === undefined) return;
    this.marker = index;
    this.seek(t - lead);
  }
  miss(direction: number) {
    const count = this.markers.length;
    if (!count) return;
    const i =
      direction > 0
        ? nearby(this.analysis!.misses, this.time + 1)
        : nearby(this.analysis!.misses, this.time - 1) - 1;
    this.jump((i + count) % count);
  }
  toggleLoop() {
    if (this.a === undefined || this.b === undefined || this.a >= this.b) {
      this.problem = 'Set A before B to loop a section.';
      return;
    }
    this.loop = !this.loop;
    if (this.loop) this.seek(this.a);
  }
  section(t: number) {
    this.a = Math.max(0, t - 1500);
    this.b = Math.min(this.end, t + 750);
    this.loop = true;
    this.seek(this.a);
  }
  clearLoop() {
    this.a = this.b = undefined;
    this.loop = false;
  }
  bookmark(label: string) {
    this.marks = [
      ...this.marks.filter((m) => m.time !== this.time),
      { time: this.time, label: label.trim().slice(0, 100) || stamp(this.time) },
    ].sort((a, b) => a.time - b.time);
    save(this.bookmarkKey, this.marks);
    this.notice = 'Bookmark saved at ' + stamp(this.time);
  }
  removeMark(time: number) {
    this.marks = this.marks.filter((m) => m.time !== time);
    save(this.bookmarkKey, this.marks);
  }
  destroy() {
    this.generation++;
    this.mediaId++;
    this.pause();
    this.audio.close();
    if (this.background) URL.revokeObjectURL(this.background);
  }
}
