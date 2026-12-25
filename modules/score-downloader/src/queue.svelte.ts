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
  async start(api: Downloader, scores: Score[], destination?: Folder) {
    if (this.running) return;
    this.error = '';
    const eligible = [...new Map(scores.filter((s) => s.hasReplay).map((s) => [s.id, s])).values()];
    if (!eligible.length) return;
    this.running = true;
    this.stopping = false;
    try {
      const folder = destination ?? (await api.folder());
      if (!folder || this.stopping) return;
      const token = folder.game ? await api.authorize(folder.token, eligible.length) : folder.token;
      if (!token || this.stopping) return;
      this.folder = folder;
      this.items = eligible.map((score) => ({ score, status: 'Pending', detail: '' }));
      await this.run(api, token);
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
        ? await api.authorize(this.folder.token, items.length)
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
  private async run(api: Downloader, token: string) {
    this.error = '';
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
            item.detail = this.folder?.game
              ? await api.install(token, item.score.id)
              : await api.save(token, item.score.id);
            item.status = this.folder?.game && this.folder.name === 'lazer' ? 'Sent' : 'Saved';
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
      if (this.folder?.game && this.finished)
        try {
          await api.refresh();
        } catch {
          this.error = 'Refresh Score Explorer after the game finishes importing.';
        }
    }
  }
}
