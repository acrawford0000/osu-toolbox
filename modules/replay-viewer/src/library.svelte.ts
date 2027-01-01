import { parsePlayedSearch, readNameLinks, type ModSelection } from '@osu-toolbox/score-queries';
import {
  copyPin,
  matchWords,
  profileTask,
  type BeatmapDetails,
  type CollectionInfo,
} from '@osu-toolbox/ui';
import type { MapChoice, ReplayOrder, ReplaySort, Search, SearchPage, Viewer } from './model';

/** Session preferences live with the app, never the transient list or skin files. */
export class SkinFilters {
  query = $state('');
  source = $state('');
  page = $state(0);
  size = $state(36);
  readonly pageSize = {
    choices: [12, 24, 36, 50, 75, 100],
    label: 'Skins per page',
    change: (size: number) => {
      this.page = Math.floor((this.page * this.size) / size);
      this.size = size;
    },
  };
  private match = $derived(matchWords(this.query));
  matches(name: string, client: string) {
    if (this.source && this.source !== client) return false;
    return this.match(name);
  }
  index(total: number) {
    return Math.min(this.page, Math.max(0, Math.ceil(total / this.size) - 1));
  }
}

type Response = { key: string; result?: SearchPage; error?: string; warning?: string };

/** Share artwork and base stats across visible rows on the same revision.
 * Native difficulty reads are exclusive, so only request one at a time. */
export class ReplayCovers {
  readonly images = $state<Record<string, string>>({});
  readonly details = $state<Record<string, BeatmapDetails | null>>({});
  #visible = new Map<string, { references: number; url?: string }>();
  #pending = new Set<string>();
  #reading = false;
  #stats = new Set<string>();
  #recent = new Map<string, BeatmapDetails>();
  #loading = false;
  #generation = 0;

  refresh(viewer: Viewer) {
    this.#generation++;
    this.#recent.clear();
    for (const hash of this.#visible.keys()) {
      delete this.details[hash];
      this.#stats.add(hash);
    }
    this.#schedule(viewer);
  }

