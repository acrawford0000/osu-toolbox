import type { CollectionFilter, ScoreClient } from '@osu-toolbox/score-queries';
import {
  collectionChoices,
  copyPin,
  playback,
  type MusicLibrary,
  type CollectionInfo,
} from '@osu-toolbox/ui';
import { sampleMusic } from './music';

type Membership = Pick<CollectionInfo, 'id' | 'revision' | 'count'>;
type Choice = CollectionInfo & { label: string };

// The score filter owns only the catalogue and one pending or installed
// collection. Changing a filter must never alter the player's queue.
export class ScoreCollections {
  items = $state.raw<Choice[]>([]);
  loading = $state(false);
  problem = $state('');
  refreshing = $state(false);
  refreshMessage = $state('');
  refreshError = $state('');
  private readonly sample: boolean;
  private readonly client: ScoreClient;
  private listing = 0;
  private installing = 0;
  private catalogue?: { source?: MusicLibrary; version: number; ready: Promise<void> };
  private selected?: { source: MusicLibrary; item: Membership; ready: Promise<void> };

  constructor(client: ScoreClient, sample: boolean) {
    this.client = client;
    this.sample = sample;
  }

  private get source() {
    if (this.sample) return sampleMusic;
    return playback.library?.demo ? undefined : playback.library;
  }

  private get version() {
    return this.sample ? 0 : playback.revision;
  }

  get canRefresh() {
    return !!this.source?.refreshCollections;
  }

  async refresh() {
    const source = this.source;
    if (!source?.refreshCollections || this.refreshing) return;
    window.dispatchEvent(new Event('toolbox-copies-changed'));
    this.refreshing = true;
    this.refreshError = this.refreshMessage = '';
    try {
      const { warnings } = await source.refreshCollections();
      if (source !== this.source) return;
      this.refreshMessage = warnings
        ? 'Collections refreshed with ' +
          warnings +
          (warnings === 1 ? ' warning.' : ' warnings.') +
          ' Some maps may be missing.'
        : 'Collections refreshed.';
      // Existing score views and the music browser observe this revision.
      playback.invalidate();
    } catch {
      this.refreshError = 'Could not refresh collections. Check your installations and try again.';
    } finally {
      this.refreshing = false;
    }
  }

  get outdated() {
    const source = this.source;
    const version = this.version;
    return (
      !!this.catalogue && (this.catalogue.source !== source || this.catalogue.version !== version)
    );
  }

  list(force = false) {
    if (!force && this.catalogue && !this.outdated) return this.catalogue.ready;
    const source = this.source;
    this.items = [];
    this.loading = !!source;
    this.problem = '';
    const ready = this.read(++this.listing, source);
    this.catalogue = { source, version: this.version, ready };
    return ready;
  }

  private async read(job: number, source?: MusicLibrary) {
    if (!source) return;
    try {
      const items = await source.collections();
      if (job === this.listing && !this.outdated) this.items = collectionChoices(items);
    } catch {
      if (job === this.listing)
        this.problem = 'Could not load collections. Refresh the music library and try again.';
    } finally {
      if (job === this.listing) this.loading = false;
    }
  }

  async exportWarning(filter?: CollectionFilter | null) {
    const pin = filter && copyPin(filter.id);
    if (!pin) return '';
    try {
      const latest = (await this.source?.copies?.list())?.find((head) => head.id === pin.id);
      if (latest && String(latest.version) === pin.version) return '';
      if (latest)
        return (
          'Filtering v' +
          pin.version +
          '. Version ' +
          latest.version +
          ' is available. Select the latest copy or clear the collection in Filters before exporting.'
        );
    } catch {
      /* Do not export without checking the current head. */
    }
    return 'Could not verify the Toolbox copy. Retry or clear the filter before exporting.';
  }

  async prepare(filter: CollectionFilter) {
    await this.list();
    const source = this.source;
    const pin = copyPin(filter.id);
    const item =
      pin && source?.copies && pin.version === filter.revision
        ? { id: filter.id, revision: filter.revision, count: 0 }
        : this.items.find((row) => row.id === filter.id && row.revision === filter.revision);
    if (!source || !item || this.outdated || typeof filter.exclude !== 'boolean') {
      throw new Error(
        this.problem ||
          'This collection changed or is unavailable. Select a collection again or remove the filter.',
      );
    }
    const current = this.selected;
    if (
      current?.source === source &&
      current.item.id === item.id &&
      current.item.revision === item.revision
    )
      return current.ready;

    // Serialize large binary reads. If several requests overlap, only the
    // latest selection may populate the worker after an earlier read finishes.
    const job = ++this.installing;
    const ready = this.install(job, source, item, current?.ready).catch(() => {
      if (this.installing === job) this.selected = undefined;
      throw new Error('Could not read this collection. Refresh collections or choose another.');
    });
    this.selected = { source, item, ready };
    return ready;
  }

  private async install(
    job: number,
    source: MusicLibrary,
    item: Membership,
    previous?: Promise<void>,
  ) {
    await previous?.catch(() => {});
    if (job !== this.installing) return;
    const bytes = await source.members(item.id, item.revision);
    if (job !== this.installing) return;
    await this.client.request(
      'setCollection',
      bytes,
      item.id,
      item.revision,
      copyPin(item.id) ? bytes.byteLength / 16 : item.count,
    );
  }

  dispose() {
    this.listing++;
    this.installing++;
    this.items = [];
    this.catalogue = this.selected = undefined;
  }
}
