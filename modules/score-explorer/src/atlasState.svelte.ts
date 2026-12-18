import type { AtlasCamera } from '@osu-toolbox/ui';
import type {
  PatternEntry,
  Score,
  ScoreClient,
  ScoreMapData,
  ScoreMapFilters,
} from '@osu-toolbox/score-queries';
import type { GameplayTags } from './patterns.svelte';

const initial: ScoreMapFilters = {
  search: '',
  player: '',
  mode: '',
  source: '',
  result: '',
  tag: '',
  estimated: true,
};
export const attemptsPerPage = 8;

// Browser history keeps only this small snapshot. A new score worker can
// restore the same play by ID even if a scan reordered the canonical scores.
type MapScreen = {
  filters: ScoreMapFilters;
  selectedId: string;
  camera?: AtlasCamera;
  list: boolean;
  page: number;
  size: number;
};

export class ScoreMapState {
  filters = $state.raw<ScoreMapFilters>(initial);
  data = $state.raw<ScoreMapData>();
  matches = $state.raw<Uint32Array>(new Uint32Array());
  camera = $state.raw<AtlasCamera>();
  selectedId = $state('');
  lastPinnedId = '';
  selected = $state(-1);
  score = $state.raw<Score>();
  pattern = $state.raw<PatternEntry>();
  list = $state(false);
  page = $state(0);
  size = $state(20);
  rows = $state.raw<Score[]>([]);
  attempts = $state.raw<Uint32Array>(new Uint32Array());
  attemptPage = $state(0);
  attemptRows = $state.raw<Score[]>([]);
  attemptsOpen = $state(false);
  filtersOpen = $state(false);
  helpOpen = $state(false);
  loading = $state(false);
  error = $state('');
  private estimated?: boolean;
  private report?: GameplayTags['report'];
  private request = 0;
  private selection = 0;
  private rowJobs = { list: 0, attempts: 0 };
  private timer?: ReturnType<typeof setTimeout>;
  private artwork?: ReturnType<typeof setTimeout>;

  constructor(
    private readonly client: ScoreClient,
    private readonly tags: GameplayTags,
    private readonly managed: boolean,
    private readonly cover: (score?: Score) => void,
  ) {}

  get screen(): MapScreen {
    const { filters, selectedId, camera, list, page, size } = this;
    return { filters, selectedId, camera, list, page, size };
  }

  restore(screen: MapScreen, player: string) {
    this.filters = { ...screen.filters, player };
    this.selectedId = screen.selectedId;
    this.camera = screen.camera;
    this.list = screen.list;
    this.size = screen.size;
    this.page = screen.page;
  }

  get inspecting() {
    return this.attemptsOpen || this.helpOpen || this.filtersOpen;
  }

  get overlay() {
    if (this.attemptsOpen) return 'map-attempts';
    if (this.filtersOpen) return 'map-filters';
    if (this.helpOpen) return 'map-help';
  }

  leave() {
    this.lastPinnedId = '';
    this.request++;
    this.selection++;
    this.rowJobs.list++;
    this.rowJobs.attempts++;
    this.filtersOpen = this.helpOpen = this.attemptsOpen = false;
    this.loading = false;
    clearTimeout(this.timer);
    clearTimeout(this.artwork);
  }

  // Reuse the layout for every search and page. Only replacing the worker,
  // changing the tag index or including estimates changes the coordinates.
  async refresh(reload = false, focus = false) {
    clearTimeout(this.timer);
    const job = ++this.request;
    this.loading = true;
    this.error = '';
    try {
      if (this.managed && (reload || !this.tags.error)) {
        await this.tags.prepare(reload && !this.tags.analyzing ? 'reload' : 'cached');
        if (job !== this.request) return;
      }
      const filters = this.filters;
      const report = this.tags.report;
      const data =
        this.data && this.estimated === filters.estimated && this.report === report
          ? this.data
          : await this.client.request('scoreMap', filters.estimated);
      if (job !== this.request) return;
      const matches = await this.client.request('mapMatches', filters);
      if (job !== this.request) return;
      const regrouped = this.data && this.data !== data;
      this.data = data;
      this.report = report;
      this.estimated = filters.estimated;
      this.matches = matches;
      this.rows = [];
      const previous = this.selectedId ? data.ids.indexOf(this.selectedId) : -1;
      const position = previous < 0 ? -1 : matches.indexOf(previous);
      const index = position < 0 ? matches[0] : previous;
      this.page = Math.floor(Math.max(0, position) / this.size);
      this.loading = false;
      if (index === undefined) {
        this.selection++;
        clearTimeout(this.artwork);
        this.selected = -1;
        this.score = undefined;
        this.pattern = undefined;
        this.attemptsOpen = false;
        this.cover();
        return;
      }
      // Estimate changes and completed analysis can move the same play to
      // another region. Keep it on screen without changing the zoom level.
      if (regrouped && this.camera && this.camera.zoom > 1)
        this.camera = { x: data.x[index]!, y: data.y[index]!, zoom: this.camera.zoom };
      await Promise.all([
        this.select(index, focus || (previous >= 0 && position < 0)),
        this.list && this.readRows(this.page),
      ]);
    } catch {
      if (job === this.request)
        this.error = 'Could not load the score map. Try again or reopen your library.';
    } finally {
      if (job === this.request) this.loading = false;
    }
  }

