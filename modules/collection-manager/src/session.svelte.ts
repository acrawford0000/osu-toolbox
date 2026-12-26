import { playback, type CollectionInfo } from '@osu-toolbox/ui';
import type { Copy, Manager, Version, Difficulty, Source, SourcePage } from './desktop';
import { Draft, type Row } from './draft.svelte';
type Screen = 'editor' | 'browse' | 'history' | 'sources' | 'settings';
export class Session {
  constructor(readonly api: Manager) {}
  screen = $state<Screen>('sources');
  sources = $state.raw<Source[]>([]);
  lists = $state.raw<CollectionInfo[]>([]);
  heads = $state.raw<Version[]>([]);
  drafts = $state.raw<Record<string, Draft>>({});
  draft = $state<Draft>();
  dirty = $derived(Object.values(this.drafts).some((d) => d.dirty));
  chosen = $state('');
  source = $state.raw<SourcePage>();
  name = $state('');
  past = $state.raw<Version[]>([]);
  snapshot = $state.raw<Copy>();
  inspecting = $state.raw<Record<string, Difficulty>>({});
  busy = $state('');
  note = $state('');
  error = $state('');
  warning = $state('');
  refreshing = $state(false);
  progress = $state('');
  private generation = 0;
  private stopped = false;
  start = false;
  replacing = $state.raw<Row>();
  browser = {
    query: '',
    installation: '',
    collection: '',
    sort: 'title',
    descending: false,
    page: 0,
    size: 20,
    selected: '',
    focus: '',
    y: 0,
  };
  private held = false;
  private pending = Promise.resolve();
  async protect() {
    this.pending = this.pending
      .catch(() => {})
      .then(async () => {
        if (!this.held) {
          await this.api.guard(true);
          this.held = true;
        }
      });
    try {
      await this.pending;
      return true;
    } catch (e) {
      this.error = String(e);
      return false;
    }
  }
  edit(action: () => void) {
    return this.run('Preparing changes', async () => {
      if (!(await this.protect())) return;
      try {
        action();
      } finally {
        if (!this.dirty) this.release();
      }
    });
  }
  release() {
    if (!this.held) return;
    this.pending = this.pending
      .catch(() => {})
      .then(async () => {
        if (this.held && !this.dirty) {
          await this.api.guard(false);
          this.held = false;
        }
      })
      .catch((e) => {
        this.error = String(e);
      });
  }
  go(screen: Screen) {
    if (this.busy) return;
    this.screen = screen;
    this.error = '';
    this.note = '';
    window.scrollTo(0, 0);
  }
  async run(message: string, job: () => Promise<void>) {
    if (this.busy) return;
    this.busy = message;
    this.note = '';
    this.error = '';
    this.stopped = false;
    try {
      await job();
    } catch (e) {
      this.error = String(e);
    } finally {
      this.busy = '';
      this.progress = '';
      this.refreshing = false;
    }
  }
  async cancel() {
    if (this.refreshing) {
      try {
        await this.api.cancel();
      } catch (e) {
        this.error = String(e);
      }
    } else this.stopped = true;
  }
  async metadata(hashes: string[], source: string) {
    const distinct = Array.from(new Set(hashes));
    const maps: Record<string, Difficulty> = {};
    for (let i = 0; i < distinct.length; i += 100) {
      if (this.stopped) throw Error('Reading stopped. Your saved copy is unchanged.');
      if (distinct.length > 100) this.progress = i + ' / ' + distinct.length;
      for (const map of await this.api.maps(distinct.slice(i, i + 100), source))
        maps[map.revision] = map;
    }
    return maps;
  }
  async resolve(d: Draft) {
    try {
      d.maps = await this.metadata(d.revisions, d.version.source);
      d.ready = true;
      d.clampPage();
    } catch (e) {
      d.ready = false;
      d.missingOnly = false;
      d.clampPage();
      this.warning = 'Map details unavailable. Entries are preserved. ' + String(e);
    }
  }
  stale = $state(false);
  indexed = $state(false);
  async library() {
    const before = this.sources;
    let valid = false;
    try {
      this.sources = await this.api.sources();
      valid =
        this.sources.length === before.length &&
        this.sources.every((item, i) => item.id === before[i]?.id);
      this.lists = await this.api.collections();
      this.stale = false;
      this.indexed = this.lists.length > 0;
      if (!this.indexed && this.sources.length) {
        this.indexed = await this.api
          .search({
            search: '',
            limit: 1,
            sort: 'title',
            descending: false,
            offset: 0,
            installation: '',
            collection: '',
          })
          .then(
            () => true,
            () => false,
          );
      }
      if (!this.lists.some((l) => l.id === this.chosen)) this.chosen = this.lists[0]?.id ?? '';
      this.source = undefined;
      this.warning = this.sources.some((x) => !x.available)
        ? 'Some installations are offline. The last indexed maps may be unavailable.'
        : '';
    } catch (e) {
      this.warning = 'Refresh all sources to index collections. ' + String(e);
      this.source = undefined;
      this.stale = true;
      if (!valid) this.lists = [];
      else if (this.lists.length)
        this.warning = 'Showing previously indexed collections. Retry before copying. ' + String(e);
    }
  }
  async launch() {
    await this.run('Opening local copies', async () => {
      this.heads = await this.api.list();
      await this.library();
      const first = this.heads[0];
      if (first) await this.read(first);
    });
  }
  async refresh() {
    await this.run('Refreshing all sources', async () => {
      this.refreshing = true;
      const epoch = ++this.generation;
      const timer = setInterval(
        () =>
          void this.api
            .progress()
            .then((p) => {
              if (this.refreshing && epoch === this.generation && p) this.progress = p.join(' ');
            })
            .catch(() => {}),
        450,
      );
      try {
        const result = await this.api.refresh();
        this.refreshing = false;
        playback.invalidate();
        await this.library();
        for (const d of Object.values(this.drafts)) await this.resolve(d);
        this.note = result.warnings
          ? 'Some sources could not be updated. Check game folders and retry.'
          : 'Library refreshed.';
      } finally {
        clearInterval(timer);
      }
    });
  }
  async read(version: Version) {
    const d = new Draft(await this.api.read(version.id, version.version));
    await this.resolve(d);
    this.install(d);
  }
  install(d: Draft) {
    this.drafts = {
      ...Object.fromEntries(Object.entries(this.drafts).filter(([, value]) => value.dirty)),
      [d.version.id]: d,
    };
    this.heads = [d.version, ...this.heads.filter((h) => h.id !== d.version.id)];
    this.draft = d;
    this.screen = 'editor';
    this.snapshot = undefined;
    window.scrollTo(0, 0);
  }
  open(version: Version, reload = false) {
    return this.run('Opening collection', async () => {
      const existing = this.drafts[version.id];
      if (!reload && existing) {
        this.draft = existing;
        this.screen = 'editor';
        return;
      }
      const heads = await this.api.list();
      const latest = heads.find((x) => x.id === version.id);
      if (!latest) throw Error('Copy unavailable. Reload the collection list.');
      await this.read(latest);
    });
  }
  previewSource(offset = 0) {
    return this.run('Reading game collection', async () => {
      this.source = undefined;
      const list = this.lists.find((c) => c.id === this.chosen);
      if (!list) throw Error('Select a collection first.');
      const page = await this.api.page(list.id, list.revision, offset);
      this.inspecting = await this.metadata(page.hashes, page.source);
      this.source = page;
      if (!offset) this.name = page.name.trim() || 'Untitled';
      this.sourceOffset = offset;
    });
  }
  sourceOffset = $state(0);
  create() {
    return this.run('Creating local copy', async () => {
      const list = this.lists.find((c) => c.id === this.chosen);
      if (!list || !this.source || this.stale) return;
      const copy = await this.api.create(list.id, list.revision, this.name.trim());
      const d = new Draft(copy);
      this.install(d);
      await this.resolve(d);
      this.note = 'Local copy created. Game collections are unchanged.';
    });
  }
  history(head: Version) {
    return this.run('Reading backups', async () => {
      const past = await this.api.history(head.id);
      if (this.draft?.version.id !== head.id) {
        const existing = this.drafts[head.id];
        if (existing) this.draft = existing;
        else await this.read(head);
      }
      this.snapshot = undefined;
      this.past = past;
      this.screen = 'history';
      window.scrollTo(0, 0);
    });
  }
  inspect(version: Version) {
    return this.run('Verifying backup', async () => {
      this.snapshot = undefined;
      const copy = await this.api.read(version.id, version.version);
      this.inspecting = await this.metadata(copy.hashes, copy.version.source).catch(() => {
        this.warning = 'Map details unavailable. Verify the ordered hashes before restoring.';
        return {};
      });
      this.snapshot = copy;
    });
  }
  save(d: Draft, restore?: Version) {
    return this.run(restore ? 'Restoring local copy' : 'Backing up and saving', async () => {
      const v = d.version;
      if (restore && restore.id !== v.id) throw Error('Select a backup from this copy.');
      if (restore && d.dirty) throw Error('Save or discard the open draft before restoring.');
      const result = restore
        ? await this.api.restore(v.id, v.version, restore.version)
        : await this.api.save(
            v.id,
            v.version,
            v.name,
            d.rows.map((r) => r.hash),
          );
      const next = new Draft(result);
      if (!restore) {
        next.maps = d.maps;
        next.ready = d.ready;
        next.selected = d.current + 1;
        next.sort = d.sort;
        next.desc = d.desc;
        next.query = d.query;
        next.missingOnly = d.missingOnly;
        next.size = d.size;
        next.collapsed = d.collapsed;
        next.page = Math.min(d.page, Math.max(0, Math.ceil(next.view.visible.length / d.size) - 1));
      }
      this.install(next);
      if (restore) await this.resolve(next);
      this.note =
        (restore ? 'Restored' : 'Saved') +
        ' local copy. Version ' +
        v.version +
        ' is available in Backups & restore.';
    });
  }
}
