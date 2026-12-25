import { message, type Downloader, type Folder, type Score } from './model';
type Item = {
  score: Score;
  status: 'Pending' | 'Saving' | 'Saved' | 'Sent' | 'Failed';
  detail: string;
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
  pending = $derived(this.items.filter((i) => i.status === 'Pending').length);
  private next = 0;
  private wake?: () => void;
  cancel() {
    this.stopping = true;
    this.wake?.();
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
        (i) => i.status === 'Pending' || (failed && i.status === 'Failed'),
      );
      if (!items.length) return;
      const token = this.folder.game
        ? await api.authorize(this.folder.token, items.length, this.folder.secondary)
        : this.folder.token;
      if (!token || this.stopping) return;
      for (const item of items) item.status = 'Pending';
      await this.run(api, token);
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
        const timer = setTimeout(resolve, Math.min(ms, 1000));
        this.wake = () => {
          clearTimeout(timer);
          resolve();
        };
      });
      this.wake = undefined;
    }
    this.wait = 0;
  }
  private async run(api: Downloader, token: string, ready?: () => void) {
    this.error = '';
    let recovered = false;
    let pendingGame = false;
    try {
      for (const item of this.items) {
        if (item.status !== 'Pending') continue;
        let retries = 0;
        while (!this.stopping) {
          await this.pause();
          if (this.stopping) return;
          item.status = 'Saving';
          item.detail = '';
          this.next = Date.now() + 6100;
          try {
            if (this.folder?.game) {
              const result = await api.install(token, item.score.id);
              recovered ||= result.recovered;
              pendingGame ||= result.pending;
              item.detail =
                (result.failed && result.ready ? 'Replay ready · Check import · ' : '') +
                result.message;
              item.status = result.failed ? 'Failed' : result.pending ? 'Sent' : 'Saved';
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
            item.status = 'Failed';
          }
          break;
        }
        if (this.stopping) return;
      }
    } finally {
      if (this.folder?.game && (this.finished || this.failed))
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
