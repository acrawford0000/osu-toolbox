import {
  ScoreClient,
  defaultFilters,
  attemptKey,
  playerKey,
  retryScope,
  readRetryLists,
  writeRetryLists,
  pinRetry,
  emptyRetryList,
  type Score,
  type QueryResult,
  type Query,
  type LibrarySummary,
  type Filters,
  type ScoreStore,
  type RetryLists,
  type Metric,
  type ComparePage,
} from '@osu-toolbox/score-queries';
import type { Desktop, RemoteReplay } from './desktop';
import { storage, reason, type SavedSearch } from './play';
import { illustration } from './preview';

type Attempts = ReturnType<ScoreStore['attempts']>;
export type Kind = 'managed' | 'sample' | 'closed';
export type Section = 'scores' | 'progress' | 'compare' | 'retry';

function readLists() {
  try {
    return readRetryLists(localStorage);
  } catch {
    return {};
  }
}

export class Workspace {
  readonly client: ScoreClient;
  readonly kind: Kind;
  readonly desktop?: Desktop;
  readonly summary: LibrarySummary;
  readonly calculator: string;
  error = $state('');
  notice = $state('');
  section = $state<Section>('scores');
  filters = $state.raw<Filters>({ ...defaultFilters, mode: '' });
  result = $state.raw<QueryResult>();
  loading = $state(false);
  page = $state(0);
  table = $state(storage.get('view') === 'table');
  inspector = $state(true);
  expanded = $state(true);
  size = $derived(!this.table && this.inspector ? 6 : 8);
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
    this.kind = kind;
    this.summary = summary;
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
    this.mediaId++;
    clearTimeout(this.timer);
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
    const id = this.selectedId;
    const token = ++this.attemptId;
    this.chosen = chosen;
    this.historyPage = page;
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
      if (token === this.attemptId) this.error = 'Could not read the attempt history.';
    }
  }
  choose(id: string) {
    if (this.selectedId === id) return;
    this.selectedId = id;
    this.anyMods = false;
    this.chosen = '';
    this.reference = 'previous';
    this.remote = undefined;
    this.history = undefined;
    this.historyPage = 0;
    this.notice = '';
    void this.attempts();
  }
  async refresh(page = 0, anchor = this.selectedId): Promise<void> {
    clearTimeout(this.timer);
    const job = ++this.queryId;
    this.loading = true;
    this.error = '';
    try {
      if (this.section === 'compare') {
        this.comparison = undefined;
        const result = await this.client.request('compare', {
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
      const result = await this.client.request('query', {
        requestId: job,
        filters: this.filters,
        page,
        size: this.size,
        metric: this.metric,
        bucket: this.bucket,
        unique: this.unique,
        progression: this.section === 'progress',
      });
      if (job !== this.queryId) return;
      if (!result.rows.length && page > 0 && result.total) {
        return this.refresh(Math.max(0, Math.ceil(result.total / this.size) - 1), anchor);
      }
      this.result = result;
      this.page = page;
      const id = result.ids.includes(anchor) ? anchor : (result.ids[0] ?? '');
      if (id !== this.selectedId) this.choose(id);
      else if (id && !this.history) void this.attempts();
      void this.media(result.rows);
    } catch {
      if (job === this.queryId)
        this.error = 'The search worker stopped. Reopen your library to retry.';
    } finally {
      if (job === this.queryId) this.loading = false;
    }
  }
  patch(patch: Partial<Filters>, delay = false) {
    this.filters = { ...this.filters, ...patch };
    this.notice = '';
    if (delay) {
      clearTimeout(this.timer);
      this.queryId++;
      this.loading = true;
      this.timer = setTimeout(() => void this.refresh(), 110);
    } else void this.refresh();
  }
  changeView(table: boolean, inspector = this.inspector) {
    const rank =
      this.page * this.size + Math.max(0, this.result?.ids.indexOf(this.selectedId) ?? 0);
    this.table = table;
    this.inspector = inspector;
    this.expanded = true;
    storage.set('view', table ? 'table' : 'cards');
    return this.refresh(Math.floor(rank / this.size));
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
      this.expanded = true;
      this.inspector = true;
      this.filters = {
        ...defaultFilters,
        player: playerKey(s),
        mode: String(s.mode),
        search: s.mapHash || s.title,
      };
      const rank = await this.client.request('rank', this.filters, id);
      if (this.disposed) return;
      await this.refresh(Math.floor(Math.max(rank, 0) / this.size), id);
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
  pinScope(s: Score) {
    return retryScope(playerKey(s), String(s.mode), this.sample);
  }
  pinned(s: Score) {
    return this.lists[this.pinScope(s)]?.pins.some((p) => p.key === attemptKey(s)) ?? false;
  }
  updateList(scope: string, key: string, toggle = false) {
    const list = this.lists[scope] ?? emptyRetryList;
    const pins = toggle
      ? list.pins.map((p) => (p.key === key ? { ...p, done: !p.done } : p))
      : list.pins.filter((p) => p.key !== key);
    this.setLists({ ...this.lists, [scope]: { ...list, pins } });
  }
  togglePin(s: Score) {
    if (this.pinned(s)) this.updateList(this.pinScope(s), attemptKey(s));
    else this.setLists(pinRetry(this.lists, s, this.sample));
  }
  private setLists(next: RetryLists) {
    this.lists = next;
    try {
      if (writeRetryLists(next, localStorage)) return;
    } catch {
      /* Restricted storage. */
    }
    this.error = 'The retry list will only last until this window closes.';
  }
  async replay(id: string, online = false, check = false) {
    if (this.busy || !this.desktop) return;
    this.busy = true;
    this.notice = '';
    this.error = '';
    const token = this.mediaId;
    try {
      if (check) {
        const result = await this.desktop.check(id);
        if (token === this.mediaId && this.selectedId === id) this.remote = { id, check: result };
      } else {
        const saved = await this.desktop.exportReplay(id, online);
        if (saved) this.notice = 'Replay exported.';
      }
    } catch (e) {
      this.error = reason(e);
    } finally {
      this.busy = false;
    }
  }
}
