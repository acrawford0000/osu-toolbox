import { tick } from 'svelte';
import { playback } from '@osu-toolbox/ui';
import {
  ScoreClient,
  validNameLink,
  type LibrarySummary,
  type NameLink,
} from '@osu-toolbox/score-queries';
import type {
  Desktop,
  Source,
  SourceChoice,
  DetectedSource,
  Progress,
  ScanMode,
  Control,
} from './desktop';
import { storage, reason } from './play';
import { preview } from './preview';
import { Workspace, type Kind } from './workspace.svelte';

export class LibrarySession {
  readonly desktop?: Desktop;
  current = $state.raw<Workspace>();
  libraryId = 0;
  settings = $state(false);
  sources = $state.raw<Source[]>([]);
  detected = $state.raw<DetectedSource[]>();
  sourceError = $state(false);
  sourceRevision = -1;
  private sourceRequest = 0;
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
  private nameLinks = storage.list<NameLink>('nameLinks', validNameLink);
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
        const result = await client.request(
          'load',
          await desktop!.snapshot(),
          undefined,
          this.nameLinks,
        );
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
        next.size = old.size;
        next.table = old.table;
        next.section = old.section;
        next.compareSize = old.compareSize;
        next.retrySize = old.retrySize;
        next.compareList = old.compareList;
        next.retryGoal = old.retryGoal;
        next.unmatched = old.unmatched;
        next.restorePlayers(old.filters, old.playerB);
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
      if (!preserve || old?.kind !== kind) this.libraryId++;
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
    this.detected = undefined;
    void this.refreshSources();
    await this.focus();
    await this.poll();
  }
  async setNameLinks(links: NameLink[]) {
    const view = this.current;
    if (view?.kind !== 'managed') return;
    await this.run('Updating player names', async () => {
      await view.setNameLinks(links);
      this.nameLinks = view.summary.nameLinks.map(({ from, to }) => ({ from, to }));
      if (!storage.set('nameLinks', JSON.stringify(this.nameLinks)))
        this.error = 'Player name changes will only last until this window closes.';
    });
  }
  async refreshSources() {
    if (!this.desktop) return;
    const request = ++this.sourceRequest;
    this.sourceRevision = playback.revision;
    try {
      const sources = await this.desktop.sources();
      if (request !== this.sourceRequest || this.disposed) return;
      this.sourceError = false;
      this.sources = sources;
      this.detected = this.detected?.map((item) => ({
        ...item,
        added: sources.some(({ id }) => id === item.id),
      }));
    } catch {
      if (request === this.sourceRequest) this.sourceError = true;
    }
  }
  detect() {
    return this.run('Looking for installations', async () => {
      if (!this.desktop) return;
      this.detected = undefined;
      try {
        this.detected = await this.desktop.detect();
      } catch {
        this.error =
          'Could not detect installations. Try again or use Add installation to choose a folder.';
      }
    });
  }
  add(choice: SourceChoice | { id: string }) {
    const detected = 'id' in choice;
    return this.run(detected ? 'Adding installation' : 'Choosing installation', async () => {
      if (!this.desktop) return;
      const added = detected
        ? await this.desktop.addDetected(choice.id)
        : await this.desktop.add(choice);
      if (!added && !detected) return;
      if (added) playback.invalidate();
      await this.refreshSources();
      this.message = added
        ? 'Installation saved. Select Scan scores to import plays.'
        : 'This folder was not added. Detect installations again or choose the folder manually.';
    });
  }
  remove(id: string) {
    return this.run('Removing installation', async () => {
      if (!this.desktop) return;
      await this.desktop.remove(id);
      playback.invalidate();
      await this.refreshSources();
      this.message = 'Installation removed. Imported scores were kept.';
    });
  }
  async scan(mode: ScanMode = 'incremental') {
    if (!this.desktop || this.busy) return;
    if (!this.sources.length || this.sourceRevision !== playback.revision || this.sourceError) {
      await this.refreshSources();
      if (this.sourceError) {
        this.error = 'Could not read your installations. Try again in Library & settings.';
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
        playback.scanning = true;
        void this.poll();
        const result = await task.finally(() => {
          playback.scanning = false;
        });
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
          this.deferredRefresh = false;
          await this.run('Updating calculations', () => this.replace('managed', true, true));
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
