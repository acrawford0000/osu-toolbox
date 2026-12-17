import type { Page, Selection, Verifier } from './desktop';

// The program owns the current search. Visiting a report, settings or another
// app can unmount the picker without discarding the submitted search or draft.
class PickerState {
  sources = $state.raw<Awaited<ReturnType<Verifier['sources']>>>([]);
  loaded = false;
  install = $state('');
  query = $state('');
  searchTerm = $state('');
  offset = $state(0);
  selected = $state('');
  page = $state.raw<Page | null>(null);
  #currentPage: Page | null = null;
  waiting = $state('');
  error = $state('');

  snapshot() {
    const { install, query, searchTerm, offset, selected, page } = this;
    return { install, query, searchTerm, offset, selected, page };
  }

  restore(snapshot: ReturnType<PickerState['snapshot']>) {
    if (!this.sources.some((s) => s.id === snapshot.install && s.available)) return;
    Object.assign(this, snapshot);
    this.error = '';
  }

  // Only the latest native search has a live artwork grant. Reopening an
  // older search across sets needs a new grant, never the new set's artwork.
  get needsRefresh() {
    return this.page !== null && this.page !== this.#currentPage;
  }

  async search(verifier: Verifier, start?: number) {
    const { install } = this;
    const term = start === undefined ? this.query : this.searchTerm;
    this.waiting = 'Reading saved mapsets…';
    this.error = '';
    try {
      const page = await verifier.search(install, term, start ?? 0);
      this.#currentPage = page;
      if (this.install !== install) return;
      this.page = page;
      this.offset = start ?? 0;
      this.searchTerm = term;
    } catch (e) {
      this.error = String(e);
    } finally {
      this.waiting = '';
    }
  }

  choose(id: string, changed = false) {
    if (id === this.install && !changed) return;
    this.install = id;
    this.selected = '';
    this.page = null;
    this.offset = 0;
    this.error = '';
  }

  // Keep one native read in flight across unmounts. Scrolling drops unseen
  // entries from the queue and releases their images, including stale replies.
  images = $state<Record<string, string>>({});
  #queue = new Set<() => Promise<void>>();
  #reading = false;

  async #drain() {
    if (this.#reading) return;
    this.#reading = true;
    try {
      for (const read of this.#queue) {
        this.#queue.delete(read);
        await read();
      }
    } finally {
      this.#reading = false;
    }
  }

  cover(verifier: Verifier, entry: Selection) {
    return (node: HTMLElement) => {
      let visible = false;
      let url = '';
      const read = async () => {
        if (url || !visible) return;
        const data = await verifier.artwork(entry.installation, entry.id).catch(() => null);
        if (!visible || !node.isConnected || !data?.byteLength || url) return;
        url = URL.createObjectURL(new Blob([data]));
        this.images[entry.id] = url;
      };
      const release = () => {
        visible = false;
        this.#queue.delete(read);
        if (!url) return;
        URL.revokeObjectURL(url);
        delete this.images[entry.id];
        url = '';
      };
      const observer = new IntersectionObserver(
        (changes) => {
          if (!node.isConnected || !changes.at(-1)?.isIntersecting) return release();
          visible = true;
          this.#queue.add(read);
          void this.#drain();
        },
        { rootMargin: '96px' },
      );
      observer.observe(node);
      return () => {
        observer.disconnect();
        release();
      };
    };
  }
}

export function createPickerState() {
  return new PickerState();
}
