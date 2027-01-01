import type { ScoreClient, ScoreStore } from '@osu-toolbox/score-queries';
import type { Desktop, PatternTags } from './desktop';

// The worker owns the revision index. Keep the current graph with the library
// so a pending analysis can refresh it even if the user switches apps.
export class GameplayTags {
  open = $state(false);
  player = $state('');
  mode = $state('');
  summary = $state.raw<ReturnType<ScoreStore['patternSummary']>>();
  report = $state.raw<Omit<PatternTags, 'items' | 'gaps'>>();
  analyzing = $state(false);
  stopping = $state(false);
  processed = $state(0);
  total = $state(0);
  error = $state('');
  stopped = $state(false);
  private pending?: Promise<boolean>;
  private disposed = false;
  private request = 0;

  constructor(
    private readonly client: ScoreClient,
    private readonly desktop?: Desktop,
  ) {}

  async refresh(player = this.player, mode = this.mode, reload = false) {
    const job = ++this.request;
    this.summary = undefined;
    this.player = player;
    this.mode = mode;
    const ready = await this.prepare(reload && !this.analyzing ? 'reload' : 'cached');
    if (!ready || job !== this.request) return;
    try {
      const next = await this.client.request(
        'patternSummary',
        player,
        mode ? Number(mode) : undefined,
      );
      if (job === this.request) {
        this.mode = String(next.mode);
        this.summary = next;
      }
    } catch {
      if (job === this.request)
        this.error = 'Could not read the graph. Reopen your library to try again.';
    }
  }

  prepare(action: 'cached' | 'reload' | 'analyze' = 'cached'): Promise<boolean> {
    // Let the user browse the existing graph while local analysis is running.
    // A cache reload instead blocks new scopes until the replacement is ready.
    if (action === 'cached' && this.report && (!this.pending || this.analyzing))
      return Promise.resolve(true);
    if (this.pending) return this.pending;
    this.pending = this.load(action === 'analyze').finally(() => {
      this.pending = undefined;
      this.analyzing = this.stopping = false;
    });
    return this.pending;
  }

  private async load(analyze: boolean) {
    if (!this.desktop?.patterns || this.disposed) return false;
    this.analyzing = analyze;
    this.error = '';
    this.stopped = false;
    this.processed = this.total = 0;
    try {
      const { items, gaps, ...report } = await this.desktop.patterns(
        analyze,
        (processed, total) => {
          this.processed = processed;
          this.total = total;
        },
      );
      if (report.cancelled || this.disposed) {
        this.stopped = report.cancelled;
        return false;
      }
      await this.client.request('setPatterns', items, gaps);
      this.report = report;
      return true;
    } catch {
      this.error = analyze
        ? 'Could not analyze maps. Check your installations and let any running scan finish before trying again.'
        : 'Could not load gameplay tags. Try again when your library is ready.';
      return false;
    }
  }

  async cancel() {
    if (this.stopping || !this.analyzing) return;
    this.stopping = true;
    try {
      await this.desktop?.cancelPatterns?.();
    } catch {
      this.stopping = false;
      this.error = 'Could not stop analysis. Try again.';
    }
  }

  dispose() {
    this.disposed = true;
    this.request++;
    void this.cancel();
  }
}
