import { tick } from 'svelte';
import { playback, type CollectionInfo } from '@osu-toolbox/ui';
import type {
  Copy,
  Manager,
  Version,
  Difficulty,
  Source,
  SourcePage,
  DownloadEntry,
} from './desktop';
import { Draft, EntryList, type Row } from './draft.svelte';
import type { Checked } from './ids';

export class ImportList {
  source = $state('');
  text = $state('');
  name = $state('Imported difficulties');
  page = $state(0);
  preview = $state.raw<Checked[]>();
  constructor(source: string) {
    this.source = source;
  }
}

type Screen = 'editor' | 'browse' | 'history' | 'sources' | 'settings';
export class Session {
  constructor(
    readonly api: Manager,
    private visible: () => boolean,
  ) {}
  private async scrollToStart() {
    const screen = this.screen;
    await tick();
    if (this.visible() && this.screen === screen) window.scrollTo(0, 0);
  }
  screen = $state<Screen>('sources');
  sources = $state.raw<Source[]>([]);
  lists = $state.raw<CollectionInfo[]>([]);
  heads = $state.raw<Version[]>([]);
  drafts = $state.raw<Record<string, Draft>>({});
  draft = $state<Draft>();
  dirty = $derived(Object.values(this.drafts).some((d) => d.dirty));
  currentHead = $derived(this.heads.find((head) => head.id === this.draft?.version.id));
  rail = $derived.by(() => {
    const saved = new Set(this.heads.map((head) => head.id));
    const missing = Object.values(this.drafts).filter((d) => d.dirty && !saved.has(d.version.id));
    return [...this.heads, ...missing.map((d) => d.version)];
  });
  copyWarning = $state('');
  private checkingHeads = false;
  private checkAgain = false;
  chosen = $state('');
  source = $state.raw<Pick<SourcePage, 'name' | 'total' | 'origin'> & { entries: EntryList }>();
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
  stopped = false;
  exchanging = false;
  downloading = false;
  backup = $state.raw<{ name: string; hashes: string[] }[]>();
  ids = $state<ImportList>();
  backupIndex = $state('0');
  backupName = $state('');
  backupMaps = $state.raw<Record<string, Difficulty>>();
  backupReady = $state(false);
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
    side: 0,
    items: [] as Difficulty[],
    total: 0,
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
    void this.scrollToStart();
  }
  async run(message: string, job: () => Promise<void>) {
    if (this.busy) return;
    if (this.checkingHeads) this.checkAgain = true;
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
      this.exchanging = false;
      this.refreshing = false;
      if (this.checkAgain) void this.refreshHeads();
    }
  }
  async cancel() {
    if (this.downloading) {
      this.stopped = true;
      this.progress = 'Stopping…';
      try {
        await this.api.cancelDownload();
      } catch (e) {
        this.error = String(e);
      }
    } else if (this.exchanging) {
      this.stopped = true;
      try {
        await this.api.cancelOsdb();
      } catch (e) {
        this.error = String(e);
      }
    } else if (this.refreshing) {
      try {
        await this.api.cancel();
      } catch (e) {
        this.error = String(e);
      }
    } else this.stopped = true;
  }
  async metadata(hashes: string[], source: string, background = false) {
    const distinct = Array.from(new Set(hashes));
    const maps: Record<string, Difficulty> = {};
    for (let i = 0; i < distinct.length; i += 100) {
      if (background && this.checkAgain) break;
      if (!background && this.stopped)
        throw Error('Reading stopped. Your saved copy is unchanged.');
      if (!background && distinct.length > 100) this.progress = i + ' / ' + distinct.length;
      for (const map of await this.api.maps(distinct.slice(i, i + 100), source))
        maps[map.revision] = map;
    }
    return maps;
  }
  async resolve(d: Draft, background = false) {
    try {
      const maps = await this.metadata(d.revisions, d.version.source, background);
      if (!background && this.stopped) return;
      d.maps = maps;
      d.ready = true;
      d.clampPage();
    } catch (e) {
      if ((background && this.checkAgain) || (!background && this.stopped)) return;
      d.ready = false;
      d.missingOnly = false;
      d.clampPage();
      this.warning = 'Map details unavailable. Entries are preserved. ' + String(e);
    }
  }
  stale = $state(false);
  indexed = $state(false);
  async library() {
    if (this.ids) this.ids.preview = undefined;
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
  async refreshHeads() {
    if (this.busy || this.checkingHeads) {
      this.checkAgain = true;
      return;
    }
    this.checkingHeads = true;
    this.checkAgain = false;
    try {
      const heads = await this.api.list();
      if (this.checkAgain) return;
      this.heads = heads;
      this.copyWarning = '';
      const d = this.draft;
      if (!d) return;
      const head = this.currentHead;
      if (!head) {
        this.past = [];
        this.snapshot = undefined;
        if (!d.dirty) this.forget(d);
        return;
      }
      if (this.screen === 'history' && this.past[0]?.version !== head.version) {
        const past = await this.api.history(head.id);
        if (!this.checkAgain) this.past = past;
      }
      if (d.dirty || head.version === d.version.version || this.screen !== 'editor') return;
      const next = new Draft(await this.api.read(head.id, head.version));
      if (this.checkAgain) return;
      await this.resolve(next, true);
      if (this.checkAgain || d.dirty || this.screen !== 'editor') return;
      this.drafts = { ...this.drafts, [head.id]: next };
      this.draft = next;
    } catch (e) {
      if (!this.checkAgain) this.copyWarning = 'Could not refresh Toolbox copies. ' + String(e);
    } finally {
      this.checkingHeads = false;
      if (this.checkAgain && !this.busy) void this.refreshHeads();
    }
  }
  private forget(d: Draft) {
    const drafts = { ...this.drafts };
    delete drafts[d.version.id];
    this.drafts = drafts;
    this.draft = undefined;
    this.replacing = undefined;
    if (this.screen === 'editor' || this.screen === 'browse') this.screen = 'sources';
    this.note = 'This copy is no longer available.';
  }
  async download(d: Draft, hashes: string[]) {
    if (
      this.busy ||
      d !== this.draft ||
      !d.ready ||
      !hashes.length ||
      hashes.length > 32 ||
      hashes.some((hash) => !d.unresolved.includes(hash))
    )
      return;
    await this.run('Downloading missing maps', async () => {
      const before = d.downloads;
      const epoch = ++this.generation;
      this.downloading = true;
      this.progress = 'Choose a folder outside osu!';
      let polling = false;
      const apply = (rows: DownloadEntry[]) => {
        if (rows.length !== hashes.length || rows.some((row, index) => row.hash !== hashes[index]))
          return false;
        const next = { ...before };
        for (const row of rows) next[row.hash] = row;
        d.downloads = next;
        return true;
      };
      const timer = setInterval(async () => {
        if (polling || this.stopped) return;
        polling = true;
        try {
          const rows = await this.api.downloadProgress();
          if (
            !rows ||
            !this.downloading ||
            this.stopped ||
            epoch !== this.generation ||
            !apply(rows)
          )
            return;
          const complete = rows.filter((row) =>
            ['saved', 'installed', 'failed', 'stopped'].includes(row.phase),
          );
          this.progress = complete.length + ' / ' + hashes.length + ' difficulties checked';
        } catch {
          // A missed status update cannot replace the worker's final reply.
        } finally {
          polling = false;
        }
      }, 450);
      try {
        const result = await this.api.downloadMaps(hashes);
        if (!result) {
          d.downloads = before;
          this.note = 'Download cancelled. This copy is unchanged.';
          return;
        }
        if (!apply(result))
          throw Error('Incomplete download report. Check the chosen folder before retrying.');
        d.retryAfter = hashes.at(-1) ?? '';
        const saved = result.filter((row) => row.phase === 'saved');
        const files = new Set(saved.map((row) => row.detail)).size;
        const failed = result.filter(
          (row) => row.phase === 'failed' || row.phase === 'stopped',
        ).length;
        this.note =
          (this.stopped ? 'Download stopped. ' : '') +
          saved.length +
          (saved.length === 1 ? ' exact revision in ' : ' exact revisions in ') +
          files +
          (files === 1 ? ' package · ' : ' packages · ') +
          failed +
          (failed === 1 ? ' needs retry. ' : ' need retry. ') +
          (files
            ? 'Import saved .osz files in osu!, then choose Refresh & recheck.'
            : failed
              ? 'Inspect a missing entry for details.'
              : 'Choose Refresh & recheck to update this copy.');
      } catch (error) {
        d.downloads = before;
        throw error;
      } finally {
        clearInterval(timer);
        this.downloading = false;
      }
    });
    await tick();
    if (!this.error && this.visible() && this.draft === d)
      document.getElementById('download-missing')?.focus();
  }
  async refresh(recheck?: Draft) {
    await this.run('Refreshing all sources', async () => {
      const missing = recheck?.ready ? recheck.rows.filter((row) => !recheck.maps[row.hash]) : [];
      if (this.ids) this.ids.preview = undefined;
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
        for (const d of Object.values(this.drafts)) {
          if (this.stopped) break;
          await this.resolve(d);
        }
        if (this.stopped) {
          this.note = 'Recheck stopped. Entries are unchanged.';
          return;
        }
        this.note = result.warnings
          ? 'Some sources could not be updated. Check game folders and retry.'
          : 'Library refreshed.';
        if (recheck?.ready) {
          const found = missing.filter((row) => recheck.maps[row.hash]).length;
          this.note +=
            ' ' + found + ' recovered · ' + recheck.missingCount + ' missing in this copy.';
        }
      } finally {
        clearInterval(timer);
      }
    });
  }
  async read(version: Version) {
    const d = new Draft(await this.api.read(version.id, version.version));
    await this.resolve(d);
    this.install(d, false);
  }
  // Creation, import, save and restore all arrive here after a successful write.
  install(d: Draft, written = true) {
    this.drafts = {
      ...Object.fromEntries(Object.entries(this.drafts).filter(([, value]) => value.dirty)),
      [d.version.id]: d,
    };
    this.heads = [d.version, ...this.heads.filter((h) => h.id !== d.version.id)];
    this.draft = d;
    this.screen = 'editor';
    this.snapshot = undefined;
    void this.scrollToStart();
    if (written)
      window.dispatchEvent(
        new CustomEvent('toolbox-copies-changed', { detail: 'collection-manager' }),
      );
  }
  open(version: Version, reload = false) {
    return this.run('Opening collection', async () => {
      const existing = this.drafts[version.id];
      if (!reload && existing && (existing.dirty || existing.version.version === version.version)) {
        this.draft = existing;
        this.screen = 'editor';
        return;
      }
      const heads = await this.api.list();
      this.heads = heads;
      const latest = heads.find((x) => x.id === version.id);
      if (!latest && reload && existing) return this.forget(existing);
      if (!latest) throw Error('Copy unavailable. Reload the collection list.');
      await this.read(latest);
    });
  }
  previewSource() {
    return this.run('Reading game collection', async () => {
      this.source = undefined;
      const list = this.lists.find((c) => c.id === this.chosen);
      if (!list) throw Error('Select a collection first.');
      // Group across page boundaries only after reading the entire pinned revision.
      const { name, origin, source, total, hashes } = await this.api.page(
        list.id,
        list.revision,
        0,
      );
      if (total > 100000) throw Error('Collection exceeds the editor limit.');
      while (hashes.length < total) {
        if (this.stopped) return;
        this.progress = hashes.length + ' / ' + total;
        const next = await this.api.page(list.id, list.revision, hashes.length);
        if (!next.hashes.length || next.source !== source || next.total !== total)
          throw Error('Collection changed. Refresh and preview again.');
        hashes.push(...next.hashes);
      }
      if (hashes.length !== total) throw Error('Collection changed. Refresh and preview again.');
      const entries = new EntryList(hashes);
      entries.maps = await this.metadata(hashes, source);
      if (this.stopped) return;
      entries.ready = true;
      this.source = { name, origin, total, entries };
      this.name = name.trim() || 'Untitled';
    });
  }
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
      void this.scrollToStart();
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
      if (this.currentHead?.version !== v.version)
        throw Error('Copy changed. Reload before saving.');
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
        const retained = new Set(result.hashes);
        next.downloads = Object.fromEntries(
          Object.entries(d.downloads).filter(([hash]) => retained.has(hash)),
        );
        next.retryAfter = d.retryAfter;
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
