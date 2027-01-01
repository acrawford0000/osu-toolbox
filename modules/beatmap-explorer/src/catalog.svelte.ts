import { copyPin } from '@osu-toolbox/ui';
import type { AtlasData, AtlasCamera, CollectionInfo } from '@osu-toolbox/ui';
import { playback, songTitle } from '@osu-toolbox/ui';
import { parsePlayedSearch } from '@osu-toolbox/score-queries';
import type { Explorer, MapInfo, Source, SetPage } from './desktop';
import { Snapshot, defaults, modes, type Filters } from './snapshot';

function message(error: unknown) {
  return typeof error === 'string'
    ? error
    : error instanceof Error
      ? error.message
      : 'Could not read the beatmap catalog.';
}

export class Catalog {
  constructor(private readonly api: Explorer) {}
  active = false;
  sources = $state.raw<Source[]>([]);
  collections = $state.raw<CollectionInfo[]>([]);
  data = $state.raw<AtlasData>();
  snapshot = $state.raw<Snapshot>();
  matches = $state.raw(new Uint32Array(0) as Uint32Array);
  selected = $state(-1);
  revision = $state('');
  // Keep the last complete strip mounted while the marker moves. Only a resolved
  // lookup exposes a current item to the inspector and audio controls.
  strip = $state.raw<{ item: MapInfo; index: number; total: number }>();
  set = $state.raw<SetPage>();
  current = $derived(this.set ? this.strip?.item : undefined);
  setPage = $state(0);
  context = $state('');
  anchor = '';
  camera = $state.raw<AtlasCamera>();
  filters = $state(defaults());
  numeric = $derived(parsePlayedSearch(this.filters.search).comparisons.length > 0);
  unknown = $state(0);
  estimated = $state(true);
  page = $state(0);
  size = $state(20);
  list = $state(false);
  rows = $state.raw<MapInfo[]>([]);
  loading = $state(false);
  error = $state('');
  note = $state('');
  busy = $state('');
  indexing = $derived(this.busy === 'Indexing base difficulty');
  progress = $state('');
  stopping = $state(false);
  audioError = $state('');
  related = $derived.by(() => {
    const s = this.snapshot;
    return s && this.set ? s.indices(this.set.items.map((item) => item.revision)) : undefined;
  });
  private run = 0;
  private query = 0;
  private lookup = 0;
  private reading = 0;
  private worker?: Worker;
  private timer?: ReturnType<typeof setTimeout>;
  private stopWorker() {
    this.worker?.terminate();
    this.worker = undefined;
  }
  leave() {
    this.active = false;
    this.run++;
    this.query++;
    this.lookup++;
    this.reading++;
    this.stopWorker();
    clearTimeout(this.timer);
    this.data = undefined;
    this.snapshot = undefined;
    this.set = undefined;
    this.strip = undefined;
    this.matches = new Uint32Array();
    this.rows = [];
    this.selected = -1;
  }
  private checking = false;
  private layoutKey = '';
  async revalidate() {
    if (!this.active || this.loading || this.busy || this.checking) return;
    const run = this.run;
    this.checking = true;
    try {
      const s = this.snapshot;
      if (!s || this.error) return await this.load();
      // An empty page checks grants and the pinned publication without decoding any rows.
      await this.api.rows(s.token, []);
      // A peer can index more base values without changing atlas positions.
      if (this.run === run && this.numeric && !this.busy) await this.apply();
    } catch {
      if (this.run === run && !this.busy) await this.load();
    } finally {
      this.checking = false;
    }
  }
  async load() {
    this.active = true;
    const run = ++this.run;
    this.query++;
    this.lookup++;
    this.reading++;
    this.stopWorker();
    clearTimeout(this.timer);
    this.error = '';
    this.loading = true;
    try {
      const sources = await this.api.sources();
      if (this.run !== run) return;
      this.sources = sources;
      const [buffer, collections] = sources.length
        ? await Promise.all([this.api.snapshot(), this.api.collections()])
        : [new ArrayBuffer(0), []];
      if (this.run !== run) return;
      this.collections = collections;
      if (!sources.some((s) => s.id === this.filters.installation)) this.filters.installation = '';
      if (
        !copyPin(this.filters.collection) &&
        !collections.some((c) => c.id === this.filters.collection)
      )
        this.filters.collection = '';
      this.strip = undefined;
      this.set = undefined;
      this.selected = -1;
      this.data = undefined;
      this.snapshot = undefined;
      this.matches = new Uint32Array();
      this.rows = [];
      if (!buffer.byteLength) {
        this.loading = false;
        return;
      }
      const worker = new Worker(new URL('./layout.worker.ts', import.meta.url), { type: 'module' });
      this.worker = worker;
      worker.onmessage = ({ data }: { data: { buffer: ArrayBuffer; data: AtlasData } }) => {
        if (this.run !== run) return;
        this.stopWorker();
        try {
          this.snapshot = new Snapshot(data.buffer);
          this.data = data.data;
          // A new population can move whole regions. Keep the selected difficulty
          // in view when zoomed, but preserve an unchanged view across navigation.
          const key = this.snapshot.token + '/' + this.estimated;
          const changed = key !== this.layoutKey;
          this.layoutKey = key;
          void this.apply(changed);
        } catch (e) {
          this.fail(e);
        }
      };
      worker.onerror = () => {
        if (run === this.run) {
          this.stopWorker();
          this.fail('Could not lay out this beatmap library.');
        }
      };
      worker.postMessage({ buffer, estimated: this.estimated }, [buffer]);
    } catch (e) {
      if (this.run === run) this.fail(e);
    }
  }
  private fail(e: unknown) {
    this.loading = false;
    this.error = message(e);
  }
  patch(next: Partial<Filters>, delay = false) {
    Object.assign(this.filters, next);
    this.page = 0;
    this.unknown = 0;
    this.rows = [];
    this.query++;
    this.lookup++;
    this.reading++;
    clearTimeout(this.timer);
    if (delay) this.timer = setTimeout(() => void this.apply(), 150);
    else void this.apply();
  }
  reset() {
    this.patch(defaults());
  }
  invalidSearch = $state('');
  async apply(layoutChanged = false) {
    const s = this.snapshot;
    if (!s) return;
    const q = ++this.query;
    const { search, installation, collection } = this.filters;
    this.invalidSearch =
      new TextEncoder().encode(search).length > 1024 || search.trim().split(/\s+/).length > 31
        ? 'Shorten the search to at most 31 words and 1,024 bytes.'
        : '';
    if (this.invalidSearch) {
      this.loading = false;
      this.matches = new Uint32Array();
      this.rows = [];
      this.strip = undefined;
      this.selected = -1;
      return;
    }
    this.error = '';
    try {
      const { query, comparisons } = parsePlayedSearch(search);
      const words = query.split(/\s+/).join(' ');
      const masks =
        search.trim() || installation || collection
          ? await this.api.matches(s.token, {
              search: words,
              comparisons,
              installation,
              collection,
            })
          : undefined;
      if (q !== this.query) return;
      const { matches, unknown } = s.filter(
        { ...this.filters, search: words },
        this.estimated,
        masks ? new DataView(masks) : undefined,
        comparisons.length > 0,
      );
      this.unknown = unknown;
      this.matches = matches;
      this.page = Math.min(this.page, Math.max(0, Math.ceil(matches.length / this.size) - 1));
      this.loading = false;
      const selected = s.find(this.revision);
      if (!matches.length) {
        if (layoutChanged) this.camera = undefined;
        this.strip = undefined;
        this.set = undefined;
        this.selected = -1;
        this.rows = [];
        return;
      }
      // A peer may have added ratings without changing this visible page.
      // Leave its keyed buttons mounted so window focus stays on the same row.
      if (
        this.list &&
        (!this.rows.length ||
          this.rows.length !== Math.min(this.size, matches.length - this.page * this.size) ||
          this.rows.some((row, i) => row.revision !== s.id(matches[this.page * this.size + i]!)))
      )
        void this.read(this.page);
      const target = matches.includes(selected) ? selected : matches[0]!;
      if (layoutChanged && this.camera && this.camera.zoom > 1 && this.data)
        this.camera = { zoom: this.camera.zoom, x: this.data.x[target]!, y: this.data.y[target]! };
      // Keep the cover and sibling page while a text or tag filter still includes this map.
      if (
        target !== this.selected ||
        !this.current ||
        !this.set ||
        (installation && installation !== this.context)
      )
        void this.select(target);
    } catch (e) {
      if (q === this.query) this.fail(e);
    }
  }
  async read(page: number) {
    const s = this.snapshot;
    if (!s) return;
    const request = ++this.reading;
    this.page = page;
    const ids = Array.from(this.matches.subarray(page * this.size, (page + 1) * this.size), (i) =>
      s.id(i),
    );
    this.rows = [];
    try {
      const rows = await this.api.rows(s.token, ids);
      if (request === this.reading) this.rows = rows;
    } catch (e) {
      if (request === this.reading) this.fail(e);
    }
  }
  async labels(indices: number[], preference: Parameters<typeof songTitle>[1]) {
    const s = this.snapshot;
    if (!s) return [];
    const rows = await this.api.rows(
      s.token,
      indices.map((i) => s.id(i)),
    );
    return rows.map((r) => songTitle(r, preference) + ' · ' + r.difficulty);
  }
  async select(i: number) {
    const s = this.snapshot;
    if (!s || i < 0 || i >= s.count) return;
    if (
      i === this.selected &&
      this.current &&
      (!this.filters.installation || this.filters.installation === this.context)
    )
      return;
    this.selected = i;
    this.revision = s.id(i);
    this.anchor = this.revision;
    this.set = undefined;
    this.audioError = '';
    await this.inspect(this.filters.installation, 0);
  }
  async inspect(source: string, page: number) {
    const s = this.snapshot;
    if (!s || !this.anchor) return;
    const id = ++this.lookup;
    try {
      const result = await this.api.siblings(s.token, this.anchor, source, page * 100);
      if (id !== this.lookup) return;
      if (this.context !== source && page === 0 && this.current && this.revision !== this.anchor) {
        const first = result.items.find((item) => item.revision === this.anchor);
        if (first) this.choose(first);
      }
      const item = this.current ?? result.items.find((m) => m.revision === this.revision);
      if (!item) throw Error('The mapset changed. Reload the library.');
      this.context = result.installation || source;
      this.set = result;
      this.setPage = page;
      this.strip = { item, index: this.selected, total: result.total };
    } catch (e) {
      if (id === this.lookup) this.fail(e);
    }
  }
  choose(item: MapInfo) {
    const i = this.index(item);
    if (i < 0 || !this.matches.includes(i)) return;
    this.revision = item.revision;
    this.selected = i;
    this.strip = { item, index: i, total: this.set?.total ?? 1 };
    this.audioError = '';
    if (this.data && this.camera && this.camera.zoom > 1)
      this.camera = { zoom: this.camera.zoom, x: this.data.x[i]!, y: this.data.y[i]! };
  }
  reveal(item: MapInfo) {
    this.revision = item.revision;
    this.camera = undefined;
    this.reset();
  }
  index(item: MapInfo) {
    return this.snapshot?.find(item.revision) ?? -1;
  }
  mode(i: number) {
    return modes[this.snapshot?.mode(i) ?? 255] ?? 'Unknown';
  }
  tags(i: number) {
    return i >= 0 ? (this.snapshot?.labels(i, this.estimated) ?? []) : [];
  }
  installs(item: MapInfo) {
    return ['stable', 'lazer']
      .filter((kind) =>
        this.sources.some((s) => s.kind === kind && item.installations.includes(s.id)),
      )
      .join(' + ');
  }
  sourceName(id: string) {
    const n = this.sources.findIndex((x) => x.id === id);
    return n < 0 ? 'Unknown installation' : n + 1 + ' · osu!' + this.sources[n]!.kind;
  }
  get details() {
    return this.api.details;
  }
  cover(id: string) {
    return this.api.cover(id);
  }
  async play() {
    const item = this.current;
    if (!item) return;
    this.audioError = '';
    try {
      if (playback.track?.id === item.revision) await playback.toggle();
      else if (
        !(await playback.playSong({
          id: item.revision,
          title: item.title,
          artist: item.artist,
          titleReading: item.titleReading,
          titleRomanized: item.titleRomanized,
        })) &&
        this.current === item
      )
        this.audioError =
          'This track is unavailable. Check the installation and refresh the library.';
    } catch (e) {
      if (this.current === item) this.audioError = message(e);
    }
  }
  async cancel() {
    this.stopping = true;
    try {
      await this.api.cancel();
    } catch (e) {
      this.note = message(e);
      this.stopping = false;
    }
  }
  async update(analyze: boolean | 'difficulty' = false) {
    if (this.busy) return;
    const difficulty = analyze === 'difficulty';
    this.busy = difficulty ? 'Indexing base difficulty' : analyze ? 'Analyzing' : 'Refreshing';
    this.stopping = false;
    this.note = '';
    this.progress = '';
    let timer: ReturnType<typeof setInterval> | undefined;
    const job = this.busy;
    const progress = (done: number, total: number, stage = '') => {
      if (this.busy === job)
        this.progress = [stage, total ? done.toLocaleString() + ' / ' + total.toLocaleString() : '']
          .filter(Boolean)
          .join(' · ');
    };
    try {
      if (analyze) {
        const cancelled = await this.api.analyze(progress, difficulty);
        this.note = difficulty
          ? cancelled
            ? 'Indexing stopped. Run it again to reuse completed batches.'
            : 'Base difficulty indexing finished. Missing or unsupported files can still have unknown values.'
          : cancelled
            ? 'Analysis stopped. Completed batches are saved.'
            : 'Local analysis complete.';
      } else {
        timer = setInterval(
          () =>
            void this.api
              .progress()
              .then((v) => {
                if (v) progress(v[1], v[2], v[0]);
              })
              .catch(() => {}),
          350,
        );
        const result = await this.api.refresh();
        this.note = result.warnings
          ? 'Refresh completed with ' +
            result.warnings +
            ' warnings. Check unavailable folders and missing files.'
          : 'Library refreshed.';
      }
      if (this.active && !difficulty) await this.load();
    } catch (e) {
      this.note = this.stopping
        ? 'Update stopped. Your last published library is still available.'
        : message(e);
    } finally {
      clearInterval(timer);
      // Indexing commits individual batches, even on cancellation or failure.
      // Reapply the filters in place without remounting the toolbar or atlas.
      if (difficulty && this.active && this.numeric && !this.loading) await this.apply();
      this.busy = '';
      this.stopping = false;
      this.progress = '';
    }
  }
}
