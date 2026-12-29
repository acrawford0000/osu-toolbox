import { accelerationChoice } from './gpu';
import { simulatedHealth } from './health';
import { playback, profileTask } from '@osu-toolbox/ui';
import { ReplayFilters } from './library.svelte';
import { alignment, type Alignment } from './alignment';
import { autoReplay } from './auto';
import { estimateText } from './performance';
import { pitchFollowsRate, playbackStart, rateAt } from './clock';
import { Soundtrack } from './audio';
import { builtins, parseSkin, saveSkin, type SavedSkin } from './skin';
import {
  adjacentIssue,
  fixedGeometry,
  compatible,
  effectiveReplay,
  nearby,
  analysisFor,
  liveUr,
  reviewIssues,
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
export type Comparison = { replay: Replay; map: Beatmap; shift: number; same: boolean };
type Voice = { track?: Comparison; skin: Skin; gain: number; bus: string; second?: boolean };
type Layout = 'study' | 'theater' | 'compare';
export type Page = 'viewer' | 'recent' | 'skins' | 'bookmarks' | 'settings' | 'windows' | 'inputs';
type Mark = { time: number; label: string };
const defaults: [string, string] = ['#ffd368', '#63e8fc'];
export function stored<T>(key: string, fallback: T): T {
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
// Existing releases store individual JSON values. Keep those keys compatible
// and migrate only validated values, leaving other apps and future keys alone.
function migratePreferences() {
  const version = stored<number>('preferencesVersion', 0);
  if (version >= 1) return;
  const colors = stored<unknown>('colors', null);
  for (const [i, id] of ['A', 'B'].entries()) {
    const legacy = Array.isArray(colors) ? colors[i] : undefined;
    const slot = stored<unknown>('slotColor.' + id, null);
    if (
      !(typeof slot === 'string' && /^#[0-9a-f]{6}$/i.test(slot)) &&
      typeof legacy === 'string' &&
      /^#[0-9a-f]{6}$/i.test(legacy)
    )
      save('slotColor.' + id, legacy);
  }
  for (const key of ['master', 'music', 'hits', 'quality', 'cursorSize', 'dim', 'maniaSpeed']) {
    const value = stored<unknown>(key, null);
    if (typeof value === 'string' && value.trim() && Number.isFinite(Number(value)))
      save(key, Number(value));
  }
  save('preferencesVersion', 1);
}
function level(key: string, fallback: number) {
  const n = stored(key, fallback);
  return Number.isFinite(n) && n >= 0 && n <= 1 ? n : fallback;
}

export class Player {
  private graphics = $state<import('./gpu').ReplayAcceleration>('auto');
  get acceleration() {
    return this.graphics;
  }
  set acceleration(v: import('./gpu').ReplayAcceleration) {
    this.graphics = v;
    save(this.prefix + 'acceleration', v);
  }
  floatingInputs = $state(stored<boolean>('floatingInputs', false) === true);
  inputX = $state(level('inputX', 0.6));
  inputY = $state(level('inputY', 0.65));
  showLanes = $state(stored<boolean>('showLanes', false) === true);
  secondSpeed = $state<number>();
  preferredView(mode: number): ComparisonView {
    if (mode === 3) return 'split';
    const choice = stored<string>('view.' + mode, '');
    return choice === 'split' || choice === 'overlay' ? choice : mode === 1 ? 'split' : 'overlay';
  }
  setView(value: ComparisonView) {
    this.comparisonView = value;
    if (!this.secondMap && this.replay) save('view.' + this.replay.mode, value);
  }
  tintPatterns = $state(stored<boolean>('tintPatterns', true) !== false);
  distinctCursors = $state(stored<boolean>('distinctCursors', false) === true);
  genericCatchers = $state(stored<boolean>('genericCatchers', false) === true);
  highlightSkins = $state(false);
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
  searchB = $state(false);
  map = $state.raw<Beatmap | null>(null);
  // Null for a shared revision. A distinct B owns its own object stream and layout.
  secondMap = $state.raw<Beatmap | null>(null);
  secondary = $state.raw<Replay | null>(null);
  private scrollSpeed = $state<number>();
  get maniaSpeed() {
    return this.scrollSpeed;
  }
  set maniaSpeed(n: number | undefined) {
    this.scrollSpeed = n !== undefined && Number.isFinite(n) && n >= 1 && n <= 40 ? n : undefined;
    save(this.prefix + 'maniaSpeed', this.scrollSpeed ?? null);
  }
  inputs = $state({
    order: 'original',
    layout: 'original',
    taiko: false,
    mania: false,
  });
  secondOffset = $state(0);
  time = $state(0);
  secondTime = $derived(this.time + this.secondOffset);
  sameTrack = true;
  secondId = $state('B');
  secondSkin = $state.raw<Skin>();
  secondSource = $state('main');
  linkedEnd = $state(0);
  onCompare?: (track: Comparison) => boolean;
  onReset?: () => void;
  onSwap?: (shift: number) => void;
  flexibleSearch = false;
  aligning = $state(false);
  waves = $state.raw<Alignment>();
  proposal = $state.raw<{ map: Beatmap; replay: Replay; waves: Alignment }>();
  private syncRequest = 0;
  async adjust() {
    if (!this.replay || !this.map || !this.secondary || !this.secondMap || this.aligning) return;
    const job = ++this.syncRequest;
    this.aligning = true;
    const result = await alignment(
      this.viewer,
      [this.replay.hash, this.secondary.hash],
      [this.map, this.secondMap],
      this.sameTrack,
      () => job === this.syncRequest,
    );
    if (job === this.syncRequest) {
      this.aligning = false;
      this.waves = result;
    }
  }
  cancelAlignment() {
    this.syncRequest++;
    this.aligning = false;
    this.waves = undefined;
    this.proposal = undefined;
  }
  applyOffset(offset: number) {
    if (!Number.isFinite(offset)) return;
    const shift = Math.max(-3600000, Math.min(3600000, Math.round(offset)));
    const duration = this.end;
    const next = this.proposal;
    if (next) this.attachSecond(next.replay, next.map, shift, false);
    else if (this.secondary && this.secondMap) {
      this.secondOffset = shift;
      this.audio.stopHits();
      this.reconcileDuration(duration);
      this.cancelAlignment();
    }
  }
  private attachSecond(replay: Replay, map: Beatmap | null, shift: number, same: boolean) {
    if (this.onCompare?.({ replay, map: map ?? this.map!, shift, same })) return;
    this.showPair(replay, map, shift, same);
  }
  showPair(replay: Replay, map: Beatmap | null, shift: number, same: boolean) {
    const duration = this.end;
    this.cancelAlignment();
    this.audio.stopHits();
    this.secondMap = map;
    this.secondOffset = shift;
    this.sameTrack = same;
    if (map || replay.mode === 3) this.comparisonView = 'split';
    this.secondary = replay;
    this.searchB = false;
    this.otherOriginal = null;
    this.hideSecond = false;
    this.view = 'compare';
    this.reconcileDuration(duration);
    this.page = 'viewer';
  }
  hideSecond = $state(false);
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
    Math.max(
      this.linkedEnd,
      this.view === 'compare' && this.secondary
        ? Math.max(this.primaryEnd, (this.secondary.frames.at(-1)?.[0] ?? 0) - this.secondOffset)
        : this.primaryEnd,
    ),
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
  private inputHistory = $state(stored<boolean>('inputHistory', true) !== false);
  get showInputHistory() {
    return this.inputHistory;
  }
  set showInputHistory(value: boolean) {
    this.inputHistory = value;
    save('inputHistory', value);
  }
  private compact = $state(stored<boolean>('compactTimeline', false) === true);
  get compactTimeline() {
    return this.compact;
  }
  set compactTimeline(value: boolean) {
    this.compact = value;
    save('compactTimeline', value);
  }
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
  private backgroundDim = $state(0.55);
  private renderScale = $state(1);
  get quality() {
    return this.renderScale;
  }
  set quality(value: number) {
    this.renderScale = value === 0.5 || value === 0.75 ? value : 1;
    save(this.prefix + 'quality', this.renderScale);
  }
  get dim() {
    return this.backgroundDim;
  }
  set dim(v: number) {
    if (!Number.isFinite(v)) return;
    this.backgroundDim = Math.min(1, Math.max(0, v));
    save(this.prefix + 'dim', this.backgroundDim);
  }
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
  private taikoFlight = $state(true);
  get flyingNotes() {
    return this.taikoFlight;
  }
  set flyingNotes(value: boolean) {
    this.taikoFlight = value;
    save(this.prefix + 'flyingNotes', value);
  }
  private cursorTrails = $state(true);
  get trails() {
    return this.cursorTrails;
  }
  set trails(v: boolean) {
    this.cursorTrails = v;
    save(this.prefix + 'trails', v);
  }
  private hidden = $state(false);
  private flashlight = $state(false);
  get showHidden() {
    return this.hidden;
  }
  set showHidden(value: boolean) {
    this.hidden = value;
    if (!this.manageSkins) save(this.prefix + 'hidden', value);
  }
  get showFlashlight() {
    return this.flashlight;
  }
  set showFlashlight(value: boolean) {
    this.flashlight = value;
    if (!this.manageSkins) save(this.prefix + 'flashlight', value);
  }
  setCursorColor(value: string) {
    this.colors[0] = value;
    save(this.prefix + 'colors', this.colors);
  }
  private cursorScale = $state(1);
  get cursorSize() {
    return this.cursorScale;
  }
  set cursorSize(v: number) {
    if (!Number.isFinite(v)) return;
    this.cursorScale = Math.min(2, Math.max(0.4, v));
    save(this.prefix + 'cursorSize', this.cursorScale);
  }
  colors = $state<[string, string]>([...defaults]);
  slotColor(id: string, fallback: string) {
    const color = stored(this.prefix + 'slotColor.' + id, '');
    return typeof color === 'string' && /^#[0-9a-f]{6}$/i.test(color) ? color : fallback;
  }
  skins = $state.raw<Skin[]>(builtins);
  skinId = $state('0');
  skin = $derived(this.skins[Number(this.skinId)] ?? builtins[0]!);
  skinBusy = $state(false);
  private analyze(source: Replay | null) {
    return this.map && source ? analysisFor(this.map, source) : null;
  }
  analysis = $derived(this.analyze(this.replay));
  private otherAnalysis = $derived(
    this.secondary && this.secondMap
      ? analysisFor(this.secondMap, this.secondary)
      : this.analyze(this.secondary),
  );
  marker = $state(-1);
  markers = $derived(reviewIssues(this.analysis));
  chartMarkers = $derived(reviewIssues(this.otherAnalysis));
  secondMarkers = $derived(
    this.chartMarkers
      .map((m) => ({ ...m, time: m.time - this.secondOffset }))
      .filter((m) => m.time >= 0),
  );
  active = $derived(
    this.marker >= 0
      ? this.marker
      : Math.min(nearby(this.markers, this.time - 0.001), this.markers.length - 1),
  );
  summary = $derived(
    this.replay?.auto
      ? 'Auto preview · Generated inputs'
      : this.analysis?.available
        ? this.analysis.misses.length +
          (this.analysis.misses.length === 1 ? ' estimated miss' : ' estimated misses') +
          (this.analysis.breaks.length
            ? ' · ' +
              this.analysis.breaks.length +
              (this.analysis.breaks.length === 1 ? ' estimated break' : ' estimated breaks')
            : '')
        : 'Event estimates unavailable',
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
  get frameAnchor() {
    return this.last;
  }
  frameEpoch = $state(0);
  private uncapped = $state(false);
  get unlimited() {
    return this.uncapped;
  }
  set unlimited(value: boolean) {
    this.uncapped = value;
    save(this.prefix + 'unlimited', value);
  }
  get supportsUnlimited() {
    return this.manageSkins;
  }
  private resume = false;
  private mediaHash = '';
  private bookmarkKey = '';
  private viewer: Viewer;
  hudRevision = $state(0);
  private readonly hudUpdates = new WeakMap<Replay, number>();
  hudVersion(r: Replay) {
    return this.hudUpdates.get(r) ?? 0;
  }
  updateHud(r: Replay) {
    this.hudUpdates.set(r, ++this.hudRevision);
  }
  hudFor(replay: Replay, time: number) {
    // Attempts are raw snapshots. Observe native updates even when paused.
    void this.hudRevision;
    const map = replay === this.secondary ? (this.secondMap ?? this.map) : this.map;
    const ur = map && liveUr(map, replay, time);
    return {
      status: replay.rankedStatus,
      pp: estimateText(replay, time),
      ur: replay.mode === 2 ? undefined : (ur?.toFixed(1) ?? '—') + ' UR',
      hp: simulatedHealth(replay, time),
      simulatedFinal: replay.simulated?.at(-1),
    };
  }
  checkingStatus = $state.raw<Replay>();
  async checkStatus(replay: Replay) {
    if (!this.viewer.rankedStatus || this.checkingStatus) return;
    this.checkingStatus = replay;
    try {
      const status = await this.viewer.rankedStatus(replay.hash);
      replay.rankedStatus = status
        ? status.charAt(0).toUpperCase() + status.slice(1)
        : 'Unavailable';
    } catch {
      replay.rankedStatus = 'Unavailable';
    } finally {
      this.checkingStatus = undefined;
      this.updateHud(replay);
    }
  }
  constructor(
    viewer: Viewer,
    private readonly manageSkins = true,
  ) {
    this.viewer = viewer;
    this.prefix = manageSkins ? '' : 'studio.';
    if (manageSkins) {
      migratePreferences();
      const division = level('division', 0.5);
      if (division >= 0.3 && division <= 0.7) this.division = division;
      const rate = String(stored('rate', '1'));
      if (['0.1', '0.25', '0.5', '0.75', '1', '1.25', '1.5', '1.75', '2'].includes(rate))
        this.rate = rate;
      const second = stored<number>('secondSpeed', 0);
      if (Number.isFinite(second) && second >= 1 && second <= 40) this.secondSpeed = second;
    }
    const order = stored<string>(this.prefix + 'taikoOrder', 'original');
    const layout = stored<string>(this.prefix + 'taikoLayout', 'original');
    if (['original', 'ddkk', 'kddk'].includes(order)) this.inputs.order = order;
    if (['original', 'ddkk', 'kddk', 'drums', 'line'].includes(layout)) this.inputs.layout = layout;
    this.inputs.taiko = stored<boolean>(this.prefix + 'taikoColors', false) === true;
    this.inputs.mania = stored<boolean>(this.prefix + 'maniaColors', false) === true;
    const colors = stored<unknown>(this.prefix + 'colors', defaults);
    if (Array.isArray(colors))
      for (const i of [0, 1] as const)
        if (typeof colors[i] === 'string' && /^#[0-9a-f]{6}$/i.test(colors[i]))
          this.colors[i] = colors[i];
    if (manageSkins) {
      this.colors[0] = this.slotColor('A', this.colors[0]);
      this.colors[1] = this.slotColor('B', this.colors[1]);
    }
    this.hidden = manageSkins || stored<boolean>(this.prefix + 'hidden', false) === true;
    this.flashlight = manageSkins || stored<boolean>(this.prefix + 'flashlight', false) === true;
    this.uncapped = manageSkins && stored<boolean>(this.prefix + 'unlimited', false) === true;
    this.graphics = accelerationChoice(stored<string>(this.prefix + 'acceleration', 'auto'));
    this.taikoFlight = stored<boolean>(this.prefix + 'flyingNotes', true) !== false;
    this.cursorTrails = stored<boolean>(this.prefix + 'trails', true) !== false;
    const cursor = stored(this.prefix + 'cursorSize', 1);
    if (Number.isFinite(cursor) && cursor >= 0.4 && cursor <= 2) this.cursorScale = cursor;
    const speed = stored(this.prefix + 'maniaSpeed', 0);
    if (Number.isFinite(speed) && speed >= 1 && speed <= 40) this.scrollSpeed = speed;
    const scale = level(this.prefix + 'quality', 1);
    this.renderScale = scale === 0.5 || scale === 0.75 ? scale : 1;
    this.backgroundDim = level(this.prefix + 'dim', 0.55);
    for (const name of ['master', 'music', 'hits'] as const) {
      this.levels[name] = level(this.prefix + name, this.levels[name]);
    }
  }
  private skinGeneration = 0;
  private selectedBeforePlayback = false;
  private pendingSkin?: SavedSkin;
  private skinSlot?: number;
  // Keep a single decoded choice per mode. Sharing the promise avoids decoding
  // the same archive repeatedly when several tracks open together.
  private readonly modeSkins: (Promise<Skin | undefined> | undefined)[] = [];
  private readonly snapshots = new WeakMap<Skin, SavedSkin>();
  async decodeSkin(saved: SavedSkin, art?: import('./model').OverlayArt) {
    const skin = await profileTask('Skin decode', () => parseSkin(saved.files, this.audio.audio));
    skin.installed = saved.installed;
    if (saved.installed) skin.client = saved.installed.source;
    if (!art) this.snapshots.set(skin, saved);
    return skin;
  }
  modeSkin(mode: number) {
    if (!this.manageSkins || !Number.isInteger(mode) || mode < 0 || mode > 3)
      return Promise.resolve(undefined);
    const known = this.modeSkins[mode];
    if (known) return known;
    const id = stored<string>('skin.' + mode, '');
    if (!id) return Promise.resolve(undefined);
    const task = this.restoreSkin(mode, id).catch(() => {
      if (this.modeSkins[mode] === task) this.modeSkins[mode] = undefined;
      return undefined;
    });
    this.modeSkins[mode] = task;
    return task;
  }
  private async restoreSkin(mode: number, id: string) {
    const builtin = builtins[Number(id)];
    if (builtin) return builtin;
    if (id !== String(builtins.length)) return;
    const saved = (await saveSkin(undefined, mode)) ?? (await saveSkin());
    if (saved) return this.decodeSkin(saved);
  }
  rememberSkin(mode: number, source: string, skin?: Skin) {
    // Following the primary or previewing a Studio reference is a local override.
    if (!this.manageSkins || !skin || skin.overlayArt || source === 'reference') return;
    const id = source.startsWith('builtin:') ? source.slice(8) : String(builtins.length);
    const snapshot = this.snapshots.get(skin);
    if (!builtins[Number(id)] && !snapshot) return;
    this.modeSkins[mode] = Promise.resolve(builtins[Number(id)] ?? skin);
    save('skin.' + mode, id);
    if (snapshot) {
      void saveSkin(snapshot, mode).catch(() => {
        this.notice = 'This skin will be available for this session only.';
      });
    }
  }
  async initSkins() {
    // Point at the per-mode entry instead of copying the last skin's assets.
    const lastMode = stored('skin.lastMode', -1);
    const mode =
      this.replay?.mode ??
      (Number.isInteger(lastMode) && lastMode >= 0 && lastMode < 4 ? lastMode : undefined);
    if (mode !== undefined && this.skinSlot === mode) return;
    this.skinSlot = mode;
    const generation = ++this.skinGeneration;
    this.skins = builtins;
    this.preference(mode);
    try {
      const saved =
        (await saveSkin(undefined, mode)) ?? (mode !== undefined ? await saveSkin() : undefined);
      if (saved && this.skinGeneration === generation) {
        const skin = await this.decodeSkin(saved);
        if (this.skinGeneration !== generation) return;
        if (!this.replay) this.pendingSkin = saved;
        this.skins = [...builtins, skin];
        if (!this.selectedBeforePlayback) this.preference(mode);
        if (mode !== undefined && this.skin === skin) this.modeSkins[mode] = Promise.resolve(skin);
      }
    } catch {
      /* Browsers can disable persistent storage. Built-in skins always work. */
    }
  }
  private preference(mode?: number) {
    const id = stored('skin.' + (mode ?? 'start'), '0');
    this.skinId = this.skins[Number(id)] ? id : '0';
  }
  selectSkin(id: string) {
    if (!this.skins[Number(id)]) return;
    this.skinGeneration++;
    this.selectedBeforePlayback = !this.replay;
    this.skinId = id;
    save('skin.' + (this.replay?.mode ?? 'start'), id);
    save('skin.lastMode', this.replay?.mode ?? -1);
    this.skinSlot = this.replay?.mode;
    if (this.replay) this.modeSkins[this.replay.mode] = Promise.resolve(this.skin);
  }
  async importSkin(load: () => Promise<SkinFiles | null>, installed?: InstalledSkin) {
    if (this.skinBusy) return;
    const generation = ++this.skinGeneration;
    this.skinBusy = true;
    this.problem = '';
    try {
      const files = await load();
      if (files) {
        const saved = { files, installed };
        const skin = await this.decodeSkin(saved);
        if (this.skinGeneration !== generation) return;
        if (!this.replay) this.pendingSkin = saved;
        this.skins = [...builtins, skin];
        this.selectSkin(String(builtins.length));
        this.notice =
          'Applied ' +
          (installed?.name ?? skin.name) +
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
    for (const id of 'CDEFGHIJ') save('slotColor.' + id, null);
  }
  cancel() {
    this.cancelAlignment();
    this.generation++;
    this.pending = false;
    void this.viewer.cancel().catch(() => {});
  }
  private autoFor(attempt: Replay) {
    let result = this.generated.get(attempt);
    if (!result) {
      result = autoReplay(
        attempt === this.secondary && this.secondMap ? this.secondMap : this.map!,
        attempt.hash,
        attempt,
      );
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
    if (this.secondId !== 'B') {
      this.colors[1] = this.slotColor('B', '#63e8fc');
      this.secondId = 'B';
    }
    const duration = this.end;
    this.secondary = this.otherOriginal = null;
    this.secondSource = 'main';
    this.secondSkin = undefined;
    this.secondMap = null;
    this.cancelAlignment();
    this.secondOffset = 0;
    this.hideSecond = false;
    this.audio.stopHits();
    this.reconcileDuration(duration);
  }
  reconcileDuration(previous: number) {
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
  preview(hash: string, second = false, across = false) {
    return this.load(
      async () => {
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
      },
      second,
      undefined,
      second && across && this.replay
        ? { anchor: this.replay.hash, revision: hash, across: true }
        : undefined,
    );
  }
  async load(
    fetch: () => Promise<Loaded | null>,
    second = false,
    keep?: boolean,
    sibling?: { anchor: string; revision: string; across?: boolean },
  ) {
    this.cancelAlignment();
    const switchAttempt = keep !== undefined;
    const id = ++this.generation;
    this.pending = true;
    this.problem = '';
    try {
      const data = await profileTask('Replay load', fetch);
      if (!data || id !== this.generation) return;
      const { beatmap } = data;
      const replay = effectiveReplay(data.replay);
      if (!replay.frames.length) throw Error('This replay has no recorded frames.');
      if (beatmap && beatmap.mode !== 0 && beatmap.mode !== replay.mode)
        throw Error('The map does not support this replay’s game mode.');
      if ((second || switchAttempt) && this.replay && this.map) {
        if (second && !sibling && this.flexibleSearch)
          sibling = { anchor: this.replay.hash, revision: replay.hash, across: true };
        const verified =
          sibling &&
          sibling.anchor === this.replay.hash &&
          sibling.revision.toLowerCase() === replay.hash.toLowerCase();
        if (sibling && !verified)
          throw Error('The selected recording changed. Refresh and choose it again.');
        const error = compatible(
          this.map,
          this.replay,
          replay,
          second ? beatmap : undefined,
          verified && !sibling?.across,
          !!sibling?.across,
        );
        if (error) throw Error(error);
        if (second) {
          const different = replay.hash.toLowerCase() !== this.replay.hash.toLowerCase();
          const primary = this.replay,
            first = this.map;
          if (different && !beatmap) throw Error('Install this difficulty before comparing.');
          if (different && beatmap) {
            const matched = await this.viewer
              .sameAudio(primary.hash, replay.hash)
              .catch((e: unknown) => {
                if (!sibling?.across) throw e;
                return false;
              });
            if (id !== this.generation || primary !== this.replay) return;
            if (!matched && !sibling?.across)
              throw Error(
                'These difficulties need the same playable audio file. Choose another recording or search across mapsets.',
              );
            if (!matched) {
              const waves = await alignment(
                this.viewer,
                [primary.hash, replay.hash],
                [first, beatmap],
                false,
                () => id === this.generation,
              );
              if (id !== this.generation || primary !== this.replay) return;
              this.proposal = { map: beatmap, replay, waves };
              return;
            }
          }
          const split = different || primary.mode !== replay.mode;
          this.attachSecond(
            replay,
            split ? (beatmap ?? first) : null,
            different ? (first.offset ?? 0) - (beatmap?.offset ?? 0) : 0,
            true,
          );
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
      this.searchB = false;
      this.resetWave();
      if (!switchAttempt) {
        this.onReset?.();
        this.secondSource = 'main';
        this.secondSkin = undefined;
        // Viewer overrides are local to the attempt. Studio has independent visibility controls.

        this.secondary = this.otherOriginal = null;
        this.secondMap = null;
        this.secondOffset = 0;
        // Recorded mods follow each new play. Only Studio exposes these as preview preferences.
        if (this.manageSkins) this.hidden = this.flashlight = true;
        this.comparisonView = this.preferredView(replay.mode);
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
      const map = await this.viewer.locate(this.replay.hash, this.replay.mode, this.replay.mods);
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
  private async fetchMedia(reuseSong = false) {
    const id = ++this.mediaId;
    const keepAudio = reuseSong && this.audio.available && !this.silent;
    if (!keepAudio) this.audio.detach();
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
    if (keepAudio) return;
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
    this.cancelAlignment();
    const shift = this.secondOffset;
    const a = this.replay;
    this.replay = this.secondary;
    [this.original, this.otherOriginal] = [this.otherOriginal, this.original];
    this.secondary = a;
    // An explicit comparison skin belongs to that play. A swap is temporary
    // and must not overwrite either mode's saved preference.
    if (this.secondSkin) {
      const previous = this.skin;
      const source = previous.installed?.id ?? 'builtin:' + this.skinId;
      const next = this.secondSkin;
      const index = this.secondSource.startsWith('builtin:')
        ? Number(this.secondSource.slice(8))
        : -1;
      this.secondSkin = previous;
      this.secondSource = source;
      if (builtins[index]) this.skinId = String(index);
      else {
        this.skins = [...builtins, next];
        this.skinId = String(builtins.length);
      }
    }
    if (this.secondMap) {
      [this.map, this.secondMap] = [this.secondMap, this.map];
      this.comparison = new ReplayFilters();
      this.bookmarkKey = 'bookmarks.' + this.replay.hash + '.' + this.replay.mode;
      this.marks = stored<Mark[]>(this.bookmarkKey, []);
      this.secondOffset = -shift;
      if (this.a !== undefined) this.a = Math.max(0, this.a + shift);
      if (this.b !== undefined) this.b = Math.max(0, this.b + shift);
      if (this.a !== undefined && this.b !== undefined && this.b <= this.a) this.clearLoop();
      if (this.sameTrack) this.audio.offset = this.map?.offset ?? 0;
      void this.fetchMedia(this.sameTrack);
      const show = this.showWave;
      this.resetWave();
      if (show) void this.toggleWave();
    }
    this.onSwap?.(shift);
    this.colors = [this.colors[1], this.colors[0]];
    this.marker = -1;
    this.hideSecond = false;
    if (this.end < (this.b ?? 0)) this.clearLoop();
    this.seek(this.time + shift);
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
        const source = voice.track?.replay ?? (voice.second ? this.secondary : replay);
        if (!this.volume || !this.effects) break;
        if (!source || voice.gain <= 0) continue;
        const offset = voice.track?.shift ?? (voice.second ? this.secondOffset : 0);
        const until = Math.min(next + offset, source.frames.at(-1)![0]);
        if (until <= this.time + offset) continue;
        this.audio.hits(
          (voice.track
            ? analysisFor(voice.track.map, source)
            : voice.second
              ? this.otherAnalysis
              : this.analysis
          )?.sounds ?? [],
          this.time + offset,
          until,
          voice.skin,
          1,
          source,
          voice.track?.map ?? (voice.second && this.secondMap ? this.secondMap : map),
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
    this.frameEpoch++;
    this.marker = -1;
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
  step(dir: number, attempt: 'a' | 'b' | 'follow' = 'follow') {
    if (!this.replay) return;
    this.pause();
    const source =
      this.secondary &&
      (attempt === 'b' ||
        (attempt === 'follow' && this.time >= this.primaryEnd && this.end > this.primaryEnd))
        ? this.secondary
        : this.replay;
    const offset = source === this.secondary ? this.secondOffset : 0;
    const next = stepTime(source, this.time + offset, dir) - offset;
    if ((next - this.time) * dir > 0) this.seek(next);
  }
  jump(index: number) {
    const event = this.markers[index];
    if (!event) return;
    this.seek(event.time);
    this.marker = index;
  }
  moveEvent(direction: number, missesOnly = false) {
    const events = missesOnly
      ? this.markers.filter((issue) => issue.kind === 'miss')
      : this.markers;
    const selected = this.markers[this.marker];
    const current =
      selected && Math.abs(this.time - selected.time) < 0.001 ? events.indexOf(selected) : -1;
    const event =
      current >= 0
        ? events[(current + direction + events.length) % events.length]
        : adjacentIssue(events, this.time, direction);
    if (event) this.jump(this.markers.indexOf(event));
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
