import { tick } from 'svelte';
import { playback } from '@osu-toolbox/ui';
import { ScoreClient, type LibrarySummary } from '@osu-toolbox/score-queries';
import type { Desktop, Source, Progress, ScanMode, Control } from './desktop';
import { storage, reason } from './play';
import { preview } from './preview';
import { Workspace, type Kind } from './workspace.svelte';

export class LibrarySession {
  readonly desktop?: Desktop;
  current = $state.raw<Workspace>();
  settings = $state(false);
  sources = $state.raw<Source[]>([]);
  progress = $state.raw<Progress>();
  busy = $state('');
  message = $state('');
  error = $state('');
  private cancelled = false;
  private timer?: ReturnType<typeof setTimeout>;
  private epoch = 0;
  private request = 0;
  private deferredRefresh = false;
  private disposed = false;
  private retry?: () => Promise<void>;
  constructor(
    desktop?: Desktop,
    private readonly isVisible: () => boolean = () => true,
  ) {
    this.desktop = desktop;
  }
  async start() {
    if (this.desktop && storage.get('managed') === 'yes') await this.open('managed');
  }
  async focus() {
    await tick();
    if (this.disposed || !this.isVisible()) return;
    document.getElementById('main')?.focus();
    window.scrollTo(0, 0);
  }
  private async run(title: string, task: () => Promise<void>, retry?: () => Promise<void>) {
    if (this.busy) return;
    this.busy = title;
    this.cancelled = false;
    this.error = '';
    this.message = '';
    this.retry = retry;
    try {
      await task();
    } catch (e) {
      if (!this.cancelled) this.error = reason(e);
    } finally {
      this.busy = '';
    }
  }
  open(kind: Kind): Promise<void> {
    return this.run(
      'Opening library',
      () => this.replace(kind),
      () => this.open(kind),
    );
  }
  get canRetry() {
    return !!this.retry;
  }
  again() {
    return this.retry?.();
  }
  async stopOpening() {
    this.cancelled = true;
    try {
      await this.desktop?.cancel();
    } catch {
      this.error = 'Cancelled. Any late result will be ignored.';
    }
  }
  private async replace(kind: Kind, preserve = false, background = false) {
    const desktop = this.desktop;
    if (kind !== 'sample' && !desktop) return;
    const rows = kind === 'closed' ? await desktop!.open() : undefined;
    if (rows === null || this.cancelled || this.disposed) return;
    const client = new ScoreClient();
    let next: Workspace | undefined;
    try {
      let summary: LibrarySummary;
      let calculator = 'lazer';
      if (kind === 'managed') {
        const result = await client.request('load', await desktop!.snapshot());
        summary = result.summary;
        calculator = result.library.calculator ?? 'lazer';
      } else {
        if (kind === 'closed') calculator = rows?.[0]?.calculator ?? 'rosu';
        summary = await client.request('closed', rows ?? preview());
      }
      if (this.cancelled || this.disposed) return;
      next = new Workspace(client, kind, summary, calculator, desktop);
      const old = this.current;
      if (preserve && old?.kind === kind) {
        next.filters = old.filters;
        next.size = old.size;
        next.table = old.table;
        next.section = old.section;
        next.playerB = old.playerB;
      }
      await next.refresh(preserve ? old?.page : 0, preserve ? old?.selectedId : '');
      if (next.error) throw next.error;
      if (this.cancelled || this.disposed) return;
      if (background && old?.details) {
        this.deferredRefresh = true;
        return;
      }
      // A recalculation swaps workers and remounts the results. Preserve the
      // current viewport and keyboard target while the old markup is detached.
      const position =
        background && this.isVisible()
          ? { top: window.scrollY, focusId: document.activeElement?.id }
          : undefined;
      this.deferredRefresh = false;
      this.current = next;
      old?.dispose();
      this.settings = false;
      storage.set('managed', kind === 'managed' ? 'yes' : 'no');
      this.epoch++;
      if (kind === 'managed') void this.poll();
      if (!background) await this.focus();
      else if (position) {
        await tick();
        if (this.disposed || !this.isVisible()) return;
        window.scrollTo(0, position.top);
        if (position.focusId)
          document.getElementById(position.focusId)?.focus({ preventScroll: true });
      }
    } finally {
      if (!next) client.close();
      else if (this.current !== next) next.dispose();
    }
  }
  close() {
    this.epoch++;
    clearTimeout(this.timer);
    this.current?.dispose();
    this.current = undefined;
    this.deferredRefresh = false;
    this.error = '';
    this.message = '';
    this.settings = false;
    storage.set('managed', 'no');
    void this.focus();
  }
  dispose() {
    this.disposed = true;
    this.epoch++;
    clearTimeout(this.timer);
    this.current?.dispose();
  }
  async showSettings() {
    this.settings = true;
    this.error = '';
    this.message = '';
    this.retry = undefined;
    await this.focus();
    if (!this.desktop) return;
    try {
      this.sources = await this.desktop.sources();
      await this.poll();
    } catch (e) {
      this.error = reason(e);
    }
  }
  async add(source: Source) {
    await this.run('Choosing installation', async () => {
      if (!this.desktop || !(await this.desktop.add(source))) return;
      playback.invalidate();
      this.sources = await this.desktop.sources();
      this.message = 'Installation saved. Scan to import plays.';
    });
  }
  remove(index: number) {
    return this.run('Removing installation', async () => {
      if (!this.desktop) return;
      await this.desktop.remove(index);
      playback.invalidate();
      this.sources = await this.desktop.sources();
      this.message = 'Installation removed. Imported scores were kept.';
    });
  }
  async scan(mode: ScanMode = 'incremental') {
    if (!this.desktop || this.busy) return;
    if (!this.sources.length) {
      try {
        this.sources = await this.desktop.sources();
      } catch (e) {
        this.error = reason(e);
        return;
      }
      if (!this.sources.length) {
        await this.showSettings();
        this.message = 'Add an installation to start your first scan.';
        return;
      }
    }
    await this.run(
      'Scanning scores',
      async () => {
        const task = this.desktop!.scan(mode);
        void this.poll();
        const result = await task;
        if (!result.cancelled || result.completed) {
          playback.invalidate();
          await this.replace('managed', true);
        }
        this.message = result.cancelled
          ? 'Scan stopped. Completed folders are saved.'
          : result.skipped
            ? 'Your library is up to date.'
            : result.newScores.toLocaleString() +
              ' new scores · ' +
              result.completed +
              ' folders scanned';
        this.error = result.errors.join(' ');
      },
      () => this.scan(),
    );
    await this.poll();
  }
  async control(action: Control | 'discard', calculation = false) {
    if (!this.desktop) return;
    try {
      if (calculation && action !== 'discard') await this.desktop.controlCalculator(action);
      else await this.desktop.control(action);
      await this.poll();
    } catch (e) {
      this.error = reason(e);
    }
  }
  calculator(value: 'lazer' | 'rosu') {
    return this.run('Changing calculator', async () => {
      await this.desktop?.calculator(value);
      await this.replace('managed', true);
    });
  }
  private async poll() {
    if (!this.desktop || this.disposed) return;
    clearTimeout(this.timer);
    const epoch = this.epoch;
    const id = ++this.request;
    try {
      const progress = await this.desktop.progress();
      if (this.epoch !== epoch || id !== this.request) return;
      const previous = this.progress;
      this.progress = progress;
      const calc = progress.calculation;
      const view = this.current;
      if (
        view?.kind === 'managed' &&
        this.busy !== 'Scanning scores' &&
        (this.deferredRefresh ||
          calc.updates.length ||
          (previous?.calculation.running && !calc.running))
      ) {
        // Progress drains calculation updates. Keep the visible page stable during
        // inspection, then pick up any deferred updates from the finished snapshot.
        if (view.details) this.deferredRefresh = true;
        else if (!calc.running && !this.busy) {
          // Reload once on completion. This also picks up patches consumed while switching libraries.
          const wasSettings = this.settings;
          this.deferredRefresh = false;
          await this.run('Updating calculations', () => this.replace('managed', true, true));
          if (wasSettings) this.settings = true;
        } else if (calc.updates.length) {
          const result = await view.client.request('patch', [], calc.updates, view.calculator);
          if (result.changed && this.current === view) {
            if (view.details) this.deferredRefresh = true;
            else await view.refresh(view.page);
          }
        }
      }
    } catch (e) {
      if (this.epoch === epoch && id === this.request) this.error = reason(e);
    }
    if (
      this.epoch === epoch &&
      id === this.request &&
      !this.disposed &&
      (this.deferredRefresh ||
        this.busy === 'Scanning scores' ||
        this.progress?.calculation.running ||
        (this.progress?.calculation.updates.length ?? 0) >= 1000 ||
        ['running', 'cancelling', 'paused'].includes(this.progress?.scan.phase ?? ''))
    ) {
      this.timer = setTimeout(() => void this.poll(), 600);
    }
  }
}
