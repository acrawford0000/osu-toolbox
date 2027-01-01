import type { Player } from './player.svelte';
import { flagCode, identity, updateFlag } from './flags';
import { performanceQueue } from './performance';
import { Session, caption, type Track, type Pair } from './session.svelte';
import { adjacentIssue, analysisFor, reviewIssues, stepTime } from './review';
import type { ComparisonView, Skin, Viewer, Beatmap, Replay, InstalledSkin } from './model';
import { builtins } from './skin';
import { message } from './player.svelte';
import { untrack } from 'svelte';
import { sendGrid, type GridUpdate, type GridPrevious } from './grid-sync';
import type { Grid, GridSlot } from './grid.svelte';
export type Visual = Omit<Skin, 'images' | 'sounds' | 'animations'> & {
  images: Record<string, string>;
  animations: Record<string, string[]>;
};
type Attempt = 'follow' | 'a' | 'b';
export type SkinChoice = {
  label: string;
  value: string;
  detail?: string;
  scope?: InstalledSkin['source'];
};
type Choice = SkinChoice;
const noChoices: Choice[] = [];
export type Payload =
  | GridUpdate
  | {
      type: 'tracks';
      first: string;
      second?: string;
      own: boolean;
      join?: string;
      secondSource?: string;
      choices: { id: string; label: string; selected: boolean }[];
    }
  | { type: 'inputs'; rows: ReturnType<Session['input']>[] }
  | { type: 'roster'; attempt: Attempt; attempts: Choice[] }
  | { type: 'choices'; choices: Choice[] }
  | { type: 'selection'; source: string; busy: boolean; problem?: string }
  | { type: 'skin'; skin: Visual; second?: boolean }
  | {
      type: 'map';
      map: Beatmap;
      secondMap?: Beatmap | null;
      replay: Replay;
      second: Replay | null;
      background: string;
      partnerIssues?: import('./review').ReplayIssue[];
      issues: import('./review').ReplayIssue[];
    }
  | {
      type: 'tick';
      unlimited?: boolean;
      frameEpoch?: number;
      acceleration: import('./gpu').ReplayAcceleration;
      chartOffset: number;
      secondOffset: number;
      flag: string;
      secondFlag: string;
      scene?: string;
      comparisonView: ComparisonView;
      division: number;
      grade?: string;
      mods: string;
      time: number;
      at: number;
      rate: number;
      end: number;
      ratio: number;
      quality: number;
      colors: [string, string];
      cursorSize: number;
      trails: boolean;
      flyingNotes?: boolean;
      distinctCursors?: boolean;
      genericCatchers?: boolean;
      tintPatterns?: boolean;
      tintMisses?: boolean;
      showHidden: boolean;
      showFlashlight: boolean;
      dim?: number;
      gain: number;
    }
  | { type: 'stop' };
type Action = {
  session: string;
  text?: string;
  type:
    | 'gridSkin'
    | 'gridSize'
    | 'gridAnalysis'
    | 'gridTile'
    | 'gridSearch'
    | 'inputs'
    | 'chooseSecond'
    | 'split'
    | 'detach'
    | 'join'
    | 'search'
    | 'division'
    | 'align'
    | 'swap'
    | 'choose'
    | 'attempt'
    | 'stage'
    | 'grade'
    | 'mods'
    | 'sample'
    | 'hello'
    | 'hidden'
    | 'resume'
    | 'bye'
    | 'toggle'
    | 'step'
    | 'event'
    | 'alive'
    | 'volume'
    | 'seek';
  sample?: string;
  value?: number;
};
export function visual(skin: Skin, prior?: Skin): Visual {
  const { images, animations, sounds: _, ...rest } = skin;
  const keys = new Map(Object.entries(images).map(([name, img]) => [img, name]));
  return {
    ...rest,
    images: Object.fromEntries(
      Object.entries(images).map(([k, v]) => [k, prior?.images[k] === v ? '' : v.src]),
    ),
    animations: Object.fromEntries(
      Object.entries(animations ?? {}).map(([k, frames]) => [
        k,
        frames.map((img) => keys.get(img) ?? ''),
      ]),
    ),
  };
}
export const channelName = (id: string) => 'osu-toolbox.preview.' + id;

