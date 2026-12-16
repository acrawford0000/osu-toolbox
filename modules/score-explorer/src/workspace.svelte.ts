import {
  ScoreClient,
  defaultFilters,
  findRetryPin,
  playerKey,
  readRetryLists,
  writeRetryLists,
  pinRetry,
  emptyRetryList,
  type Score,
  type QueryResult,
  type Query,
  type LibrarySummary,
  type NameLink,
  type Filters,
  type ScoreStore,
  type RetryLists,
  type Metric,
  type ComparePage,
} from '@osu-toolbox/score-queries';
import type { Desktop, RemoteReplay } from './desktop';
import { storage, reason, type SavedSearch } from './play';
import { illustration } from './preview';
import { ScoreCollections } from './collections.svelte';

type Attempts = ReturnType<ScoreStore['attempts']>;
export type Kind = 'managed' | 'sample' | 'closed';
export type Section = 'scores' | 'progress' | 'compare' | 'retry';

// Keep each visible page within the desktop replay lookup limit (100 scores).
export const pageSizes = [12, 24, 36, 48, 72, 96];
function pageSize() {
  const saved = Number(storage.get('size'));
  return pageSizes.includes(saved) ? saved : 36;
}

function readLists() {
  try {
    return readRetryLists(localStorage);
  } catch {
    return {};
  }
}

