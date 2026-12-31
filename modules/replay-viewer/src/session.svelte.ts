import { Grids } from './grid.svelte';
import { builtins } from './skin';
import { untrack } from 'svelte';
import { alignment, type Alignment } from './alignment';
import type { Linked, Slot } from './linked.svelte';
import type { Comparison } from './player.svelte';
import { message, save, stored } from './player.svelte';
import { modes, adjacentIssue, analysisFor, reviewIssues, nearby } from './review';
import type { Skin } from './model';
import { lights } from './input-display';
import { flagCode, identity, updateFlag } from './flags';

export type Track = Comparison & {
  id: string;
  color: string;
  source: string;
  skin?: Skin;
  background?: string;
};
export type Pair = { first: Track; second?: Track; division: number; returnTo?: string };
// Track only the mutable presentation. Large maps, frames and decoded audio
// stay unproxied and can be shared by reference with the renderer and mixer.
class WindowTrack implements Track {
  readonly id: string;
  readonly replay: Track['replay'];
  readonly map: Track['map'];
  readonly same: boolean;
  shift = $state(0);
  color = $state('');
  source = $state('');
  skin = $state.raw<Skin>();
  background = $state<string>();
  constructor(t: Track) {
    this.id = t.id;
    this.replay = t.replay;
    this.map = t.map;
    this.same = t.same;
    this.shift = t.shift;
    this.color = t.color;
    this.source = t.source;
    this.skin = t.skin;
  }
}
export const caption = (t: Track) =>
  t.id + ' · ' + t.replay.player + ' · ' + modes[t.replay.mode] + ' · ' + t.map.version;