  patch(patch: Partial<ScoreMapFilters>, delay = false) {
    this.filters = { ...this.filters, ...patch };
    const focus = !!this.filters.search.trim();
    if (!delay) return void this.refresh(false, focus);
    clearTimeout(this.timer);
    this.request++;
    this.loading = true;
    this.timer = setTimeout(() => void this.refresh(false, focus), 120);
  }

  reset() {
    this.patch({ ...initial, estimated: this.filters.estimated });
  }

  async select(index: number, focus = false) {
    const id = this.data?.ids[index];
    if (!id || !this.matches.includes(index)) return;
    const job = ++this.selection;
    if (id !== this.selectedId) this.lastPinnedId = '';
    clearTimeout(this.artwork);
    this.selected = index;
    this.selectedId = id;
    if (focus && this.data) {
      this.camera = {
        x: this.data.x[index]!,
        y: this.data.y[index]!,
        zoom: Math.max(3, this.camera?.zoom ?? 1),
      };
    }
    try {
      const [[score], attempts, pattern] = await Promise.all([
        this.client.request('lookup', [id]),
        this.client.request('mapAttempts', id),
        this.client.request('patternFor', id),
      ]);
      if (job !== this.selection) return;
      if (!score) throw Error('This play is no longer in the library.');
      this.score = score;
      this.attempts = attempts;
      this.pattern = pattern;
      if (this.attemptsOpen) this.showAttempts(true);
      // Rapid keyboard navigation should never enqueue a cover per keystroke.
      this.artwork = setTimeout(() => this.cover(score), 70);
      return score;
    } catch {
      if (job === this.selection) this.error = 'Could not open that play. Refresh the score map.';
    }
  }

  async changeList(list: boolean) {
    if (this.list === list) return;
    this.list = list;
    this.rowJobs.list++;
    if (list) {
      const position = this.matches.indexOf(this.selected);
      await this.readRows(Math.floor(Math.max(0, position) / this.size));
    }
  }

  async readRows(page: number, attempts = false) {
    const data = this.data;
    if (!data) return;
    const table = attempts ? 'attempts' : 'list';
    const job = ++this.rowJobs[table];
    const indices = attempts ? this.attempts : this.matches;
    const size = attempts ? attemptsPerPage : this.size;
    const start = page * size;
    const ids = Array.from(indices.subarray(start, start + size), (i) => data.ids[i]!);
    try {
      const rows = await this.client.request('lookup', ids);
      if (job !== this.rowJobs[table] || indices !== (attempts ? this.attempts : this.matches))
        return;
      if (attempts) {
        this.attemptPage = page;
        this.attemptRows = rows;
      } else {
        this.page = page;
        this.rows = rows;
        const first = indices[start];
        if (first !== undefined && !ids.includes(this.selectedId)) await this.select(first, true);
      }
    } catch {
      if (job === this.rowJobs[table]) {
        this.attemptsOpen = false;
        this.error = 'Could not load these plays. Try again.';
      }
    }
  }

  changeSize(size: number) {
    this.size = size;
    this.rows = [];
    const position = this.matches.indexOf(this.selected);
    void this.readRows(Math.floor(Math.max(0, position) / size));
  }

  showAttempts(open: boolean) {
    this.attemptsOpen = open;
    this.rowJobs.attempts++;
    if (open) {
      const position = this.attempts.indexOf(this.selected);
      this.attemptRows = [];
      void this.readRows(Math.floor(Math.max(0, position) / attemptsPerPage), true);
    }
  }

  async chooseAttempt(index: number) {
    this.showAttempts(false);
    const position = this.matches.indexOf(index);
    if (position < 0) {
      // The button explicitly asks to clear filters for an excluded play. The
      // worker already restricted attempts to this player, mode and revision.
      this.selectedId = this.data!.ids[index]!;
      this.filters = { ...this.filters, search: '', tag: '', source: '', result: '' };
      return this.refresh(false, true);
    }
    await this.select(index, true);
    if (this.list) await this.readRows(Math.floor(position / this.size));
  }
}
