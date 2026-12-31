import type { Host, Provider, LibraryAction, InstallState } from './host';
import catalog from './community.json';

export type Entry = (typeof catalog)[number];
const starKey = 'osu-toolbox.pp-counter.community-stars.v1';
function load() {
  try {
    const ids: unknown = JSON.parse(localStorage.getItem(starKey) ?? '[]');
    if (Array.isArray(ids)) return catalog.filter((e) => ids.includes(e.id)).map((e) => e.id);
  } catch {
    /* Keep the catalog browsable when storage is blocked. */
  }
  return [];
}
export class Library {
  readonly provider: Provider;
  readonly native: boolean;
  readonly items: Entry[];
  query = $state('');
  filter = $state('');
  page = $state(1);
  selected = $state('');
  busy = $state(false);
  downloading = $state(false);
  chosen = $state(false);
  notice = $state('');
  error = $state('');
  private statuses = $state.raw<Record<string, InstallState>>({});
  private host: Host;
  private stars = $state.raw(load());
  constructor(host: Host, provider: Provider) {
    this.host = host;
    this.provider = provider;
    this.native = host.native;
    this.items = catalog.filter((e) => e.provider === provider);
  }
  state(id: string) {
    return this.statuses[id] ?? 'available';
  }
  starred(id: string) {
    return this.stars.includes(id);
  }
  syncStars() {
    this.stars = load();
  }
  star(id: string) {
    const ids = load();
    const next = ids.includes(id) ? ids.filter((k) => k !== id) : [...ids, id];
    try {
      localStorage.setItem(starKey, JSON.stringify(next));
      this.stars = next;
      this.error = '';
      this.notice = this.starred(id) ? 'Starred in PP Counter.' : 'Removed from starred overlays.';
    } catch {
      this.error = 'Could not save stars. Allow local storage and try again.';
    }
  }
  async preview(id: string) {
    return this.host.preview(this.provider, id);
  }
  async manage(action: LibraryAction, id = '') {
    if (!this.native || this.busy) return;
    this.busy = true;
    let synced = false;
    this.downloading = action === 'download';
    this.notice = '';
    this.error = '';
    try {
      const result = await this.host.library(this.provider, action, id);
      if (result) {
        synced = true;
        this.error = '';
        this.statuses = result.statuses;
        this.chosen = result.chosen;
        if (action === 'download') {
          this.selected = id;
          if (this.filter === 'available' || this.filter === 'bundled') this.filter = 'downloaded';
          this.page = 1;
          this.notice =
            this.provider === 'tosu'
              ? 'Downloaded. Refresh the tosu dashboard to use this overlay.'
              : 'Downloaded. Open the overlay in StreamCompanion. The installed web server and its shared libraries are required.';
        } else if (action === 'archive') {
          this.notice = 'Archived with your edits. The download is available again.';
        } else if (action === 'choose' || action === 'refresh')
          this.notice = 'Checked the selected folder.';
      } else this.notice = 'Cancelled. No overlay files changed.';
    } catch (e) {
      this.error =
        typeof e === 'string'
          ? e
          : 'Could not complete the overlay action. Check the folder and try again.';
    } finally {
      if (action === 'download' && !synced) {
        // The download picker may have selected a library before a conflict or cancellation.
        const scan = await this.host.library(this.provider, 'refresh', '').catch(() => null);
        if (scan) {
          this.chosen = scan.chosen;
          this.statuses = scan.statuses;
        }
      }
      this.busy = false;
      this.downloading = false;
    }
  }
  async cancel() {
    try {
      await this.host.library(this.provider, 'cancel', '');
    } catch {
      this.error = 'Could not cancel. Check the download status.';
    }
  }
}