export const offsetText = (n: number) => (n > 0 ? '+' : '') + Math.round(n) + ' ms';
const pairTracks = (pair: Pair) => (pair.second ? [pair.first, pair.second] : [pair.first]);
const palette = [
  '#ffd368',
  '#63e8fc',
  '#c8a6ff',
  '#88e1aa',
  '#ffa891',
  '#fa91cd',
  '#99adff',
  '#b5e96c',
  '#ff7777',
  '#41d9b2',
];
// Track identity is independent of the native window number. Split/rejoin moves
// references without copying a replay or decoding its audio again.
export class Session {
  readonly grids: Grids;
  constructor(
    readonly links: Linked,
    readonly enabled: boolean,
  ) {
    this.grids = new Grids(links);
    if (!enabled) return;
    const p = links.p;
    const initialized = new WeakSet<Track['replay']>();
    $effect(() => {
      const tracks = this.tracks;
      void this.grids.windows;
      untrack(() => {
        this.grids.prune();
        for (const t of tracks) {
          if (initialized.has(t.replay)) continue;
          initialized.add(t.replay);
          if (t.id !== 'A' && t.source === 'main' && !t.skin) void this.restoreSkin(t);
        }
      });
    });
    $effect(() => {
      const t = this.secondary;
      if (t?.skin?.overlayArt && !this.scope(t)) void untrack(() => this.completeSkin(t));
    });
    p.onCompare = (track) => this.accept(track);
    p.onReset = () => this.reset();
    p.onSwap = (shift) => {
      for (const t of this.remote) t.shift -= shift;
      this.changed();
    };
    $effect(() => {
      const tracks = this.remote;
      const end = Math.max(0, ...tracks.map((t) => (t.replay.frames.at(-1)?.[0] ?? 0) - t.shift));
      untrack(() => {
        const old = p.end;
        p.linkedEnd = end;
        p.reconcileDuration(old);
      });
    });
    $effect(() => {
      const tracks = this.remote;
      untrack(() => {
        for (const t of tracks)
          if (!this.flagged.has(t.replay)) {
            this.flagged.add(t.replay);
            void updateFlag(links.viewer, identity(t.replay), 'read').catch(() => {});
          }
      });
    });
    $effect(() => {
      for (const t of this.remote) {
        flagCode(t.replay);
      }
      untrack(() => links.refresh());
    });
  }
  private flagged = new WeakSet<object>();
  get p() {
    return this.links.p;
  }
  rooms = $derived.by(() =>
    this.links.slots.filter((s): s is Slot & { pair: Pair } => !!s.pair && !s.starting),
  );
  remote = $derived.by(() => [
    ...this.rooms.flatMap((s) => pairTracks(s.pair)),
    ...this.grids.owned,
  ]);
  primary = $derived.by<Track | undefined>(() => {
    const p = this.p;
    if (p.map && p.replay)
      return {
        id: 'A',
        replay: p.replay,
        map: p.map,
        same: true,
        shift: 0,
        color: p.colors[0],
        skin: p.skin,
        source:
          p.skin.installed?.id ??
          (Number(p.skinId) < builtins.length ? 'builtin:' + p.skinId : 'archive:' + p.replay.mode),
        background: p.background,
      };
  });
  secondary = $derived.by<Track | undefined>(() => {
    const p = this.p;
    if (p.secondary && p.map)
      return {
        id: p.secondId,
        replay: p.secondary,
        map: p.secondMap ?? p.map,
        shift: p.secondOffset,
        same: p.sameTrack,
        color: p.colors[1],
        source: p.secondSource,
        skin: p.secondSkin,
      };
  });
  tracks = $derived([this.primary, this.secondary, ...this.remote].filter((t): t is Track => !!t));
  partnerMisses = $state(stored<boolean>('partnerMisses', false) === true);
  tintMisses = $state(stored<boolean>('tintMisses', false) === true);
  hiddenMisses = $state<Record<string, boolean>>(
    Object.fromEntries(
      Object.entries(stored<Record<string, boolean>>('hiddenMisses', {})).filter(
        ([key, value]) => /^[A-J]$/.test(key) && value === true,
      ),
    ),
  );
  timelineTracks = $derived(this.tracks.filter((t) => t.replay.mode === this.primary?.replay.mode));
  taikoStack = $derived.by(() => {
    if (
      this.primary?.replay.mode !== 1 ||
      this.p.layout !== 'compare' ||
      (this.p.visibleSecond && this.p.visibleSecond.mode !== 1)
    )
      return;
    const tracks = this.timelineTracks.filter(
      (t) => t !== this.secondary || !!this.p.visibleSecond,
    );
    if (tracks.some((t) => this.remote.includes(t))) return tracks;
  });
  timeline = $derived.by(() => {
    const p = this.p;
    if (
      this.timelineTracks.length < 2 ||
      p.layout !== 'compare' ||
      (!this.partnerMisses && !this.tintMisses)
    )
      return p.markers;
    return this.timelineTracks
      .flatMap((t) => {
        const local = t.id === 'A';
        if (!local && !this.partnerMisses) return [];
        const events = local ? p.markers : reviewIssues(analysisFor(t.map, t.replay));
        return events.flatMap((m) => {
          if (m.kind === 'break') return local ? [m] : [];
          const time = m.time - t.shift;
          if (time < 0 || time > p.end || (this.partnerMisses && this.hiddenMisses[t.id]))
            return [];
          return [
            {
              ...m,
              time,
              name: m.name + ' · ' + t.id + ' · ' + t.replay.player,
              color: this.tintMisses ? t.color : undefined,
            },
          ];
        });
      })
      .sort((a, b) => a.time - b.time);
  });
  timelineIndex = $derived(
    this.timeline === this.p.markers
      ? this.p.active
      : Math.min(nearby(this.timeline, this.p.time - 0.001), this.timeline.length - 1),
  );
  moveTimeline(direction: number, missesOnly = false) {
    if (this.timeline === this.p.markers) return this.p.moveEvent(direction, missesOnly);
    const event = adjacentIssue(
      missesOnly ? this.timeline.filter((m) => m.kind === 'miss') : this.timeline,
      this.p.time,
      direction,
    );
    if (event) this.p.seek(event.time);
  }
  jumpTimeline(i: number) {
    if (this.timeline === this.p.markers) this.p.jump(i);
    else if (this.timeline[i]) this.p.seek(this.timeline[i]!.time);
  }
  full = $derived(this.tracks.length >= 10);
  collapsed = $state(stored<boolean>('rosterCollapsed', false) === true);
  toggleRoster() {
    this.collapsed = !this.collapsed;
    save('rosterCollapsed', this.collapsed);
  }
  next = $derived.by(() => {
    let code = 66;
    while (this.tracks.some((t) => t.id === String.fromCharCode(code))) code++;
    return String.fromCharCode(code);
  });
  focus = $state('A');
  selected = $derived(this.find(this.focus) ?? this.primary);
  current = $derived(this.selected && this.room(this.selected.id));
  placement = $state('auto');
  replacing = $state('');
  private before = 'viewer';
  private epoch = 0;
  private work = new Map<string, number>();
  private serial = 0;
  busy = $state(false);
  adjusting = $state.raw<{ track: Track; waves: Alignment }>();
  get target() {
    return this.replacing || this.next;
  }
  find(id: string) {
    return this.tracks.find((t) => t.id === id);
  }
  room(id: string) {
    return this.rooms.find((r) => r.pair.first.id === id || r.pair.second?.id === id);
  }
  slotsFor(id: string) {
    const extra = this.grids.owned.find((t) => t.id === id);
    if (extra) return [extra];
    const room = this.room(id);
    return room
      ? pairTracks(room.pair)
      : this.tracks.filter((t) => !this.room(t.id) && !this.grids.isExtra(t));
  }
  changed() {
    this.links.slots = [...this.links.slots];
    this.p.audio.stopHits();
    this.links.refresh();
  }
  private staged = new Set<Slot>();
  async demonstrate(plays: Comparison[], valid: () => boolean) {
    const primary = plays[0];
    if (!primary || plays.length !== 4 || this.links.available < 3 || this.busy || this.p.pending)
      throw Error('Close other previews to make room for three linked windows.');
    this.busy = true;
    const opened: Slot[] = [];
    let committed = false;
    try {
      for (const [i, play] of plays.slice(1).entries()) {
        const id = String.fromCharCode(66 + i);
        const first = new WindowTrack({
          ...play,
          id,
          source: 'main',
          color: this.p.slotColor(id, palette[i + 1]!),
        });
        const slot = await this.links.open('main', { first, division: 0.5 });
        if (!slot) throw Error('A demonstration window was closed.');
        opened.push(slot);
        if (!valid()) return;
      }
      const deadline = Date.now() + 12000;
      while (!opened.every((w) => w.ready)) {
        if (!valid()) return;
        if (Date.now() > deadline || opened.some((w) => !this.links.slots.includes(w)))
          throw Error('A demonstration window could not connect. Try again.');
        await new Promise((resolve) => setTimeout(resolve, 50));
      }
      if (!valid() || opened.some((w) => !this.links.slots.includes(w))) return;
      this.staged = new Set(opened);
      await this.p.load(async () => ({ beatmap: primary.map, replay: primary.replay }));
      if (this.p.problem || this.p.replay?.hash !== primary.replay.hash)
        throw Error(this.p.problem || 'The active replay changed.');
      for (const slot of opened) {
        slot.starting = false;
        void this.background(slot.pair!.first);
      }
      this.p.layout = 'compare';
      this.focus = 'A';
      committed = true;
      this.changed();
    } finally {
      this.staged.clear();
      if (!committed)
        for (const slot of opened) if (this.links.slots.includes(slot)) this.links.close(slot.id);
      this.busy = false;
    }
  }
  skinSearch = $state({ query: '', source: '' });
  reset() {
    this.skinSearch = { query: '', source: '' };
    this.p.colors[1] = this.p.slotColor('B', '#63e8fc');
    this.epoch++;
    this.grids.reset();
    this.adjusting = undefined;
    this.work.clear();
    this.busy = false;
    for (const s of this.links.slots) if (s.pair && !this.staged.has(s)) this.links.close(s.id);
    this.focus = 'A';
    this.replacing = '';
    this.placement = 'auto';
    this.p.secondId = 'B';
    this.p.flexibleSearch = false;
    for (const s of this.links.slots) s.inputs = undefined;
  }
  get groups() {
    return [this.primary, ...this.rooms.map((r) => r.pair.first)].filter((x): x is Track => !!x);
  }
  search(id: string) {
    if (id === 'A') {
      if (this.p.searchB) this.cancelSearch();
      this.p.page = 'recent';
      return;
    }
    this.openSearch(id);
  }
  get destinations() {
    const options = [{ value: 'auto', label: 'Same mode together · others pop out' }];
    if (this.links.viewer.popout) options.push({ value: 'window', label: 'Separate window' });
    if (!this.secondary) options.push({ value: 'A', label: 'Split with A' });
    for (const r of this.rooms)
      if (!r.pair.second)
        options.push({ value: r.pair.first.id, label: 'Split with ' + caption(r.pair.first) });
    return [...options, ...this.grids.placements];
  }
  openSearch(replace = '', placement = 'auto') {
    const p = this.p;
    if (p.pending || this.busy || (!replace && this.full)) return;
    p.cancelAlignment();
    this.adjusting = undefined;
    if (!p.searchB) this.before = p.page;
    this.replacing = replace;
    this.placement = placement;
    p.flexibleSearch = true;
    p.problem = '';
    p.searchB = true;
    void this.links.ensureChoices();
  }
  cancelSearch() {
    if (this.p.pending) this.p.cancel();
    this.p.searchB = false;
    this.p.cancelAlignment();
    this.p.problem = '';
    this.p.flexibleSearch = false;
    this.replacing = '';
    this.placement = 'auto';
  }
  private route(mode: number | null) {
    if (this.replacing) return 'replace';
    if (this.placement !== 'auto') return this.placement;
    if (!this.secondary && (!this.links.viewer.popout || mode === this.primary?.replay.mode))
      return 'A';
    const room = this.rooms.find((s) => !s.pair.second && s.pair.first.replay.mode === mode);
    return room?.pair.first.id ?? 'window';
  }
  action(mode: number | null) {
    const target = this.route(mode);
    if (target.startsWith('grid/')) return 'Add ' + this.target + ' to grid';
    return target === 'replace'
      ? 'Use as ' + this.target
      : target === 'window'
        ? 'Pop out ' + this.target
        : 'Split with ' + target;
  }
  private done(id: string) {
    const p = this.p;
    const manager = p.searchB && this.before === 'windows';
    this.focus = id;
    this.cancelSearch();
    p.layout = 'compare';
    p.page = manager ? 'windows' : 'viewer';
    this.changed();
  }
  private accept(data: Comparison) {
    const p = this.p;
    const target = p.searchB ? this.route(data.replay.mode) : 'A';
    const id = p.searchB ? this.target : (this.secondary?.id ?? this.next);
    const old = this.find(id);

    const sameMode = old?.replay.mode === data.replay.mode;
    const t: Track = {
      ...data,
      id,
      color: old?.color ?? this.p.slotColor(id, palette[(id.charCodeAt(0) - 65) % palette.length]!),
      skin: sameMode ? old.skin : undefined,
      source: sameMode ? old.source : 'main',
    };
    const fail = (reason: string) => {
      p.problem = reason;
      p.cancelAlignment();
      return true;
    };
    if (!old && this.full) return fail('Remove a replay before adding another.');
    if (target === 'replace' && !old)
      return fail('That replay was closed. Choose another destination.');
    if (target.startsWith('grid/') || (old && this.grids.isExtra(old))) {
      const entry = new WindowTrack(t);
      if (target.startsWith('grid/')) {
        if (!this.grids.add(entry, target)) return fail('This grid tile is no longer available.');
      } else this.grids.owned = this.grids.owned.map((x) => (x === old ? entry : x));
      void this.background(entry, old);
      this.done(id);
      this.focus = 'A';
      p.page = 'windows';
      return true;
    }
    if (target === 'window') {
      if (!this.links.viewer.popout || this.links.full)
        return fail('Close a linked window or select a split first.');
      p.cancelAlignment();
      void this.create(t);
      return true;
    }
    const room = this.room(target === 'replace' ? id : target);
    if (room) {
      const pair = room.pair;
      const entry = new WindowTrack(t);
      if (target === 'replace') {
        if (pair.first.id === id) pair.first = entry;
        else pair.second = entry;
      } else if (!pair.second) {
        pair.second = entry;
        if (room.inputs && !room.inputs.includes(id)) room.inputs = [...room.inputs, id];
      } else return fail('That window already has two plays.');
      void this.background(entry, old);
      this.done(id);
      return true;
    }
    if (target !== 'A' && target !== 'replace') return fail('The target window was closed.');
    if (target === 'A' && p.searchB && this.secondary)
      return fail('The main split is in use. Choose another window.');
    p.secondId = id;
    p.colors[1] = t.color;
    p.secondSource = t.source;
    p.secondSkin = t.skin;
    if (this.placement === 'A') p.comparisonView = 'split';
    else if (p.secondMap || !p.secondary) p.comparisonView = p.preferredView(data.replay.mode);
    const sameMap = data.map === p.map && data.replay.mode === p.replay?.mode;
    const manager = p.searchB && this.before === 'windows';
    p.showPair(data.replay, sameMap ? null : data.map, data.shift, data.same);
    this.focus = id;
    this.placement = 'auto';
    this.replacing = '';
    p.flexibleSearch = false;
    if (manager) p.page = 'windows';
    return true;
  }
  private async background(t: Track, old?: Track) {
    if (old?.background) URL.revokeObjectURL(old.background);
    if (t.replay.hash === this.p.replay?.hash) return;
    try {
      const data = await this.links.viewer.media(t.replay.hash, 'background');
      if (data.byteLength && this.remote.includes(t)) {
        t.background = URL.createObjectURL(new Blob([data]));
        this.links.refresh();
      }
    } catch {
      /* A recording without artwork is still playable. */
    }
  }
  private async create(t: Track, returnTo?: string) {
    if (this.busy) return;
    const token = this.epoch;
    this.busy = true;
    try {
      // Reserve capacity while the native window opens. Publish the track
      // only once its old split has let go of it, even on a slow handshake.
      const first = t instanceof WindowTrack ? t : new WindowTrack(t);
      const slot = await this.links.open(t.source, { first, division: 0.5, returnTo });
      if (!slot || token !== this.epoch) return;
      if (returnTo === 'A' && this.p.secondary === t.replay) this.p.removeSecond();
      else if (returnTo) {
        const old = this.rooms.find((s) => s.pair.second === t);
        if (old) old.pair.second = undefined;
      }
      slot.starting = false;
      if (!first.background) void this.background(first);
      this.done(t.id);
    } catch (e) {
      if (token === this.epoch) this.p.problem = message(e);
    } finally {
      if (token === this.epoch) this.busy = false;
    }
  }
  async detach(id: string) {
    const initial = this.find(id);
    if (initial?.skin?.overlayArt && !(await this.completeSkin(initial))) return;
    const track = this.find(id),
      room = this.room(id);
    if (!track || this.busy || this.p.pending || this.p.searchB) return;
    if (room?.pair.second === track || this.secondary === track)
      void this.create(track, room?.pair.first.id ?? 'A');
  }
  joinTarget(s: Slot) {
    if (!s.pair || s.pair.second) return;
    const { first, returnTo } = s.pair;
    const candidates = this.rooms.filter((r) => r !== s && !r.pair.second);
    if (returnTo === 'A' && !this.secondary) return 'A';
    return (
      candidates.find((r) => r.pair.first.id === returnTo)?.pair.first.id ??
      candidates.find((r) => r.pair.first.replay.mode === first.replay.mode)?.pair.first.id ??
      (!this.secondary ? 'A' : undefined)
    );
  }
  join(s: Slot, into = this.joinTarget(s)) {
    if (!s.pair || s.pair.second || !into || this.busy) return;
    const t = s.pair.first;
    const room = this.rooms.find((r) => r !== s && r.pair.first.id === into);
    if (into === 'A' && !this.secondary) {
      if (t.background) URL.revokeObjectURL(t.background);
      this.p.secondId = t.id;
      this.p.colors[1] = t.color;
      this.p.secondSkin = t.skin;
      this.p.secondSource = t.source;
      this.p.showPair(t.replay, t.map, t.shift, t.same);
    } else if (room && !room.pair.second) {
      room.pair.second = t;
      if (room.inputs && !room.inputs.includes(t.id)) room.inputs = [...room.inputs, t.id];
    } else return;
    s.pair = undefined;
    this.links.close(s.id);
    this.focus = t.id;
    this.changed();
  }
  swap(s: Slot) {
    if (!s.pair?.second) return;
    [s.pair.first, s.pair.second] = [s.pair.second, s.pair.first];
    s.source = s.pair.first.source;
    s.skin = s.pair.first.skin;
    this.changed();
  }
  remove(t: Track) {
    if (t.id === 'A' || this.busy) return;
    if (this.grids.isExtra(t)) {
      for (const w of this.grids.windows)
        w.grid = { ...w.grid, ids: w.grid.ids.map((id) => (id === t.id ? '' : id)) };
      this.grids.prune();
      this.grids.changed();
      this.focus = 'A';
      return;
    }
    const s = this.room(t.id);
    if (!s) {
      if (t === this.secondary) this.p.removeSecond();
    } else if (!s.pair.second) this.links.close(s.id);
    else {
      if (s.pair.first === t) this.swap(s);
      if (t.background) URL.revokeObjectURL(t.background);
      s.pair.second = undefined;
      this.changed();
    }
    this.focus = 'A';
  }
  private async restoreSkin(t: Track) {
    const req = ++this.serial;
    this.work.set(t.id, req);
    try {
      const skin = await this.p.modeSkin(t.replay.mode);
      const current = this.find(t.id);
      if (
        !skin ||
        this.work.get(t.id) !== req ||
        current?.replay !== t.replay ||
        current.source !== 'main' ||
        current.skin
      )
        return;
      const index = builtins.indexOf(skin);
      const source =
        skin.installed?.id ?? (index < 0 ? 'archive:' + t.replay.mode : 'builtin:' + index);
      this.applySkin(current, source, skin, true);
    } catch (e) {
      if (this.work.get(t.id) === req && this.find(t.id)?.replay === t.replay)
        this.p.problem = message(e);
    }
  }
  private scope(t: Track) {
    if (
      t !== this.secondary ||
      this.p.secondMap ||
      this.p.comparisonView !== 'overlay' ||
      this.grids.windows.some((w) => w.grid.ids.includes(t.id)) ||
      this.links.slots.some((w) => !w.pair && !w.grid && w.attempt === 'b')
    )
      return;
    return t.replay.mode === 0 ? 'cursor' : t.replay.mode === 2 ? 'catcher' : undefined;
  }
  private async completeSkin(t: Track) {
    const req = ++this.serial;
    this.work.set(t.id, req);
    try {
      const skin = await this.links.resolveSkin(t.source);
      if (
        this.work.get(t.id) !== req ||
        this.secondary?.replay !== t.replay ||
        this.p.secondSkin !== t.skin
      )
        return false;
      this.applySkin(t, t.source, skin, true);
      return true;
    } catch (e) {
      if (this.work.get(t.id) === req && this.p.secondSkin === t.skin) {
        this.p.secondSkin = undefined;
        this.p.secondSource = 'main';
        this.p.problem = message(e);
      }
      return false;
    }
  }
  async swapMain() {
    const t = this.secondary;
    if (t?.skin?.overlayArt && !(await this.completeSkin(t))) return;
    this.p.swap();
  }
  async choose(t: Track, source: string, fromGrid = false) {
    if (!this.links.choices.some((c) => c.value === source)) return;
    const req = ++this.serial;
    this.work.set(t.id, req);
    try {
      if (t.id === 'A') {
        if (source.startsWith('builtin:')) this.p.selectSkin(source.slice(8));
        else if (source.startsWith('archive:')) {
          const skin = await this.links.resolveSkin(source);
          if (skin && this.primary?.replay === t.replay && this.work.get(t.id) === req) {
            this.p.skins = [...builtins, skin];
            this.p.selectSkin(String(builtins.length));
            this.p.rememberSkin(t.replay.mode, source, skin);
          }
        } else {
          const skin = this.links.installed.find((s) => s.id === source);
          if (skin) await this.p.importSkin(() => this.links.viewer.installedSkin(skin.id), skin);
        }
        return;
      }
      const skin = await this.links.resolveSkin(source, this.scope(t));
      if (this.work.get(t.id) !== req || this.find(t.id)?.replay !== t.replay) return;
      this.p.rememberSkin(t.replay.mode, source, skin);
      this.applySkin(t, source, skin, fromGrid);
    } catch (e) {
      this.p.problem = message(e);
    }
  }
  private applySkin(t: Track, source: string, skin: Skin | undefined, fromGrid: boolean) {
    const room = this.room(t.id);
    if (room || this.grids.isExtra(t)) {
      t.source = source;
      t.skin = skin;
      if (room?.pair.first === t) {
        room.source = source;
        room.skin = skin;
      }
    } else {
      this.p.secondSkin = skin;
      this.p.secondSource = source;
      if (!fromGrid && this.p.secondMap) this.p.comparisonView = 'split';
    }
    this.grids.changed();
  }
  setColor(t: Track, color: string) {
    if (this.room(t.id) || this.grids.isExtra(t)) {
      save('slotColor.' + t.id, color);
      if (t.id === 'B' && !this.secondary) this.p.colors[1] = color;
      t.color = color;
      this.changed();
    } else this.p.colors[t.id === 'A' ? 0 : 1] = color;
  }
  async align(t: Track) {
    const primary = this.primary;
    if (!primary || t.id === 'A' || this.busy) return;
    const token = this.epoch;
    this.busy = true;
    try {
      const waves = await alignment(
        this.links.viewer,
        [primary.replay.hash, t.replay.hash],
        [primary.map, t.map],
        t.same,
        () => this.epoch === token,
      );
      if (token === this.epoch && this.find(t.id)?.replay === t.replay)
        this.adjusting = { track: t, waves };
    } catch (e) {
      this.p.problem = message(e);
    } finally {
      if (token === this.epoch) this.busy = false;
    }
  }
  apply(value: number) {
    const t = this.adjusting?.track;
    this.adjusting = undefined;
    if (!t || this.find(t.id)?.replay !== t.replay || !Number.isFinite(value)) return;
    const shift = Math.max(-3600000, Math.min(3600000, Math.round(value)));
    if (this.room(t.id) || this.grids.isExtra(t)) t.shift = shift;
    else {
      const old = this.p.end;
      this.p.secondOffset = shift;
      this.p.reconcileDuration(old);
    }
    this.changed();
  }
  input(t: Track) {
    const p = this.p,
      time = p.time + t.shift;
    return {
      id: t.id,
      label: caption(t),
      time,
      auto: !!t.replay.auto,
      paired: t.replay.mode === 1 && p.inputs.layout === 'drums',
      items: lights(t.replay, t.map, time, t.skin ?? p.skin, p.inputs),
    };
  }
  setInputs(s: Slot, ids: string[]) {
    s.inputs = this.tracks.filter((t) => ids.includes(t.id)).map((t) => t.id);
    this.changed();
  }
}
