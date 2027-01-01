import type { Slot, Linked } from './linked.svelte';
import type { Track } from './session.svelte';
import { caption } from './session.svelte';

export type Grid = { count: 2 | 4; ids: string[]; compare?: boolean; analysis?: boolean };
export type GridSlot = Slot & { grid: Grid };
export const layoutOptions = [
  { label: 'Compare', value: 'compare' },
  { label: 'Side by side', value: '2' },
  { label: 'Four games', value: '4' },
];
export function firstTiles(tracks: Track[]) {
  // Prefer a different ruleset per cell. A split within another window must
  // not crowd out the fourth mode. Also support comparing four of one mode.
  const sorted = [...tracks].sort((a, b) => a.id.localeCompare(b.id));
  const unique = sorted.filter(
    (t, i) => sorted.findIndex((x) => x.replay.mode === t.replay.mode) === i,
  );
  const picks = [...unique, ...sorted.filter((t) => !unique.includes(t))];
  return Array.from({ length: 4 }, (_, i) => picks[i]?.id ?? '');
}

// An additional grid observes the same plays. Only recordings loaded straight
// into a grid have no other owner. Release those when the last tile lets go.
export class Grids {
  constructor(readonly links: Linked) {}
  owned = $state.raw<Track[]>([]);
  gains = $state.raw<Record<string, number>>({});
  size = $state('4');
  windows = $derived.by(() => this.links.slots.filter((x): x is GridSlot => !!x.grid));
  get session() {
    return this.links.session;
  }
  get primary() {
    return this.links.p;
  }
  isExtra(t: Track) {
    return this.owned.includes(t);
  }
  selections = $derived.by(() => [
    { value: '', label: 'Empty tile' },
    ...this.links.session.tracks.map((t) => ({ value: t.id, label: caption(t) })),
  ]);
  busy = $state(false);
  async open(pair?: Track[]) {
    if (this.busy || this.links.full || !this.primary.map) return;
    this.busy = true;
    try {
      const compare = !!pair || this.size === 'compare';
      const ordered = pair ?? this.session.tracks;
      const ids = compare
        ? [ordered[0]?.id ?? '', ordered[1]?.id ?? '', '', '']
        : firstTiles(ordered);
      await this.links.ensureChoices();
      await this.links.open('main', undefined, {
        count: compare || this.size === '2' ? 2 : 4,
        ids,
        compare,
      });
    } catch (e) {
      this.primary.problem = e instanceof Error ? e.message : 'Could not open the replay grid.';
    } finally {
      this.busy = false;
    }
  }
  get placements() {
    return this.windows.flatMap((w) =>
      w.grid.ids.slice(0, w.grid.count).map((_, i) => ({
        value: 'grid/' + w.token + '/' + i,
        label: 'Grid ' + w.id + ' · Tile ' + (i + 1),
      })),
    );
  }
  search(win: GridSlot, i: number) {
    const current = this.session.find(win.grid.ids[i]!);
    if (current && this.isExtra(current)) this.session.openSearch(current.id);
    else this.session.openSearch('', 'grid/' + win.token + '/' + i);
  }
  add(t: Track, placement: string) {
    const [, token, index] = placement.split('/');
    const win = this.windows.find((x) => x.token === token);
    const i = Number(index);
    if (!win || !Number.isInteger(i) || i < 0 || i >= win.grid.count) return false;
    this.owned = [...this.owned, t];
    this.assign(win, i, t.id);
    return true;
  }
  assign(win: GridSlot, i: number, id: string) {
    if (
      !this.windows.includes(win) ||
      i < 0 ||
      i >= win.grid.count ||
      (id && !this.session.find(id))
    )
      return;
    const ids = [...win.grid.ids];
    const from = id ? ids.indexOf(id) : -1;
    if (from >= 0) ids[from] = ids[i]!;
    ids[i] = id;
    win.grid = { ...win.grid, ids, analysis: false };
    this.changed();
  }
  resize(win: GridSlot, size: string) {
    if (size !== 'compare' && size !== '2' && size !== '4') return;
    win.grid = {
      ...win.grid,
      count: size === '4' ? 4 : 2,
      compare: size === 'compare',
      analysis: false,
    };
    this.changed();
  }
  changed() {
    this.links.slots = [...this.links.slots];
    this.links.refresh();
  }
  prune() {
    const kept = new Set(this.windows.flatMap((w) => w.grid.ids));
    const removed = this.owned.filter((t) => !kept.has(t.id));
    for (const t of removed) if (t.background) URL.revokeObjectURL(t.background);
    if (removed.length) this.owned = this.owned.filter((t) => kept.has(t.id));
    const ids = new Set(this.session.tracks.map((t) => t.id));
    let changed = false;
    for (const win of this.windows) {
      if (win.grid.ids.some((id) => id && !ids.has(id))) {
        win.grid = { ...win.grid, ids: win.grid.ids.map((id) => (ids.has(id) ? id : '')) };
        changed = true;
      }
    }
    if (Object.keys(this.gains).some((k) => !ids.has(k)))
      this.gains = Object.fromEntries(Object.entries(this.gains).filter(([k]) => ids.has(k)));
    if (changed) this.changed();
  }
  reset() {
    for (const t of this.owned) if (t.background) URL.revokeObjectURL(t.background);
    this.owned = [];
    this.gains = {};
    for (const w of this.windows) this.links.close(w.id);
  }
  volume(t: Track) {
    if (t.id === 'A') return this.links.windowsOnly ? 0 : this.links.main;
    const room = this.session.room(t.id);
    return room?.pair.first === t ? room.gain : (this.gains[t.id] ?? 0);
  }
  setVolume(t: Track, value: number) {
    if (!Number.isFinite(value)) return;
    const gain = Math.min(1, Math.max(0, value));
    if (t.id === 'A') {
      this.links.windowsOnly = false;
      this.links.main = gain;
      return;
    }
    const room = this.session.room(t.id);
    if (room?.pair.first === t) this.links.volume(room.id, gain);
    else this.gains = { ...this.gains, [t.id]: gain };
  }
  setAll(gain: number) {
    this.gains = Object.fromEntries(
      this.session.tracks.filter((t) => this.independent(t)).map((t) => [t.id, gain]),
    );
  }
  independent(t: Track) {
    return (
      t.id !== 'A' &&
      this.session.room(t.id)?.pair.first !== t &&
      this.windows.some((w) => w.grid.ids.slice(0, w.grid.count).includes(t.id))
    );
  }
}