  #schedule(viewer: Viewer) {
    if (this.#loading || !this.#stats.size) return;
    this.#loading = true;
    // Coalesce the individual observer callbacks for this frame.
    setTimeout(() => void this.#loadStats(viewer), 0);
  }

  async #loadStats(viewer: Viewer) {
    try {
      while (this.#stats.size) {
        const hashes = Array.from(this.#stats).slice(0, 16);
        const generation = this.#generation;
        const entries = hashes.map((hash) => this.#visible.get(hash));
        for (const hash of hashes) this.#stats.delete(hash);
        const batch = await viewer.cardDetails?.(hashes).catch(() => undefined);
        for (const [i, hash] of hashes.entries()) {
          if (generation !== this.#generation || this.#visible.get(hash) !== entries[i]) continue;
          const item =
            batch?.length === hashes.length
              ? batch[i]
              : await viewer.details?.(hash).catch(() => null);
          if (generation !== this.#generation || this.#visible.get(hash) !== entries[i]) continue;
          this.details[hash] = item ?? null;
          if (item) {
            this.#recent.delete(hash);
            this.#recent.set(hash, item);
            if (this.#recent.size > 128) this.#recent.delete(this.#recent.keys().next().value!);
          }
        }
      }
    } finally {
      this.#loading = false;
    }
  }

  async #drain(viewer: Viewer) {
    if (this.#reading) return;
    this.#reading = true;
    try {
      for (const hash of this.#pending) {
        this.#pending.delete(hash);
        const entry = this.#visible.get(hash);
        if (!entry) continue;
        const bytes = await viewer.media(hash, 'background').catch(() => null);
        if (this.#visible.get(hash) !== entry) continue;
        if (bytes?.byteLength) {
          const type = new Uint8Array(bytes)[0] === 255 ? 'image/jpeg' : 'image/png';
          entry.url = URL.createObjectURL(new Blob([bytes], { type }));
          this.images[hash] = entry.url;
        }
      }
    } finally {
      this.#reading = false;
    }
  }

  observe(viewer: Viewer, hash: string) {
    return (node: HTMLElement) => {
      let active = false;
      const release = () => {
        if (!active) return;
        active = false;
        const entry = this.#visible.get(hash);
        if (!entry || --entry.references) return;
        this.#pending.delete(hash);
        this.#stats.delete(hash);
        this.#visible.delete(hash);
        if (entry.url) URL.revokeObjectURL(entry.url);
        delete this.images[hash];
        delete this.details[hash];
      };
      const observer = new IntersectionObserver(
        (events) => {
          if (!node.isConnected || !events.at(-1)?.isIntersecting) return release();
          if (active) return;
          active = true;
          const current = this.#visible.get(hash);
          if (current) {
            current.references++;
          } else {
            this.#visible.set(hash, { references: 1 });
            const cached = this.#recent.get(hash);
            if (cached) this.details[hash] = cached;
            this.#stats.add(hash);
            this.#schedule(viewer);
            this.#pending.add(hash);
            void this.#drain(viewer);
          }
        },
        { rootMargin: '96px' },
      );
      observer.observe(node);
      return () => {
        observer.disconnect();
        release();
      };
    };
  }
}

// One bounded page per search context. No recordings, typed names or labels
// are written to browser storage. Revalidate on every return to the screen.
const newest: ReplayOrder = { by: 'date', ascending: false };
export const replaySortLabels: Record<ReplaySort, [string, string]> = {
  date: ['Newest played', 'Oldest played'],
  pp: ['Highest PP', 'Lowest PP'],
  misses: ['Most misses', 'Fewest misses'],
  accuracy: ['Highest accuracy', 'Lowest accuracy'],
  combo: ['Highest combo', 'Lowest combo'],
  score: ['Highest score', 'Lowest score'],
  stars: ['Most stars', 'Fewest stars'],
};

// The replay index may skip missing files. Its cursor must never be inferred
// from the row count or from the independent beatmap catalog offset.
type Cursor = { recordings: number | null; maps: number | null };
const start: Cursor = { recordings: 0, maps: 0 };

function replayLinks() {
  const links = readNameLinks();
  if (!links.length) return undefined;
  // Mirror native request bounds. A corrupt preference must not block playback.
  const encoder = new TextEncoder();
  const fits = (key: string) => key.length <= 261 && encoder.encode(key).length <= 261;
  return links.filter(({ from, to }) => fits(from) && fits(to)).slice(0, 8192);
}
export class ReplayFilters {
  order = $state.raw<ReplayOrder>(newest);
  revision: string | number | undefined;
  query = $state('');
  parsed = $derived(parsePlayedSearch(this.query));
  mods = $state.raw<ModSelection>({ values: [], strict: false });
  hasMods = $derived(!!(this.mods.values.length || this.mods.anyFun));
  source = $state('');
  origin = $state('');
  mode = $state('');
  collection = $state('');
  choices = $state.raw<CollectionInfo[]>();
  issue = $state('');
  player = $state('');
  players = $state.raw<string[]>([]);
  auto = $state<'include' | 'only' | 'off'>();
  scope = $state('song');
  more = $state(false);
  pages = $state<Cursor[]>([start]);
  cursor = $derived(this.pages.at(-1) ?? start);
  refresh = $state(0);
  scanning = $state(false);
  response = $state.raw<Response>();
  detail = $state.raw<{ map: MapChoice; list: ReplayFilters }>();
  anchor?: { id: string; scroll: number };
  private listing = 0;
  private seeded = false;

  focusSearch() {
    (this.detail?.list ?? this).anchor = undefined;
  }
  suggestSong(title?: string) {
    if (!this.seeded && !this.query && this.scope === 'song') this.query = title ?? '';
    this.seeded = true;
  }

  remember(id: string) {
    this.anchor = { id, scroll: window.scrollY };
  }
  recordings(map: MapChoice) {
    const list = new ReplayFilters();
    list.source = this.source;
    list.order = this.order;
    list.collection = this.collection;
    list.origin = this.origin;
    list.player = this.player;
    list.mode = this.mode;
    list.mods = this.mods;
    this.remember('list-' + map.revision);
    this.detail = { map, list };
  }
  reset() {
    this.mods = { values: [], strict: false };
    this.issue = '';
    this.order = newest;
    this.query = this.source = this.origin = this.mode = this.collection = '';
    this.player = '';
    this.auto = undefined;
    this.scope = 'song';
    this.first();
  }
  first() {
    this.anchor = undefined;
    this.pages = [start];
  }
  next(page: SearchPage) {
    if (page.next == null && page.mapNext == null) return;
    this.pages.push({ recordings: page.next, maps: page.mapNext ?? null });
  }
  sort(by: string, ascending = by === 'misses') {
    if (!Object.hasOwn(replaySortLabels, by)) return;
    this.order = { by: by as ReplaySort, ascending };
    this.first();
  }
  update(
    key: 'query' | 'source' | 'mode' | 'origin' | 'collection' | 'scope' | 'player',
    value: string,
  ) {
    this[key] = value;
    if (key === 'collection') this.issue = '';
    this.first();
  }
  async collections(viewer: Viewer) {
    const job = ++this.listing;
    try {
      const items = await viewer.collections();
      if (job !== this.listing) return;
      this.issue = '';
      const selected = items.find((c) => c.id === this.collection);
      if (this.collection && !selected && !copyPin(this.collection)) {
        this.issue =
          'The selected collection is no longer available. Choose another or reset the filters.';
        this.first();
      } else if (
        selected &&
        selected.revision !== this.choices?.find((c) => c.id === selected.id)?.revision
      )
        this.first();
      this.choices = items;
    } catch {
      if (job === this.listing)
        this.issue = 'Could not load collections. Check your folders and refresh.';
    }
  }
  async scan(viewer: Viewer) {
    if (this.scanning) return;
    this.scanning = true;
    this.issue = '';
    try {
      const report = await profileTask('Library refresh', () => viewer.refreshMaps());
      this.first();
      await this.collections(viewer);
      this.refresh++;
      if (report.warnings) this.issue = 'Some files were unavailable during the beatmap refresh.';
    } catch {
      this.issue = 'Could not refresh beatmaps. Check your game folders in Global Settings.';
    } finally {
      this.scanning = false;
    }
  }
  request(hash?: string, mode?: number, choices = this.choices): Search {
    const pin = copyPin(this.collection);
    const selected = choices?.find((c) => c.id === this.collection);
    return {
      query: this.parsed.query,
      comparisons: this.parsed.comparisons.length ? this.parsed.comparisons : undefined,
      mods: this.hasMods ? this.mods : undefined,
      kind: this.source || null,
      origin: this.origin || null,
      order: this.order,
      player: this.player || null,
      nameLinks: replayLinks(),
      collection: pin
        ? [this.collection, pin.version]
        : selected
          ? [selected.id, selected.revision]
          : undefined,
      mode: mode ?? (this.mode ? Number(this.mode) : null),
      offset: this.cursor.recordings ?? 0,
      hash: hash ?? null,
    };
  }
}
