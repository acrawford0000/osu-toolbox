import type { CollectionInfo } from '@osu-toolbox/ui';
import type { MapChoice, Search, SearchPage, Viewer } from './model';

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
  private words = $derived(this.query.trim().toLowerCase().split(/\s+/));
  matches(name: string, client: string) {
    if (this.source && this.source !== client) return false;
    const text = name.toLowerCase();
    return this.words.every((word) => text.includes(word));
  }
  index(total: number) {
    return Math.min(this.page, Math.max(0, Math.ceil(total / this.size) - 1));
  }
}

type Response = { key: string; result?: SearchPage; error?: string };

/** Share one cover across visible attempts on the same revision. Release it when
 * the last row leaves the viewport, even if the page changes during a read. */
export class ReplayCovers {
  readonly images = $state<Record<string, string>>({});
  #visible = new Map<string, { references: number; url?: string }>();
  #pending = new Set<string>();
  #reading = false;

  async #drain(viewer: Viewer) {
    if (this.#reading) return;
    this.#reading = true;
    try {
      for (const hash of this.#pending) {
        this.#pending.delete(hash);
        const entry = this.#visible.get(hash);
        if (!entry) continue;
        const bytes = await viewer.media(hash, 'background').catch(() => null);
        if (this.#visible.get(hash) !== entry || !bytes?.byteLength) continue;
        const type = new Uint8Array(bytes)[0] === 255 ? 'image/jpeg' : 'image/png';
        entry.url = URL.createObjectURL(new Blob([bytes], { type }));
        this.images[hash] = entry.url;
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
        this.#visible.delete(hash);
        if (entry.url) URL.revokeObjectURL(entry.url);
        delete this.images[hash];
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
export class ReplayFilters {
  revision: string | number | undefined;
  query = $state('');
  source = $state('');
  origin = $state('');
  mode = $state('');
  collection = $state('');
  choices = $state.raw<CollectionInfo[]>();
  issue = $state('');
  maps = $state(false);
  scope = $state('exact');
  pages = $state([0]);
  refresh = $state(0);
  scanning = $state(false);
  response = $state.raw<Response>();
  detail = $state.raw<{ map: MapChoice; list: ReplayFilters }>();
  anchor?: { id: string; scroll: number };
  private listing = 0;

  remember(id: string) {
    this.anchor = { id, scroll: window.scrollY };
  }
  recordings(map: MapChoice) {
    const list = new ReplayFilters();
    list.source = this.source;
    this.remember('list-' + map.revision);
    this.detail = { map, list };
  }
  reset() {
    this.issue = '';
    this.query = this.source = this.origin = this.mode = this.collection = '';
    this.maps = false;
    this.scope = 'exact';
    this.first();
  }
  first() {
    this.anchor = undefined;
    this.pages = [0];
  }
  update(key: 'query' | 'source' | 'mode' | 'origin' | 'collection' | 'scope', value: string) {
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
      if (this.collection && !selected) {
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
      const report = await viewer.refreshMaps();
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
    const selected = choices?.find((c) => c.id === this.collection);
    return {
      query: this.query.trim(),
      kind: this.source || null,
      origin: this.maps ? null : this.origin || null,
      collection: selected ? [selected.id, selected.revision] : undefined,
      mode: mode ?? (this.mode ? Number(this.mode) : null),
      offset: this.pages.at(-1) ?? 0,
      hash: hash ?? null,
    };
  }
}
