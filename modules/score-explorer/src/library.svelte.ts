import { tick } from 'svelte';
import { playback } from '@osu-toolbox/ui';
import {
  ScoreClient,
  readNameLinks,
  writeNameLinks,
  type LibrarySummary,
  type NameLink,
} from '@osu-toolbox/score-queries';
import type { Desktop, HistoryChoice, Progress, ScanMode, Control } from './desktop';
import { storage, reason } from './play';
import { preview } from './preview';
import { Workspace, type Kind } from './workspace.svelte';

export class LibrarySession {
  readonly desktop?: Desktop;
  current = $state.raw<Workspace>();
  libraryId = 0;
  settings = $state(false);
  choices = $state.raw<HistoryChoice[]>([]);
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
  private checking = false;
  closed = $state(false);
  configured = $state(false);
  private retry?: () => Promise<void>;
  private nameLinks = readNameLinks();
  constructor(
    desktop?: Desktop,
    private readonly isVisible: () => boolean = () => true,
  ) {
    this.desktop = desktop;
  }
  async start() {
    if (!this.desktop || this.disposed || this.busy || this.current || this.checking) return;
    this.checking = true;
    clearTimeout(this.timer);
    try {
      const status = await this.desktop.storage();
      if (this.disposed || this.current || this.busy || !status) return;
      if (this.retry && this.error) {
        this.retry = undefined;
        this.error = '';
      }
      this.choices = status.choices;
      if (this.choices.length || this.settings || this.closed) return;
      // The shared history is authoritative even after closing a library or
      // trying a sample in an earlier session. Never wait for a scan to read it.
      if (status.ready) {
        await this.open('managed');
        return;
      }
      const sources = await this.desktop.sources();
      if (this.disposed || this.current || this.busy || this.settings || this.closed) return;
      this.configured = sources.length > 0;
      if (storage.get('managed') === 'yes') await this.open('managed');
      else if (this.configured) await this.poll();
      else this.timer = setTimeout(() => void this.onFocus(), 5000);
    } catch (e) {
      if (!this.disposed && !this.current) {
        this.error = reason(e);
        this.retry = () => this.start();
      }
    } finally {
      this.checking = false;
    }
  }
  async adopt(token: string) {
    await this.run(
      'Copying and verifying scores',
      async () => {
        await this.desktop?.adopt(token);
        this.choices = [];
        await this.replace('managed');
      },
      () => this.start(),
    );
  }
  async scoresUpdated() {
    if (this.disposed || !this.isVisible()) return;
    if (this.current?.kind === 'managed') {
      this.deferredRefresh = true;
      await this.poll();
    } else if (!this.current && !this.busy) {
      await this.start();
    }
  }
  async onFocus() {
    if (this.busy || this.disposed || !this.isVisible() || this.error || this.closed) return;
    if (this.current?.kind === 'managed') await this.poll();
    else if (!this.current) await this.start();
  }
  async focus(top = 0) {
    await tick();
    if (this.disposed || !this.isVisible()) return;
    document.getElementById('main')?.focus({ preventScroll: true });
    window.scrollTo(0, top);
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
  stopOpening() {
    // The shared profile stays available to the other apps. Ignore only
    // this window's pending snapshot and leave the current view intact.
    this.cancelled = true;
  }
  private async replace(kind: Kind, preserve = false, background = false) {
    const desktop = this.desktop;
    if ((kind === 'managed' && !desktop) || this.cancelled || this.disposed) return;
    const client = new ScoreClient();
    let next: Workspace | undefined;
    try {
      let summary: LibrarySummary;
      let calculator = 'lazer';
      if (kind === 'managed') {
        const snapshot = await desktop!.snapshot();
        if (this.cancelled || this.disposed) return;
        const result = await client.request('load', snapshot, undefined, this.nameLinks);
        summary = result.summary;
        calculator = result.library.calculator ?? 'lazer';
      } else {
        summary = await client.request('closed', preview());
      }
      if (this.cancelled || this.disposed) return;
      next = new Workspace(client, kind, summary, calculator, desktop);
      const old = this.current;
      if (preserve && old?.kind === kind) {
        next.size = old.size;
        next.table = old.table;
        next.section = old.section;
        next.progressReturn = old.progressReturn;
        next.compareSize = old.compareSize;
        next.retrySize = old.retrySize;
        next.compareList = old.compareList;
        next.retryGoal = old.retryGoal;
        next.unmatched = old.unmatched;
        next.restorePlayers(old.filters, old.playerB);
        next.restoreMap(old.map.screen);
      }
      await next.refresh(preserve ? old?.page : 0, preserve ? old?.selectedId : '');
      if (next.error) throw next.error;
      if (this.cancelled || this.disposed) return;
      if (background && old?.inspecting) {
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
      if (!preserve || old?.kind !== kind) this.libraryId++;
      this.closed = false;
      this.current = next;
      old?.dispose();
      if (!background) this.settings = false;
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
    this.libraryId++;
    this.closed = true;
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
    if (this.desktop && !this.choices.length) await this.poll();
  }
  async setNameLinks(links: NameLink[]) {
    const view = this.current;
    if (view?.kind !== 'managed') return;
    await this.run('Updating player names', async () => {
      await view.setNameLinks(links);
      this.nameLinks = view.summary.nameLinks.map(({ from, to }) => ({ from, to }));
      if (!writeNameLinks(this.nameLinks))
        this.error = 'Player name changes will only last until this window closes.';
    });
  }
  async scan(mode: ScanMode | 'file' = 'incremental') {
    if (!this.desktop || this.busy) return;
    if (this.choices.length) return;
    try {
      if (mode !== 'file' && !(await this.desktop.sources()).length) {
        await this.showSettings();
        this.message = 'Add an installation to start your first scan.';
        return;
      }
    } catch {
      this.error = 'Could not read your installations. Try again in Library & settings.';
      return;
    }
    await this.run(
      'Scanning scores',
      async () => {
        const task = mode === 'file' ? this.desktop!.importFile?.() : this.desktop!.scan(mode);
        if (!task) return;
        playback.scanning = true;
        void this.poll();
        const result = await task.finally(() => {
          playback.scanning = false;
        });
        if (!result) return;
        if (
          (!result.cancelled || result.completed) &&
          (!result.skipped || this.current?.kind !== 'managed')
        ) {
          playback.invalidate();
          await this.replace('managed', true);
        }
        this.message = result.cancelled
          ? 'Scan stopped. Completed folders are saved.'
          : result.skipped
            ? 'Your library is up to date.'
            : result.newScores.toLocaleString() +
              (mode === 'file'
                ? ' new scores from the selected file'
                : ' new scores · ' + result.completed + ' folders scanned');
        this.error = result.errors.join(' ');
      },
      () => this.scan(mode),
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
        (progress.changed ||
          this.deferredRefresh ||
          calc.updates.length ||
          (previous?.calculation.running && !calc.running))
      ) {
        // Progress drains calculation updates. Keep the visible page stable during
        // inspection, then pick up any deferred updates from the finished snapshot.
        if (view.inspecting || (progress.changed && this.busy)) this.deferredRefresh = true;
        else if (!calc.running && !this.busy) {
          // Reload once on completion. This also picks up patches consumed while switching libraries.
          this.deferredRefresh = false;
          await this.run('Updating calculations', () => this.replace('managed', true, true));
        } else if (calc.updates.length) {
          const result = await view.client.request('patch', [], calc.updates, view.calculator);
          if (result.changed && this.current === view) {
            if (view.inspecting) this.deferredRefresh = true;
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
    } else if (
      this.epoch === epoch &&
      id === this.request &&
      !this.disposed &&
      this.current?.kind === 'managed'
    ) {
      this.timer = setTimeout(() => void this.poll(), 3000);
    } else if (
      this.epoch === epoch &&
      id === this.request &&
      !this.disposed &&
      !this.current &&
      !this.settings &&
      !this.closed &&
      !this.busy
    ) {
      // A sibling may finish the first import without a local update event.
      this.timer = setTimeout(() => void this.onFocus(), 5000);
    }
  }
}
