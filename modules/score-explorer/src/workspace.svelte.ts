import {
  ScoreClient,
  defaultFilters,
  findRetryPin,
  playerKey,
  readRetryLists,
  retryScope,
  type RetryGoal,
  type RetryPage,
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
import { GameplayTags } from './patterns.svelte';
import { ScoreMapState } from './atlasState.svelte';

export type NearbyPage = ReturnType<ScoreStore['nearby']>;
type Attempts = ReturnType<ScoreStore['attempts']>;
export type Kind = 'managed' | 'sample';
export type Section = 'scores' | 'progress' | 'compare' | 'retry' | 'map';

// Keep each visible page within the desktop replay lookup limit (100 scores).
export const pageSizes = [12, 24, 36, 48, 72, 96];
export const resultSizes = [10, 20, 30, 40, 50];
function resultSize(key: string) {
  const value = Number(storage.get(key));
  return resultSizes.includes(value) ? value : 20;
}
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
  readonly patterns: GameplayTags;
  readonly map: ScoreMapState;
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
  // Consumed once when the results remount after a local replay handoff.
  replayReturnId = '';
  nearbyPage = $state.raw<NearbyPage>();
  nearbyId = $state('');
  get playPage() {
    return this.nearbyPage ?? this.result;
  }
  get cardId() {
    return this.nearbyPage ? this.nearbyId : this.selectedId;
  }
  set cardId(id: string) {
    if (this.nearbyPage) this.nearbyId = id;
    else this.selectedId = id;
  }
  selected = $derived(this.playPage?.rows.find((s) => s.id === this.cardId));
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
  compareSize = $state(resultSize('compareSize'));
  compareList = $state(storage.get('compareLayout') === 'list');
  retrySize = $state(resultSize('retrySize'));
  retryGoal = $state<RetryGoal>('pp');
  retry = $state.raw<RetryPage>();
  private readonly retryDate: number;
  private comparisonKey = '';
  private retryKey = '';
  progressReturn = $state.raw<{
    filters: Filters;
    page: number;
    anchor: string;
    top: number;
  }>();
  private mapRetry?: {
    original: Filters;
    scoped: Filters;
    playerB: string;
    page: number;
    anchor: string;
  };
  private opener?: HTMLElement;
  // A linked account's pins retain their original scope and notes. The worker
  // resolves these against the same combined player used for ranking.
  retryScopes = $derived.by(() => {
    const { player, mode } = this.filters;
    const aliases = this.summary.nameLinks
      .filter((l) => !l.problem && l.to === player)
      .map((l) => l.from);
    return [player, ...aliases].map((key) => retryScope(key, mode, this.sample));
  });
  activePins = $derived(
    this.retryScopes.flatMap((scope) =>
      (this.lists[scope]?.pins ?? []).map((pin) => ({ scope, pin })),
    ),
  );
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
        (!s.filters.pattern ||
          (typeof s.filters.pattern.tag === 'string' &&
            typeof s.filters.pattern.estimated === 'boolean')) &&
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
    // The fictional library has a fixed last session. Keep its recency model
    // stable even when previewing it years later.
    this.retryDate = kind === 'sample' ? Date.UTC(2026, 9, 19) : Date.now();
    this.summary = $state.raw(summary);
    this.calculator = calculator;
    this.desktop = kind === 'managed' ? desktop : undefined;
    this.patterns = new GameplayTags(client, this.desktop);
    this.map = new ScoreMapState(client, this.patterns, !!this.desktop?.patterns, (score) => {
      if (!this.disposed && this.section === 'map') void this.media(score ? [score] : []);
    });
    if (kind === 'sample')
      this.filters = { ...defaultFilters, player: 'name:nori', preset: 'oneMiss' };
    this.playerB =
      kind === 'sample'
        ? 'name:rin'
        : (summary.players.find((p) => p.value !== this.filters.player)?.value ?? '');
  }
  dispose() {
    this.disposed = true;
    this.queryId++;
    this.attemptId++;
    this.navigationId++;
    this.mediaId++;
    clearTimeout(this.timer);
    this.collections.dispose();
    this.map.leave();
    this.patterns.dispose();
    this.client.close();
    this.releaseImages();
  }
  private releaseImages(visible: readonly Score[] = []) {
    const keep = new Set(visible.map((s) => s.id));
    const retained: Record<string, string> = {};
    for (const [id, url] of Object.entries(this.artwork)) {
      if (keep.has(id)) retained[id] = url;
      else if (url.startsWith('blob:')) URL.revokeObjectURL(url);
    }
    this.artwork = retained;
  }
  // Nearby plays temporarily owns visible covers and replay checks. Keep
  // the normal result, filters, paging and selection intact underneath.
  private regularMedia: [Score[], Score[]] = [[], []];
  private media(rows: Score[], covers = rows) {
    this.regularMedia = [rows, covers];
    if (!this.nearbyPage) return this.loadMedia(rows, covers);
  }
  showNearby(page?: NearbyPage) {
    this.nearbyPage = page;
    if (this.disposed) return;
    if (page) {
      if (!page.rows.some((s) => s.id === this.nearbyId)) this.nearbyId = '';
      void this.loadMedia(page.rows, page.rows);
    } else {
      void this.loadMedia(...this.regularMedia);
    }
  }
  private async loadMedia(rows: Score[], covers: Score[]) {
    const job = ++this.mediaId;
    this.local = [];
    if (!this.details) this.remote = undefined;
    this.replayWarning = false;
    this.checking = false;
    // A pin moves the existing cover between columns. Keep its object URL
    // and the rest of this page's covers instead of decoding them all again.
    this.releaseImages(this.details ? [...covers, this.details] : covers);
    if (this.kind === 'sample') {
      this.artwork = Object.fromEntries(
        covers.map((s) => [s.id, illustration(s)]).filter((pair) => pair[1]),
      );
    }
    const desktop = this.desktop;
    if (!desktop || !rows.length) return;
    const ids = [...new Set(rows.map((s) => s.id))].slice(0, 100);
    void desktop.prioritize(ids).catch(() => {
      /* Prioritization is optional during a scan. */
    });
    if (this.nearbyPage || this.section === 'scores') {
      this.checking = true;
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
    }
    // At most two artwork reads in flight. Only this page owns object URLs.
    const pending = covers.slice(0, 100).filter((s) => s.hasArtwork && !this.artwork[s.id]);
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
    this.cardId = score.id;
    const page = this.nearbyPage ?? this;
    const index = this.playPage?.rows.findIndex((s) => s.id === score.id) ?? -1;
    this.showDetails(score, index < 0 ? -1 : page.page * page.size + index);
  }
  detailTrigger() {
    if (this.nearbyPage || this.section === 'scores')
      return document.getElementById('play-' + this.cardId);
    return this.opener?.isConnected ? this.opener : document.getElementById('main');
  }
  showDetails(score?: Score, rank = -1) {
    if (score && !this.details) {
      this.opener =
        document.activeElement instanceof HTMLElement ? document.activeElement : undefined;
      this.anyMods = false;
    }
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
    const result = this.playPage;
    if (!result || this.detailRank < 0 || rank < 0 || rank >= result.total) return;
    const token = ++this.navigationId;
    try {
      // Adjacent results can be outside this page. Query a single score without
      // disturbing the grid, its artwork, or its replay availability.
      const nearby = this.nearbyPage;
      const page = nearby ?? this;
      const score =
        result.rows[rank - page.page * page.size] ??
        (nearby
          ? (
              await this.client.request(
                'nearby',
                nearby.playerId,
                nearby.from,
                nearby.to,
                Math.floor(rank / nearby.size),
              )
            ).rows[rank % nearby.size]
          : (await this.query(rank, 1)).rows[0]);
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
  async refresh(page = 0, anchor = this.selectedId, reloadTags = false): Promise<void> {
    clearTimeout(this.timer);
    const job = ++this.queryId;
    this.loading = true;
    this.error = '';
    this.collectionError = '';
    try {
      if (this.section === 'map') {
        // Explore retains its own page and anchor. A missing collection or an
        // active Explore preset must never hide plays on the map.
        this.page = page;
        this.selectedId = anchor;
        await this.map.refresh(reloadTags);
        return;
      }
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
      if (this.section === 'retry') {
        const { player, mode } = this.filters;
        const key = JSON.stringify([player, mode, collection, this.retryGoal]);
        if (key !== this.retryKey) this.retry = undefined;
        this.retryKey = key;
        const pins = this.activePins.map(({ pin }) => pin);
        const list = this.lists[this.retryScopes[0]!] ?? emptyRetryList;
        const result = await this.client.request('retry', {
          player,
          mode,
          sample: this.sample,
          now: this.retryDate,
          goal: this.retryGoal,
          page,
          size: this.retrySize,
          collection,
          list: { ...list, pins },
        });
        if (job !== this.queryId) return;
        this.retry = result;
        this.page = result.page;
        void this.media(
          [
            ...result.suggestions.map((row) => row.score),
            ...result.pins.flatMap((row) => (row.target ? [row.target] : [])),
          ].slice(0, 100),
        );
        return;
      }
      if (this.section === 'compare') {
        const key = JSON.stringify([
          this.filters.player,
          this.playerB,
          this.filters.mode,
          collection,
          this.filters.search,
          this.unmatched,
        ]);
        if (this.comparisonKey !== key) this.comparison = undefined;
        this.comparisonKey = key;
        const result = await this.client.request('compare', {
          collection,
          left: this.filters.player,
          right: this.playerB,
          mode: this.filters.mode,
          search: this.filters.search,
          includeUnmatched: this.unmatched,
          page,
          size: this.compareSize,
        });
        if (job !== this.queryId) return;
        this.comparison = result;
        this.page = result.page;
        void this.media(
          result.rows.flatMap((row) => [row.a, row.b].filter((s): s is Score => !!s)),
          // Both plays use the same revision. Each pair displays one cover.
          result.rows.flatMap(({ a, b }) => (a?.hasArtwork ? a : (b ?? a ?? []))),
        );
        return;
      }
      if (this.filters.pattern && !this.patterns.report) {
        const ready = await this.patterns.prepare();
        if (job !== this.queryId) return;
        if (!ready) {
          this.clearResults();
          this.error = this.patterns.error || 'Open imported scores to filter by gameplay tag.';
          return;
        }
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
    this.retry = undefined;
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
    if (!player && this.section !== 'scores' && this.section !== 'map')
      player = players[0]?.value ?? '';
    this.filters = { ...filters, player };
    const other = this.resolvePlayer(second);
    this.playerB =
      other && other !== player ? other : (players.find((p) => p.value !== player)?.value ?? '');
  }
  restoreMap(screen: ScoreMapState['screen']) {
    this.map.restore(screen, this.resolvePlayer(screen.filters.player));
  }
  async setNameLinks(links: NameLink[]) {
    const groups = await this.client.request('setNameLinks', links);
    this.summary = { ...this.summary, ...groups };
    this.restorePlayers(this.filters, this.playerB);
    this.restoreMap(this.map.screen);
    this.clearResults();
    await this.refresh(this.page);
  }
  reloadCollections() {
    void this.collections.list(true);
    if (this.filters.collection && this.section !== 'map') {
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
    if (patch.mode !== undefined && patch.mode !== this.filters.mode && !('pattern' in patch))
      patch = { ...patch, pattern: null };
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
  changeResultSize(size: number) {
    const key = this.section === 'retry' ? 'retrySize' : 'compareSize';
    if (!resultSizes.includes(size) || this[key] === size) return;
    const anchor = this.page * this[key];
    this[key] = size;
    storage.set(key, String(size));
    void this.refresh(Math.floor(anchor / size));
  }
  changeComparison(list: boolean) {
    this.compareList = list;
    storage.set('compareLayout', list ? 'list' : 'cards');
  }
  changeGoal(goal: RetryGoal) {
    if (this.retryGoal === goal) return;
    this.retryGoal = goal;
    void this.refresh();
  }
  get retryReturn() {
    return this.section === 'retry' && this.mapRetry?.scoped === this.filters
      ? this.mapRetry
      : undefined;
  }
  restoreRetryReturn(saved: Workspace['retryReturn']) {
    // Restoring linked players creates a fresh filter object. Associate the
    // original Explore state only with this specific Retry history entry.
    this.mapRetry =
      saved && this.section === 'retry' ? { ...saved, scoped: this.filters } : undefined;
  }
  sectionTo(section: Section, preset?: string) {
    // Progression needs a single player and mode, while Explore may show all.
    // Keep its search and position independent of edits to the chart.
    if (this.section === 'scores' && section === 'progress') {
      this.progressReturn = {
        filters: this.filters,
        page: this.page,
        anchor: this.selectedId,
        top: window.scrollY,
      };
    } else if (section !== 'progress') {
      if (this.progressReturn) {
        this.filters = this.progressReturn.filters;
        this.page = this.progressReturn.page;
        this.selectedId = this.progressReturn.anchor;
      }
      this.progressReturn = undefined;
    }
    let preservePage = section === 'scores' && ['map', 'progress', 'scores'].includes(this.section);
    const returning = this.retryReturn;
    this.mapRetry = undefined;
    if (returning) {
      this.filters = returning.original;
      this.playerB = returning.playerB;
      this.page = returning.page;
      this.selectedId = returning.anchor;
      if (section === 'scores') preservePage = true;
    }
    if (preset !== undefined && preset !== this.filters.preset) {
      this.filters = { ...this.filters, preset, maxMisses: null, maxNon300: null };
      preservePage = false;
    }
    // A freshly pinned play can belong to another player or mode. Show its
    // retry list directly without replacing the search behind Back to scores.
    if (
      this.section === 'map' &&
      section === 'retry' &&
      this.map.score?.id === this.map.lastPinnedId
    ) {
      const original = this.filters;
      this.filters = {
        ...original,
        player: playerKey(this.map.score),
        mode: String(this.map.score.mode),
      };
      this.mapRetry = {
        original,
        scoped: this.filters,
        playerB: this.playerB,
        page: this.page,
        anchor: this.selectedId,
      };
    }
    if (this.section === 'map' && section !== 'map') this.map.leave();
    this.section = section;
    this.notice = '';
    if (section === 'map') {
      return this.refresh(this.page, this.selectedId, true);
    }
    if (!preservePage) this.page = 0;
    if (section !== 'scores') {
      const player =
        this.filters.player ||
        (section === 'retry' && this.selected ? playerKey(this.selected) : '') ||
        this.summary.players[0]?.value ||
        '';
      if (!this.mapRetry)
        this.filters = {
          ...this.filters,
          player,
          mode: this.filters.mode || String(this.selected?.mode ?? 0),
        };
      if (this.playerB === player)
        this.playerB = this.summary.players.find((p) => p.value !== player)?.value ?? '';
    }
    return this.refresh(this.page);
  }
  async analyzePatterns() {
    if (!(await this.patterns.prepare('analyze')) || this.disposed) return;
    if (this.patterns.open) void this.patterns.refresh();
    if (
      this.section === 'map' ||
      (this.filters.pattern && (this.section === 'scores' || this.section === 'progress'))
    )
      await this.refresh(this.page);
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
  get inspecting() {
    return !!this.details || this.patterns.open || this.patterns.analyzing || this.map.inspecting;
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
  pinSuggestion(score: Score) {
    if (this.pinned(score)) return;
    return this.setLists(pinRetry(this.lists, score, this.sample, this.retryGoal));
  }
  togglePin(s: Score) {
    const pin = findRetryPin(this.lists, s, this.sample, this.summary.nameLinks);
    if (this.section === 'map') this.map.lastPinnedId = pin ? '' : s.id;
    if (pin) this.updateList(pin.scope, pin.key);
    else
      this.setLists(
        pinRetry(this.lists, s, this.sample, this.section === 'retry' ? this.retryGoal : undefined),
      );
  }
  private setLists(next: RetryLists) {
    this.lists = next;
    const refresh = this.section === 'retry' ? this.refresh(this.page) : undefined;
    try {
      if (writeRetryLists(next, localStorage)) return refresh;
    } catch {
      /* Restricted storage. */
    }
    const warning = 'The retry list will only last until this window closes.';
    if (this.details) this.detailError = warning;
    else this.error = warning;
    return refresh;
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