export type Slot = {
  grid?: Grid;
  gridCache?: GridPrevious[];
  analysisCache?: Map<string, Replay['frames']>;
  sentGrid?: Grid;
  sentSettings?: string;
  starting?: boolean;
  pair?: Pair;
  inputs?: string[];
  lastInputs?: string[];
  hadInputs?: boolean;
  inputAt?: number;
  lastTracks?: Track[];
  lastFirst?: string;
  lastExtra?: string;
  sentSecondSkin?: Skin;
  token: string;
  busy?: boolean;
  session?: string;
  request?: number;
  hidden?: boolean;
  id: string;
  skin?: Skin;
  source: string;
  gain: number;
  channel: BroadcastChannel;
  alive: number;
  ready: boolean;
  attempt: Attempt;
  sentAttempt?: Attempt;
  sentRoster?: Choice[];
  sentMap?: Beatmap;
  sentReplay?: Replay;
  sentHud?: number;
  sentSecondHud?: number;
  sentSecond?: Replay | null;
  sentSkin?: Skin;
  sentBackground?: string;
  offset?: number;
  last?: number;
  time?: number;
  rate?: number;
};
// Studio and Viewer live in the same host. Only capacity is shared.
export const capacity = $state({ used: 0 });
const maximumPreviews = 10;
export class Linked {
  gridSettings = $derived.by(() =>
    JSON.stringify([
      this.p.hudRevision,
      this.p.inputs,
      this.p.dim,
      this.p.quality,
      this.p.unlimited,
      this.p.frameEpoch,
      this.p.acceleration,
      this.p.cursorSize,
      this.p.trails,
      this.p.flyingNotes,
      this.p.showHidden,
      this.p.showFlashlight,
      this.p.end,
    ]),
  );
  available = $derived(maximumPreviews - capacity.used);
  full = $derived(this.available <= 0);
  slots = $state.raw<Slot[]>([]);
  destination = $state('main');
  target = $state('follow');
  attempts = $derived.by<Choice[]>(() => {
    const { replay, secondary } = this.p;
    return replay && secondary
      ? [
          { value: 'follow', label: 'Follow viewer' },
          { value: 'a', label: 'A · ' + replay.player },
          { value: 'b', label: this.p.secondId + ' · ' + secondary.player },
        ]
      : [];
  });
  main = $state(1);
  other = $state(1);
  windowsOnly = $state(false);
  comparing = $state(false);
  listenTo = $state('current');
  get source() {
    if (this.windowsOnly && this.slots.length) return 'mute';
    return this.comparing && this.p.reference ? this.listenTo : 'current';
  }
  ratio = $state(16 / 9);
  scene = $state<string>();
  grade = $state<string>();
  mods = $state('');
  onStage?: (scene: string) => void;
  onGrade?: (grade: string) => void;
  installed = $state.raw<InstalledSkin[]>([]);
  choices = $derived.by(() => [
    { label: 'Follow current skin', value: 'main' },
    ...(this.p.reference ? [{ label: 'Skin 2', value: 'reference' }] : []),
    ...builtins.map((s, i) => ({ label: s.name, value: 'builtin:' + i })),
    ...this.session.tracks.flatMap((t, index, all) => {
      if (
        !t.skin ||
        t.source === 'main' ||
        t.source === 'reference' ||
        (t.source.startsWith('builtin:') && builtins[Number(t.source.slice(8))]) ||
        this.installed.some((s) => s.id === t.source) ||
        all.findIndex((x) => x.source === t.source) !== index
      )
        return [];
      return [
        {
          label: t.skin.installed?.name ?? t.skin.name,
          value: t.source,
          scope: t.skin.installed?.source,
        },
      ];
    }),
    ...this.installed.map((s) => ({
      label: s.name + ' · osu!' + s.source,
      value: s.id,
      detail: s.author || undefined,
      scope: s.source,
    })),
  ]);
  private skinReads: Promise<unknown> = Promise.resolve();
  private loading = new Map<string, Promise<Skin>>();
  private timer?: number;
  readonly session: Session;
  private skinQuery?: Promise<void>;
  ensureChoices() {
    if (!this.skinQuery)
      this.skinQuery = this.viewer
        .installed()
        .then((data) => {
          this.installed = data.skins;
        })
        .catch(() => {
          this.skinQuery = undefined;
        });
    return this.skinQuery;
  }
  checkingStatus = $state.raw<Replay>();
  async checkStatus(replay: Replay) {
    if (!this.viewer.rankedStatus || this.checkingStatus) return;
    this.checkingStatus = replay;
    let status = 'Unavailable';
    try {
      const result = await this.viewer.rankedStatus(replay.hash);
      if (result) status = result.charAt(0).toUpperCase() + result.slice(1);
    } catch {
      // A failed lookup leaves playback and the retry action available.
    } finally {
      this.checkingStatus = undefined;
    }
    const tracks = this.session.tracks;
    if (!tracks.some((t) => t.replay === replay)) return;
    for (const t of tracks) {
      if (t.replay.hash.toLowerCase() !== replay.hash.toLowerCase()) continue;
      t.replay.rankedStatus = status;
      this.p.updateHud(t.replay);
    }
  }
  constructor(
    readonly p: Player,
    readonly viewer: Viewer,
    enableSession = false,
  ) {
    this.session = new Session(this, enableSession);
    const prepare = performanceQueue(
      viewer,
      (r) => this.session.tracks.some((t) => t.replay === r),
      (r) => p.updateHud(r),
    );
    $effect(() => {
      const tracks = this.session.tracks;
      untrack(() => {
        // Carry a verified status into later comparisons of this exact revision.
        // Performance, score and health always belong to the individual replay.
        for (const { map, replay } of tracks) {
          if (!replay.rankedStatus && replay.hash) {
            const known = tracks.find(
              (t) =>
                t.replay.rankedStatus &&
                t.replay.rankedStatus !== 'Unavailable' &&
                t.replay.hash.toLowerCase() === replay.hash.toLowerCase(),
            );
            if (known) {
              replay.rankedStatus = known.replay.rankedStatus;
              p.updateHud(replay);
            }
          }
          prepare(map, replay);
        }
      });
    });
    $effect(() => {
      const players = [p.replay, p.secondary];
      untrack(() => {
        for (const replay of players) {
          if (replay) void updateFlag(viewer, identity(replay), 'read').catch(() => {});
        }
      });
    });
    $effect(() => {
      const choices = this.choices;
      untrack(() => {
        for (const slot of this.slots)
          if (slot.ready) slot.channel.postMessage({ type: 'choices', choices });
      });
    });
    $effect(() => {
      const base = p.skin,
        reference = p.reference;
      const mix: NonNullable<Player['mix']> = [
        {
          bus: 'main',
          skin: base,
          gain:
            this.source === 'comparison' || this.source === 'mute'
              ? 0
              : this.comparing || this.slots.length
                ? this.main
                : 1,
        },
      ];
      if (reference && this.comparing)
        mix.push({
          bus: 'compare',
          skin: reference,
          gain: this.source === 'comparison' || this.source === 'both' ? this.other : 0,
        });
      const grids = this.session.grids;
      if (grids.windows.length)
        for (const t of this.session.tracks) {
          if (grids.independent(t))
            mix.push({
              bus: 'grid-' + t.id,
              track: t,
              skin: t.skin ?? base,
              gain: grids.gains[t.id] ?? 0,
            });
        }
      for (const slot of this.slots) {
        if (slot.grid) continue;
        if (slot.pair) {
          const t = slot.pair.first;
          mix.push({ bus: slot.id, track: t, skin: t.skin ?? base, gain: slot.gain });
          continue;
        }
        mix.push({
          bus: slot.id,
          second: slot.attempt === 'b' && !!p.secondary,
          skin:
            slot.source === 'reference' ? (reference ?? slot.skin ?? base) : (slot.skin ?? base),
          gain: slot.gain,
        });
      }
      p.mix = mix;
      p.audio.updateMix(mix, p.effects);
    });
    $effect(() => {
      const values = [
        p.map,
        p.secondMap,
        p.secondOffset,
        p.secondSkin,
        p.secondSource,
        p.inputs.layout,
        p.inputs.order,
        p.inputs.mania,
        p.inputs.taiko,
        p.reference,
        p.replay,
        p.hudRevision,
        flagCode(p.replay),
        flagCode(p.secondary),
        p.time,
        p.speed,
        p.playing,
        p.secondary,
        p.layout,
        p.comparisonView,
        p.division,
        p.hideSecond,
        p.skin,
        p.background,
        p.dim,
        p.quality,
        p.unlimited,
        p.frameEpoch,
        p.acceleration,
        this.gridSettings,
        p.distinctCursors,
        p.genericCatchers,
        p.tintPatterns,
        this.session.tintMisses,
        p.trails,
        p.flyingNotes,
        p.showHidden,
        p.showFlashlight,
        p.cursorSize,
        p.colors[0],
        p.colors[1],
        this.ratio,
        this.scene,
        this.grade,
        this.mods,
        this.slots,
      ];
      if (values[0] && this.slots.length) untrack(() => this.sync());
    });
    $effect(() => () => {
      for (const slot of this.slots) this.close(slot.id);
    });
  }
  refresh() {
    this.sync(true);
  }
  private sync(force = false, target?: Slot) {
    const p = this.p,
      now = performance.timeOrigin + performance.now();
    if (!p.map || !p.replay) return;
    for (const slot of this.slots) {
      if ((target && target !== slot) || slot.starting || !slot.ready || slot.hidden) continue;
      if (slot.grid) {
        sendGrid(this, slot as GridSlot, now, force);
        continue;
      }
      const send = (data: Payload) => slot.channel.postMessage(data);
      const pair = slot.pair;
      if (!p.secondary) slot.attempt = 'follow';
      const roster = pair ? noChoices : this.attempts;
      if (slot.sentRoster !== roster || slot.sentAttempt !== slot.attempt) {
        send({ type: 'roster', attempt: slot.attempt, attempts: roster });
        slot.sentRoster = roster;
        slot.sentAttempt = slot.attempt;
      }
      const soloB = !pair && slot.attempt === 'b' && !!p.secondary;
      const replay = pair?.first.replay ?? (soloB ? p.secondary! : p.replay);
      const second = pair
        ? (pair.second?.replay ?? null)
        : slot.attempt === 'follow'
          ? p.visibleSecond
          : null;
      const map = pair?.first.map ?? (soloB && p.secondMap ? p.secondMap : p.map);
      const chartOffset = pair?.first.shift ?? (soloB ? p.secondOffset : 0);
      const secondOffset = pair?.second?.shift ?? (second ? p.secondOffset : 0);
      const background =
        pair?.first.background ?? (replay.hash === p.replay.hash ? p.background : '');
      const changed =
        slot.sentHud !== p.hudVersion(replay) ||
        slot.sentSecondHud !== (second ? p.hudVersion(second) : 0) ||
        slot.sentReplay !== replay ||
        slot.sentMap !== map ||
        slot.sentSecond !== second ||
        slot.sentBackground !== background;
      if (changed) {
        send({
          type: 'map',
          map,
          secondMap: second ? (pair?.second?.map ?? p.secondMap) : null,
          replay,
          second,
          background,
          partnerIssues:
            !this.scene && second && second.mode === replay.mode
              ? reviewIssues(analysisFor(pair?.second?.map ?? p.secondMap ?? map, second)).filter(
                  (m) => m.kind === 'miss',
                )
              : undefined,
          issues: this.scene
            ? []
            : pair
              ? reviewIssues(analysisFor(map, replay))
              : soloB
                ? p.chartMarkers
                : p.markers,
        });
        slot.sentReplay = replay;
        slot.sentHud = p.hudVersion(replay);
        slot.sentSecondHud = second ? p.hudVersion(second) : 0;
        slot.sentMap = map;
        slot.sentSecond = second;
        slot.sentBackground = background;
        if (!second) slot.sentSecondSkin = undefined;
      }
      const skin = pair
        ? (pair.first.skin ?? p.skin)
        : slot.source === 'reference'
          ? (p.reference ?? slot.skin ?? p.skin)
          : (slot.skin ?? p.skin);
      if (slot.sentSkin !== skin) {
        send({ type: 'skin', skin: visual(skin, slot.sentSkin) });
        slot.sentSkin = skin;
      }
      if (second && this.session.enabled) {
        const other = pair?.second?.skin ?? (pair ? p.skin : (p.secondSkin ?? skin));
        if (slot.sentSecondSkin !== other) {
          send({ type: 'skin', second: true, skin: visual(other, slot.sentSecondSkin) });
          slot.sentSecondSkin = other;
        }
      }
      const rate = p.playing ? p.speed : 0;
      if (this.session.enabled) {
        const first = pair?.first.id ?? (soloB ? p.secondId : 'A');
        const extra = pair?.second?.id ?? (second ? p.secondId : undefined);
        const tracks = this.session.tracks;
        const ids = slot.inputs ?? (pair ? [first, extra] : []);
        if (
          force ||
          changed ||
          slot.lastTracks !== tracks ||
          slot.lastInputs !== slot.inputs ||
          slot.lastFirst !== first ||
          slot.lastExtra !== extra
        ) {
          send({
            type: 'tracks',
            first,
            second: extra,
            own: !!pair,
            join: this.session.joinTarget(slot),
            secondSource: extra ? (pair?.second?.source ?? p.secondSource) : undefined,
            choices: tracks.map((t) => ({
              id: t.id,
              label: caption(t),
              selected: ids.includes(t.id),
            })),
          });
          this.selection(slot);
          slot.lastTracks = tracks;
          slot.lastInputs = slot.inputs;
          slot.lastFirst = first;
          slot.lastExtra = extra;
        }
        if (force || changed || !rate || !slot.inputAt || now - slot.inputAt >= 32) {
          const rows = tracks.filter((t) => ids.includes(t.id)).map((t) => this.session.input(t));
          if (rows.length || slot.hadInputs) send({ type: 'inputs', rows });
          slot.hadInputs = !!rows.length;
          slot.inputAt = now;
        }
      }
      if (
        !force &&
        !changed &&
        slot.offset === secondOffset &&
        rate &&
        slot.rate === rate &&
        slot.last &&
        now - slot.last < 80 &&
        Math.abs((slot.time ?? 0) + rate * (now - slot.last) - p.time) < 20
      )
        continue;
      slot.offset = secondOffset;
      slot.last = now;
      slot.time = p.time;
      slot.rate = rate;
      send({
        type: 'tick',
        acceleration: p.acceleration,
        unlimited: p.unlimited,
        frameEpoch: p.frameEpoch,
        chartOffset,
        secondOffset,
        flag: flagCode(replay),
        secondFlag: flagCode(second),
        scene: this.scene,
        grade: this.grade,
        mods: this.mods,
        time: p.time,
        at: now,
        rate,
        end: p.end,
        ratio: this.ratio,
        quality: p.quality,
        comparisonView: pair ? 'split' : p.comparisonView,
        division: pair?.division ?? p.division,
        colors: pair
          ? [pair.first.color, pair.second?.color ?? p.colors[1]]
          : soloB
            ? [p.colors[1], p.colors[0]]
            : [p.colors[0], p.colors[1]],
        cursorSize: p.cursorSize,
        distinctCursors: p.distinctCursors,
        genericCatchers: p.genericCatchers,
        tintPatterns: p.tintPatterns,
        tintMisses: this.session.tintMisses,
        trails: p.trails,
        flyingNotes: p.flyingNotes,
        showHidden: p.showHidden,
        showFlashlight: p.showFlashlight,
        dim: this.scene ? undefined : p.dim,
        gain: slot.gain,
      });
    }
  }
  selectAttempt(id: string, value: string) {
    const slot = this.slots.find((s) => s.id === id);
    if (
      !slot ||
      slot.pair ||
      !this.p.secondary ||
      (value !== 'a' && value !== 'b' && value !== 'follow')
    )
      return;
    slot.attempt = value;
    this.slots = [...this.slots];
    this.p.audio.stopHits();
    this.sync(true);
  }
  volume(id: string, value: number) {
    const slot = this.slots.find((x) => x.id === id);
    if (slot) {
      slot.gain = Math.min(1, Math.max(0, value));
      this.slots = [...this.slots];
      this.sync(true);
    }
  }
  close(id: string) {
    const slot = this.slots.find((x) => x.id === id);
    if (!slot) return;
    if (slot.pair && !slot.starting) {
      for (const track of [slot.pair.first, slot.pair.second])
        if (track?.background) URL.revokeObjectURL(track.background);
    }
    slot.channel.postMessage({ type: 'stop' });
    slot.channel.close();
    void Promise.resolve(this.viewer.closePopout?.(id, slot.token)).catch(() => {
      this.p.problem = 'Close the disconnected preview window manually.';
    });
    this.slots = this.slots.filter((x) => x !== slot);
    capacity.used--;
    if (!this.slots.length) {
      this.windowsOnly = false;
      clearInterval(this.timer);
      this.timer = undefined;
    }
  }
  async open(source: string, pair?: Pair, grid?: Grid) {
    if (this.full) throw Error('Close a preview first. Toolbox supports up to ten popouts.');
    if (!this.viewer.popout) throw Error('This host cannot open preview windows.');
    // Numbers are for display only. The channel and native label include a
    // random token, so a late close cannot affect another session's window.
    const used = new Set(this.slots.map((x) => x.id));
    let number = 1;
    while (used.has(String(number))) number++;
    const id = String(number);
    const token = crypto.randomUUID();
    const slot: Slot = {
      id,
      token,
      grid,
      starting: !!pair,
      pair,
      skin: pair?.first.skin,
      attempt:
        !pair && this.p.secondary && (this.target === 'a' || this.target === 'b')
          ? this.target
          : 'follow',
      source,
      channel: new BroadcastChannel(channelName(id + '-' + token)),
      alive: Date.now(),
      gain: 0,
      ready: false,
    };
    capacity.used++;
    this.slots = [...this.slots, slot];
    slot.channel.onmessage = ({ data }: MessageEvent<Action>) => {
      if (!this.slots.includes(slot) || !data.session) return;
      if (data.type === 'hello') slot.session = data.session;
      if (slot.session !== data.session) return;
      slot.alive = Date.now();
      switch (data.type) {
        case 'hello':
          slot.hidden = false;
          slot.ready = true;
          slot.channel.postMessage({ type: 'choices', choices: this.choices });
          this.selection(slot);
          slot.gridCache = undefined;
          slot.analysisCache = undefined;
          slot.sentRoster = undefined;
          slot.sentMap = undefined;
          slot.sentSkin = undefined;
          slot.sentSecondSkin = undefined;
          this.sync(true, slot);
          break;
        case 'hidden':
          slot.hidden = true;
          break;
        case 'resume':
          slot.hidden = false;
          this.sync(true, slot);
          break;
        case 'bye':
          this.close(id);
          break;
        case 'sample': {
          if (
            slot.gain &&
            typeof data.sample === 'string' &&
            /^[a-z0-9-]{1,80}$/i.test(data.sample)
          ) {
            const skin =
              slot.source === 'reference'
                ? (this.p.reference ?? slot.skin ?? this.p.skin)
                : (slot.skin ?? this.p.skin);
            this.p.audio.menu(slot.id, skin.sounds[data.sample]);
          }
          break;
        }
        case 'gridAnalysis':
        case 'gridSize':
        case 'gridTile':
        case 'gridSkin':
        case 'gridSearch': {
          if (!slot.grid || !this.session.enabled) break;
          const win = slot as GridSlot;
          const grids = this.session.grids;
          if (data.type === 'gridAnalysis') {
            if (win.grid.compare && win.grid.count === 2) {
              win.grid = { ...win.grid, analysis: data.value === 1 };
              this.sync(true, slot);
            }
            break;
          }
          if (data.type === 'gridSize') {
            grids.resize(win, data.text ?? '');
            break;
          }
          const i = data.value ?? -1;
          if (!Number.isInteger(i) || i < 0 || i >= slot.grid.count) break;
          if (data.type === 'gridTile') grids.assign(win, i, data.text ?? '');
          if (data.type === 'gridSearch') grids.search(win, i);
          if (data.type === 'gridSkin') {
            const track = this.session.find(slot.grid.ids[i]!);
            if (track && data.text) void this.session.choose(track, data.text, true);
          }
          break;
        }
        case 'inputs':
        case 'align':
        case 'swap':
        case 'join':
        case 'detach':
        case 'split':
        case 'search':
        case 'division':
        case 'chooseSecond': {
          const group = slot.pair,
            session = this.session;
          if (!session.enabled) break;
          if (data.type === 'inputs') {
            session.setInputs(slot, (data.text ?? '').split(','));
            break;
          }
          if (data.type === 'chooseSecond') {
            const t = group?.second ?? (!group ? session.secondary : undefined);
            if (t && data.text) void session.choose(t, data.text);
            break;
          }
          if (!group) break;
          if (data.type === 'align' || data.type === 'search') {
            const t =
              group.first.id === data.text
                ? group.first
                : group.second?.id === data.text
                  ? group.second
                  : null;
            if (t) {
              if (data.type === 'search') session.openSearch(t.id);
              else void session.align(t);
            }
          }
          if (data.type === 'division' && Number.isFinite(Number(data.text))) {
            group.division = Math.max(0.3, Math.min(0.7, Number(data.text)));
            session.changed();
          }
          if (data.type === 'split' && !group.second) session.openSearch('', group.first.id);
          if (data.type === 'detach' && group.second) session.detach(group.second.id);
          if (data.type === 'swap') session.swap(slot);
          if (data.type === 'join') session.join(slot);
          break;
        }
        case 'attempt':
          if (typeof data.text === 'string') this.selectAttempt(id, data.text);
          break;
        case 'choose':
          if (typeof data.text === 'string' && this.choices.some((c) => c.value === data.text)) {
            void this.change(slot.id, data.text).catch(() => {}); // change reports failures to the originating window.
          } else this.selection(slot, 'That skin is no longer available.');
          break;
        case 'stage':
          if (typeof data.text === 'string') this.onStage?.(data.text);
          break;
        case 'grade':
          if (typeof data.text === 'string') this.onGrade?.(data.text);
          break;
        case 'mods':
          if (typeof data.text === 'string' && /^[a-z0-9,-]{0,320}$/.test(data.text))
            this.mods = data.text;
          break;
        case 'toggle':
          this.p.toggle();
          break;
        case 'step':
          if (data.value === 1 || data.value === -1) {
            if (slot.pair) {
              const t = slot.pair.first;
              this.p.pause();
              this.p.seek(stepTime(t.replay, this.p.time + t.shift, data.value) - t.shift);
            } else this.p.step(data.value, slot.attempt);
          }
          break;
        case 'event':
          if (data.value !== 1 && data.value !== -1) break;
          if (slot.pair) {
            const t = slot.pair.first;
            const event = adjacentIssue(
              reviewIssues(analysisFor(t.map, t.replay)),
              this.p.time + t.shift,
              data.value,
            );
            if (event) this.p.seek(event.time - t.shift);
          } else if (slot.attempt === 'b' && this.p.secondary) {
            const event = adjacentIssue(this.p.secondMarkers, this.p.time, data.value);
            if (event) this.p.seek(event.time);
          } else this.p.moveEvent(data.value);
          break;
        case 'seek':
          if (Number.isFinite(data.value)) this.p.seek(data.value!);
          break;
        case 'volume':
          if (Number.isFinite(data.value)) this.volume(id, data.value!);
          break;
      }
    };
    try {
      await this.viewer.popout(id, token);
      if (!this.slots.includes(slot)) return;
      if (!this.timer)
        this.timer = window.setInterval(() => {
          for (const x of this.slots)
            if (!x.hidden && Date.now() - x.alive > (x.ready ? 120000 : 15000)) {
              if (!x.ready) this.p.problem = 'The preview window could not connect.';
              this.close(x.id);
            }
        }, 3000);
      if (!pair && !grid) await this.change(id, source);
      return slot;
    } catch (error) {
      if (this.slots.includes(slot)) this.close(id);
      throw error;
    }
  }
  private selection(slot: Slot, problem?: string) {
    if (slot.ready && this.slots.includes(slot))
      slot.channel.postMessage({
        type: 'selection',
        source: slot.source,
        busy: !!slot.busy,
        problem,
      });
  }
  async resolveSkin(source: string, art?: import('./model').OverlayArt) {
    if (source === 'main') return undefined;
    if (source === 'reference' && this.p.reference) return this.p.reference;
    if (source.startsWith('builtin:')) {
      const skin = builtins[Number(source.slice(8))];
      if (skin) return { ...skin, client: 'stable' as const };
    }
    // Only resolve installation IDs from the host's current approved catalog.
    const restored = this.session.tracks.find(
      (t) => t.source === source && t.skin && (!t.skin.overlayArt || t.skin.overlayArt === art),
    )?.skin;
    if (restored) return restored;
    const installed = this.installed.find((s) => s.id === source);
    if (!installed) throw Error('That skin is no longer available.');
    const cached = this.slots.find(
      (s) => s.source === source && s.skin && !s.skin.overlayArt,
    )?.skin;
    if (cached) return cached;
    const key = JSON.stringify([source, art]);
    let task = this.loading.get(key);
    if (!task) {
      const read = this.skinReads.then(() => this.viewer.installedSkin(installed.id, art));
      this.skinReads = read.catch(() => undefined);
      task = read
        .then(async (files) => {
          if (!art) return this.p.decodeSkin({ files, installed });
          const base = Object.keys(files).length
            ? await this.p.decodeSkin({ files, installed }, art)
            : { ...builtins[0]!, installed, name: installed.name };
          return { ...base, overlayArt: art };
        })
        .finally(() => this.loading.delete(key));
      this.loading.set(key, task);
    }
    return task;
  }
  async change(id: string, source: string) {
    const slot = this.slots.find((x) => x.id === id);
    if (!slot) return;
    const request = (slot.request = (slot.request ?? 0) + 1);
    slot.busy = true;
    this.selection(slot);
    try {
      const skin = await this.resolveSkin(source);
      if (!this.slots.includes(slot) || request !== slot.request) return;
      slot.source = source;
      slot.skin = skin;
      if (slot.pair) {
        this.p.rememberSkin(slot.pair.first.replay.mode, source, skin);
        slot.pair.first.skin = skin;
        slot.pair.first.source = source;
      }
      this.slots = [...this.slots];
      this.sync(true);
      slot.busy = false;
      this.selection(slot);
    } catch (error) {
      if (!this.slots.includes(slot) || request !== slot.request) return;
      slot.busy = false;
      this.selection(slot, message(error));
      throw error;
    }
  }
}