export class Workspace {
  readonly client: ScoreClient;
  readonly collections: ScoreCollections;
  collectionError = $state('');
  readonly kind: Kind;
  readonly desktop?: Desktop;
  summary: LibrarySummary;
  readonly calculator: string;
  error = $state('');
  notice = $state('');
  section = $state<Section>('scores');
  filters = $state.raw<Filters>({ ...defaultFilters, mode: '' });
  result = $state.raw<QueryResult>();
  loading = $state(false);
  page = $state(0);
  table = $state(storage.get('view') === 'table');
  size = $state(pageSize());
  // Browsing other attempts must not change the underlying page or its focus anchor.
  details = $state.raw<Score>();
  detailRank = $state(-1);
  detailError = $state('');
  detailNotice = $state('');
  historyError = $state(false);
  selectedId = $state('');
  selected = $derived(this.result?.rows.find((s) => s.id === this.selectedId));
  history = $state.raw<Attempts>();
  historyPage = $state(0);
  anyMods = $state(false);
  reference = $state('previous');
  chosen = $state('');
  artwork = $state.raw<Record<string, string>>({});
  local = $state.raw<string[]>([]);
  replayWarning = $state(false);
  checking = $state(false);
  remote = $state.raw<{ id: string; check: RemoteReplay }>();
  busy = $state(false);
  playerB = $state('');
  comparison = $state.raw<ComparePage>();
  unmatched = $state(false);
  metric = $state<Metric>('pp');
  bucket = $state<Query['bucket']>('month');
  unique = $state(false);
  lists = $state.raw<RetryLists>(readLists());
  saved = $state.raw<SavedSearch[]>(
    storage.list<SavedSearch>(
      'searches',
      (s) =>
        typeof s?.name === 'string' &&
        typeof s.filters?.search === 'string' &&
        Array.isArray(s.filters.excludedMods),
    ),
  );
  pins = $derived(
    Object.entries(this.lists)
      .filter(([scope]) => scope.startsWith('[' + String(this.sample) + ','))
      .flatMap(([scope, list]) => list.pins.map((pin) => ({ pin, scope }))),
  );
  private queryId = 0;
  private attemptId = 0;
  private navigationId = 0;
  private mediaId = 0;
  private timer?: ReturnType<typeof setTimeout>;
  private disposed = false;
  constructor(
    client: ScoreClient,
    kind: Kind,
    summary: LibrarySummary,
    calculator: string,
    desktop?: Desktop,
  ) {
    this.client = client;
    this.collections = new ScoreCollections(client, kind === 'sample');
    this.kind = kind;
    this.summary = $state.raw(summary);
    this.calculator = calculator;
    this.desktop = kind === 'managed' ? desktop : undefined;
    if (kind === 'sample')
      this.filters = { ...defaultFilters, player: 'name:nori', preset: 'oneMiss' };
    this.playerB = summary.players.find((p) => p.value !== this.filters.player)?.value ?? '';
  }
  dispose() {
    this.disposed = true;
    this.queryId++;
    this.attemptId++;
    this.navigationId++;
    this.mediaId++;
    clearTimeout(this.timer);
    this.collections.dispose();
    this.client.close();
    this.releaseImages();
  }
  private releaseImages() {
    for (const url of Object.values(this.artwork))
      if (url.startsWith('blob:')) URL.revokeObjectURL(url);
    this.artwork = {};
  }
  private async media(rows: Score[]) {
    const job = ++this.mediaId;
    this.local = [];
    this.remote = undefined;
    this.replayWarning = false;
    this.checking = false;
    this.releaseImages();
    if (this.kind === 'sample') {
      this.artwork = Object.fromEntries(
        rows.map((s) => [s.id, illustration(s)]).filter((pair) => pair[1]),
      );
    }
    const desktop = this.desktop;
    if (!desktop || !rows.length) return;
    const ids = rows.map((s) => s.id);
    this.checking = true;
    void desktop.prioritize(ids).catch(() => {
      /* Prioritization is optional during a scan. */
    });
    void desktop
      .replays(ids)
      .then((result) => {
        if (job === this.mediaId) {
          this.local = result.available;
          this.replayWarning = result.warning;
        }
      })
      .catch(() => {
        if (job === this.mediaId) this.replayWarning = true;
      })
      .finally(() => {
        if (job === this.mediaId) this.checking = false;
      });
    // At most two artwork reads in flight. Only this page owns object URLs.
    const pending = rows.filter((s) => s.hasArtwork);
    const read = async () => {
      while (job === this.mediaId && pending.length) {
        const s = pending.shift()!;
        const bytes = await desktop.artwork(s.id).catch(() => null);
        if (job === this.mediaId && bytes?.byteLength) {
          this.artwork = { ...this.artwork, [s.id]: URL.createObjectURL(new Blob([bytes])) };
        }
      }
    };
    await Promise.all([read(), read()]);
  }
  get referenceScore() {
    if (this.chosen && this.history?.reference?.id === this.chosen) return this.history.reference;
    return this.history?.references[this.reference as keyof Attempts['references']];
  }
  async attempts(page = 0, chosen = this.chosen) {
    const id = this.details?.id;
    const token = ++this.attemptId;
    this.historyError = false;
    if (!id) {
      this.history = undefined;
      return;
    }
    try {
      const result = await this.client.request(
        'attempts',
        id,
        this.anyMods,
        page,
        8,
        chosen || undefined,
      );
      if (token !== this.attemptId) return;
      this.chosen = chosen;
      this.historyPage = page;
      this.history = result;
      if (!chosen && !result.references[this.reference as keyof Attempts['references']]) {
        this.reference = result.references.previous
          ? 'previous'
          : result.references.bestPP
            ? 'bestPP'
            : result.references.bestAccuracy
              ? 'bestAccuracy'
              : 'previous';
      }
    } catch {
      if (token === this.attemptId) this.historyError = true;
    }
  }
  inspect(score: Score) {
    this.selectedId = score.id;
    this.showDetails(score, this.page * this.size + (this.result?.ids.indexOf(score.id) ?? 0));
  }
  showDetails(score?: Score, rank = -1) {
    this.navigationId++;
    this.details = score;
    this.detailRank = rank;
    this.detailError = '';
    this.detailNotice = '';
    if (rank >= 0) this.anyMods = false;
    this.chosen = '';
    this.reference = 'previous';
    this.remote = undefined;
    this.history = undefined;
    this.historyPage = 0;
    void this.attempts();
  }
  async step(delta: number) {
    const rank = this.detailRank + delta;
    if (!this.result || this.detailRank < 0 || rank < 0 || rank >= this.result.total) return;
    const token = ++this.navigationId;
    try {
      // Adjacent results can be outside this page. Query a single score without
      // disturbing the grid, its artwork, or its replay availability.
      const score =
        this.result.rows[rank - this.page * this.size] ?? (await this.query(rank, 1)).rows[0];
      if (score && token === this.navigationId) this.showDetails(score, rank);
    } catch {
      if (token === this.navigationId) this.detailError = 'Could not open that play.';
    }
  }
  private query(page: number, size: number) {
    return this.client.request('query', {
      requestId: this.queryId,
      filters: this.filters,
      page,
      size,
      metric: this.metric,
      bucket: this.bucket,
      unique: this.unique,
      progression: this.section === 'progress',
    });
  }
  async refresh(page = 0, anchor = this.selectedId): Promise<void> {
    clearTimeout(this.timer);
    const job = ++this.queryId;
    this.loading = true;
    this.error = '';
    this.collectionError = '';
    try {
      if (this.section === 'retry') return;
      const collection = this.filters.collection;
      if (collection) {
        try {
          await this.collections.prepare(collection);
        } catch (error) {
          if (job === this.queryId) {
            this.clearResults();
            this.collectionError =
              error instanceof Error ? error.message : 'Could not read this collection.';
          }
          return;
        }
        if (job !== this.queryId) return;
      }
      if (this.section === 'compare') {
        this.comparison = undefined;
        const result = await this.client.request('compare', {
          collection,
          left: this.filters.player,
          right: this.playerB,
          mode: this.filters.mode,
          search: this.filters.search,
          includeUnmatched: this.unmatched,
          page,
          size: 10,
        });
        if (job === this.queryId) this.comparison = result;
        return;
      }
      const result = await this.query(page, this.size);
      if (job !== this.queryId) return;
      if (!result.rows.length && page > 0 && result.total) {
        return this.refresh(Math.max(0, Math.ceil(result.total / this.size) - 1), anchor);
      }
      this.result = result;
      this.page = page;
      this.selectedId = result.ids.includes(anchor) ? anchor : (result.ids[0] ?? '');
      void this.media(result.rows);
    } catch {
      if (job === this.queryId)
        this.error = 'The search worker stopped. Reopen your library to retry.';
    } finally {
      if (job === this.queryId) this.loading = false;
    }
  }
  private clearResults() {
    this.comparison = undefined;
    this.result = undefined;
    void this.media([]);
  }
  private resolvePlayer(key: string) {
    const link = this.summary.nameLinks.find((l) => !l.problem && l.from === key);
    return link?.to ?? this.summary.players.find((p) => p.value === key)?.value ?? '';
  }
  restorePlayers(filters: Filters, second: string) {
    const players = this.summary.players;
    let player = this.resolvePlayer(filters.player);
    if (!player && (this.section === 'compare' || this.section === 'progress'))
      player = players[0]?.value ?? '';
    this.filters = { ...filters, player };
    const other = this.resolvePlayer(second);
    this.playerB =
      other && other !== player ? other : (players.find((p) => p.value !== player)?.value ?? '');
  }
  async setNameLinks(links: NameLink[]) {
    const groups = await this.client.request('setNameLinks', links);
    this.summary = { ...this.summary, ...groups };
    this.restorePlayers(this.filters, this.playerB);
    this.clearResults();
    await this.refresh(this.page);
  }
  reloadCollections() {
    void this.collections.list(true);
    if (this.filters.collection) {
      this.clearResults();
      void this.refresh(this.page);
    }
  }
  patch(patch: Partial<Filters>, delay = false) {
    // Resolve saved searches when applied. Keeping their original key makes
    // unlinking reversible and leaves searches for other libraries untouched.
    if (patch.player) {
      const player = this.resolvePlayer(patch.player);
      if (!player) {
        this.error = 'The player in this search is no longer in the open library.';
        return;
      }
      patch = { ...patch, player };
    }
    if (patch.collection && patch.collection !== this.filters.collection) this.clearResults();
    this.filters = { ...this.filters, ...patch };
    this.notice = '';
    if (delay) {
      clearTimeout(this.timer);
      this.queryId++;
      this.loading = true;
      this.timer = setTimeout(() => void this.refresh(), 110);
    } else void this.refresh();
  }
  changeView(table: boolean) {
    this.table = table;
    storage.set('view', table ? 'table' : 'cards');
  }
  changeSize(size: number) {
    if (!pageSizes.includes(size) || this.size === size) return;
    const rank =
      this.page * this.size + Math.max(0, this.result?.ids.indexOf(this.selectedId) ?? 0);
    this.size = size;
    storage.set('size', String(size));
    void this.refresh(Math.floor(rank / size));
  }
  sectionTo(section: Section) {
    this.section = section;
    this.notice = '';
    if (section === 'compare' || section === 'progress') {
      const player = this.filters.player || this.summary.players[0]?.value || '';
      this.filters = {
        ...this.filters,
        player,
        mode: this.filters.mode || String(this.selected?.mode ?? 0),
      };
      if (this.playerB === player)
        this.playerB = this.summary.players.find((p) => p.value !== player)?.value ?? '';
    }
    void this.refresh();
  }
  async find(id: string) {
    try {
      const [s] = await this.client.request('lookup', [id]);
      if (!s) {
        this.error = 'This play is not in the open library.';
        return;
      }
      this.section = 'scores';
      this.filters = {
        ...defaultFilters,
        player: playerKey(s),
        mode: String(s.mode),
        search: s.mapHash || s.title,
      };
      const rank = await this.client.request('rank', this.filters, id);
      if (this.disposed) return;
      await this.refresh(Math.floor(Math.max(rank, 0) / this.size), id);
      if (!this.disposed && this.selected?.id === id) this.inspect(this.selected);
    } catch {
      this.error = 'Could not open that play.';
    }
  }
  save(name: string) {
    this.saved = [
      { name, filters: { ...this.filters } },
      ...this.saved.filter((s) => s.name !== name),
    ].slice(0, 50);
    this.persist();
  }
  persist() {
    if (!storage.set('searches', JSON.stringify(this.saved)))
      this.error = 'Searches will only last until you close this window.';
  }
  get sample() {
    return this.kind === 'sample';
  }
  pinned(s: Score) {
    return !!findRetryPin(this.lists, s, this.sample, this.summary.nameLinks);
  }
  updateList(scope: string, key: string, toggle = false) {
    const list = this.lists[scope] ?? emptyRetryList;
    const pins = toggle
      ? list.pins.map((p) => (p.key === key ? { ...p, done: !p.done } : p))
      : list.pins.filter((p) => p.key !== key);
    this.setLists({ ...this.lists, [scope]: { ...list, pins } });
  }
  togglePin(s: Score) {
    const pin = findRetryPin(this.lists, s, this.sample, this.summary.nameLinks);
    if (pin) this.updateList(pin.scope, pin.key);
    else this.setLists(pinRetry(this.lists, s, this.sample));
  }
  private setLists(next: RetryLists) {
    this.lists = next;
    try {
      if (writeRetryLists(next, localStorage)) return;
    } catch {
      /* Restricted storage. */
    }
    const warning = 'The retry list will only last until this window closes.';
    if (this.details) this.detailError = warning;
    else this.error = warning;
  }
  async replay(id: string, online = false, check = false) {
    if (this.busy || !this.desktop) return;
    this.busy = true;
    const detail = this.details;
    if (detail) this.detailError = this.detailNotice = '';
    else this.error = this.notice = '';
    const token = this.mediaId;
    try {
      if (check) {
        const result = await this.desktop.check(id);
        if (token === this.mediaId && this.details?.id === id) this.remote = { id, check: result };
      } else {
        const saved = await this.desktop.exportReplay(id, online);
        if (saved) {
          if (this.details === detail && detail) this.detailNotice = 'Replay exported.';
          else this.notice = 'Replay exported.';
        }
      }
    } catch (e) {
      if (this.details === detail && detail) this.detailError = reason(e);
      else this.error = reason(e);
    } finally {
      this.busy = false;
    }
  }
}
