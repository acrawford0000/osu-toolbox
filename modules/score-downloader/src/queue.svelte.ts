import { message, type Downloader, type Folder, type Score } from './model';
type Item = {
  score: Score;
  status: 'Pending' | 'Saving' | 'Saved' | 'Sent' | 'Partial' | 'Failed';
  detail: string;
  retry?: 'stable' | 'lazer' | 'none' | null;
  previous?: string;
};
export class Downloads {
  items = $state<Item[]>([]);
  folder = $state<Folder>();
  running = $state(false);
  stopping = $state(false);
  error = $state('');
  wait = $state(0);
  finished = $derived(this.items.filter((i) => i.status === 'Saved' || i.status === 'Sent').length);
  failed = $derived(this.items.filter((i) => i.status === 'Failed').length);
  partial = $derived(this.items.filter((i) => i.status === 'Partial').length);
  issue = $derived(this.items.find((i) => i.status === 'Partial' || i.status === 'Failed'));
  retryable = $derived(this.items.some((i) => this.canRetry(i)));
  private canRetry(item: Item) {
    return (item.status === 'Failed' || item.status === 'Partial') && item.retry !== 'none';
  }
  pending = $derived(this.items.filter((i) => i.status === 'Pending').length);
  private next = 0;
  active = $derived(this.items.filter((i) => i.status === 'Saving'));
  private wakes = new Set<() => void>();
  cancel() {
    this.stopping = true;
    for (const wake of this.wakes) wake();
  }
  async start(api: Downloader, scores: Score[], destination?: Folder, ready?: () => void) {
    if (this.running) return;
    this.error = '';
    const eligible = [...new Map(scores.filter((s) => s.hasReplay).map((s) => [s.id, s])).values()];
    if (!eligible.length) return;
    this.running = true;
    this.stopping = false;
    try {
      const folder = destination ?? (await api.folder());
      if (!folder || this.stopping) return;
      const token = folder.game
        ? await api.authorize(folder.token, eligible.length, folder.secondary)
        : folder.token;
      if (!token || this.stopping) return;
      this.folder = folder;
      this.items = eligible.map((score) => ({ score, status: 'Pending', detail: '' }));
      await this.run(api, token, ready);
    } catch (e) {
      this.error = message(e);
    } finally {
      this.running = false;
    }
  }
  async resume(api: Downloader, failed: boolean) {
    if (!this.folder || this.running) return;
    this.stopping = false;
    this.running = true;
    try {
      const items = this.items.filter(
        (i) => i.status === 'Pending' || (failed && this.canRetry(i)),
      );
      if (!items.length) return;
      // Authorize each distinct outstanding destination once. A successful
      // or already-sent half of a pair must never be launched again.
      const folder = this.folder;
      for (const key of new Set(items.map((item) => item.retry ?? 'all'))) {
        const group = items.filter((item) => (item.retry ?? 'all') === key);
        const target = key === 'lazer' ? (folder.secondary ?? folder.token) : folder.token;
        const token = folder.game
          ? await api.authorize(target, group.length, key === 'all' ? folder.secondary : undefined)
          : target;
        if (!token || this.stopping) return;
        for (const item of group) {
          if (item.status === 'Partial') item.previous ??= item.detail;
          item.status = 'Pending';
        }
        await this.run(api, token, undefined, group);
        if (this.stopping) break;
      }
    } catch (e) {
      this.error = message(e);
    } finally {
      this.running = false;
    }
  }
  private async pause() {
    while (!this.stopping && Date.now() < this.next) {
      const ms = this.next - Date.now();
      this.wait = Math.ceil(ms / 1000);
      await new Promise<void>((resolve) => {
        const wake = () => {
          clearTimeout(timer);
          this.wakes.delete(wake);
          resolve();
        };
        const timer = setTimeout(wake, Math.min(ms, 1000));
        this.wakes.add(wake);
      });
    }
    this.wait = 0;
  }
  private async run(api: Downloader, token: string, ready?: () => void, items = this.items) {
    this.error = '';
    let recovered = false;
    let pendingGame = false;
    // A single iterator leases each item once. Native HTTP owns the shared quota.
    const pending = items.values();
    const worker = async () => {
      for (const item of pending) {
        if (item.status !== 'Pending') continue;
        let retries = 0;
        while (!this.stopping) {
          await this.pause();
          if (this.stopping) return;
          item.status = 'Saving';
          item.detail = 'Downloading replay';
          try {
            if (this.folder?.game) {
              const result = await api.install(token, item.score.id, (stage) => {
                if (item.status === 'Saving') item.detail = stage;
              });
              recovered ||= result.recovered;
              pendingGame ||= result.pending;
              item.detail =
                (result.failed && result.ready ? 'Replay ready · Check import · ' : '') +
                result.message;
              item.retry = result.retry ?? item.retry;
              item.status =
                result.partial || (item.previous && result.failed)
                  ? 'Partial'
                  : result.failed
                    ? 'Failed'
                    : result.pending
                      ? 'Sent'
                      : 'Saved';
              if (item.previous) item.detail = item.previous + ' · Retry: ' + item.detail;
              if (result.ready && !this.stopping) ready?.();
            } else {
              item.detail = await api.save(token, item.score.id);
              item.status = 'Saved';
            }
          } catch (e) {
            item.detail = message(e);
            const delay = /retry in (\d+) seconds/i.exec(item.detail);
            if (delay) {
              this.next = Math.max(this.next, Date.now() + Number(delay[1]) * 1000);
              if (retries++ === 0) {
                item.status = 'Pending';
                continue;
              }
            }
            item.status = item.previous ? 'Partial' : 'Failed';
            if (item.previous) item.detail = item.previous + ' · Retry: ' + item.detail;
          }
          break;
        }
        if (this.stopping) return;
      }
    };
    try {
      await Promise.all(Array.from({ length: Math.min(3, items.length) }, worker));
    } finally {
      if (this.folder?.game && (this.finished || this.failed || this.partial))
        try {
          if (pendingGame) {
            // Lazer may still be importing when the handoff times out. Recheck
            // incrementally without launching the recording a second time.
            for (const ms of [10000, 45000])
              setTimeout(() => void api.refresh(false).catch(() => {}), ms);
          }
          await api.refresh(recovered);
        } catch {
          this.error = 'Refresh Score Explorer after the game finishes importing.';
        }
    }
  }
}
