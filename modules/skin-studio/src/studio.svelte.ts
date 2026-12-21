import { shifted, identities } from './hud-identity';
import {
  Player,
  ReplayFilters,
  message,
  type Viewer,
  type InstalledSkin,
} from '@osu-toolbox/module-replay-viewer/studio';
import {
  newLazer,
  layers,
  changeLayer,
  addLayer,
  type LayoutScene,
  type LayoutScope,
} from './layout';
import {
  type Client,
  type Draft,
  type Favorite,
  media,
  isImage,
  reference,
  matches,
  rename,
  title,
  unwrap,
  archive,
  readText,
  type Reference,
} from './draft';
import type { Files, StudioBridge } from './desktop';
import { list, load, save, indexFiles, fingerprint, type Summary } from './storage';
import { mark, restore, defaultMark, type Bookmark } from './preview';
import { inspect, type Entry, type Issue } from './catalog';
import { audition } from './audio';
export type Page =
  'library' | 'workspace' | 'elements' | 'sounds' | 'ini' | 'favorites' | 'settings';
function read<T>(key: string, fallback: T): T {
  try {
    return JSON.parse(localStorage.getItem('studio.' + key) ?? 'null') ?? fallback;
  } catch {
    return fallback;
  }
}
export class Studio {
  readonly p: Player;
  readonly filters = new ReplayFilters();
  readonly viewer: Viewer;
  readonly bridge?: StudioBridge;
  page = $state<Page>('library');
  view = $state('edit');
  scene = $state<LayoutScene>('hud');
  ratio = $state('16:9');
  split = $state(0.5);
  grid = $state(false);
  draft = $state.raw<Draft>();
  donor = $state.raw<Draft>();
  summaries = $state.raw<Summary[]>([]);
  installed = $state.raw<InstalledSkin[]>([]);
  unavailable = $state(0);
  favorites = $state.raw<Favorite[]>(read('favorites', []));
  bookmarks = $state.raw<Record<number, Bookmark>>(read('bookmarks', {}));
  home = $state.raw<Bookmark | undefined>(read('default', undefined));
  get mode() {
    return this.p.replay?.mode ?? 0;
  }
  showAllModes = $state(false);
  source = $state('draft');
  query = $state('');
  selected = $state('');
  layerId = $state('');
  stack = $derived(
    this.draft?.client === 'lazer' ? layers(this.draft.files, this.mode, this.scene) : [],
  );
  layer = $derived(this.stack.find((l) => l.id === this.layerId) ?? this.stack[0]);
  issueList = $state.raw<Issue[]>();
  problem = $state('');
  notice = $state('');
  saving = $state(false);
  ready = $state(false);
  busy = $state(false);
  saveError = $state('');
  past = $state.raw<Draft[]>([]);
  future = $state.raw<Draft[]>([]);
  private revision = 0;
  previewCache?: { files: Files; skin: import('@osu-toolbox/module-replay-viewer/studio').Skin };
  choosingComparison = false;
  private prior?: { files: Files; index: Files };
  private queue = Promise.resolve();
  private audition?: AbortController;
  constructor(viewer: Viewer, bridge?: StudioBridge) {
    this.viewer = viewer;
    this.bridge = bridge;
    this.p = new Player(viewer, false);
    this.filters.maps = true;
  }
  write(key: string, value: unknown) {
    try {
      localStorage.setItem('studio.' + key, JSON.stringify(value));
    } catch {
      throw Error('Storage unavailable. Export a copy before leaving.');
    }
  }
  async run(action: () => void | Promise<void>) {
    if (this.busy) return;
    this.busy = true;
    this.problem = '';
    this.notice = '';
    try {
      await action();
    } catch (error) {
      this.problem = message(error);
    } finally {
      this.busy = false;
    }
  }
  async start() {
    await this.run(async () => {
      await this.preview(this.home ?? defaultMark(0));
      if (!this.p.map) await this.preview(defaultMark(0));
      this.summaries = await list();
      const id = read('active', '');
      if (this.summaries.some((s) => s.id === id)) {
        await this.resume(id);
        this.notice = 'Restored your last working copy.';
      }
      await this.installations();
    });
    this.ready = true;
  }
  async preview(item: Bookmark) {
    await restore(this.p, this.viewer, item);
    if (!this.p.problem) this.ratio = item.ratio;
  }
  bookmark(home = false) {
    const item = mark(this.p, this.ratio);
    if (home) {
      this.write('default', item);
      this.home = item;
      this.notice = 'Default Auto map saved.';
    } else {
      const next = { ...this.bookmarks, [item.mode]: item };
      this.write('bookmarks', next);
      this.bookmarks = next;
      this.notice = 'Preview checkpoint saved.';
    }
  }
  async refresh() {
    this.summaries = await list();
    await this.installations();
  }
  private async installations() {
    const result = await this.viewer.installed();
    this.installed = result.skins;
    this.unavailable = result.unavailable;
  }
  async flush() {
    await this.queue;
    if (this.saveError) throw Error(this.saveError);
  }
  persist() {
    this.saving = true;
    const draft = this.draft!;
    this.queue = this.queue.then(async () => {
      if (this.draft !== draft) return;
      try {
        const index = await indexFiles(draft.files, this.prior);
        this.revision = await save(draft, index, this.revision);
        this.prior = { files: draft.files, index };
        this.summaries = await list();
        this.write('active', draft.id);
        this.saveError = '';
      } catch (error) {
        this.saveError = 'Could not save changes. ' + message(error);
      } finally {
        if (this.draft === draft) this.saving = false;
      }
    });
  }
  private activate(draft: Draft, version = 0, index?: Files) {
    this.stop();
    this.draft = draft;
    this.past = [];
    this.future = [];
    this.revision = version;
    this.saveError = '';
    this.layerId = '';
    this.source = 'draft';
    this.showAllModes = false;
    this.selected = '';
    this.query = '';
    this.scene = 'hud';
    this.view = 'edit';
    this.issueList = undefined;
    this.page = 'workspace';
    this.choosingComparison = false;
    this.prior = index ? { files: draft.files, index } : undefined;
  }
  async resume(id: string, backup = false, donor = false) {
    await this.flush();
    const { draft, index, revision } = await load(id, backup);
    if (donor) {
      this.setDonor(draft);
      return;
    }
    this.activate(draft, revision, index);
    if (backup) this.persist();
    else this.write('active', draft.id);
  }
  async create(name: string, client: Client, copy = false) {
    const clean = this.validName(name);
    const files = copy ? rename(this.draft!.files, clean) : newLazer(clean);
    if (client === 'stable' && !copy) delete files['skininfo.json'];
    const signature = await fingerprint(await indexFiles(files));
    if (!copy || !this.saveError) await this.flush();
    this.activate({
      files,
      id: crypto.randomUUID(),
      signature,
      client,
      name: clean,
      wrapper: copy ? this.draft!.wrapper : '',
    });
    this.persist();
  }
  validName(name: string) {
    const clean = name.trim();
    if (!clean || clean.length > 96 || /[\r\n\\/:*?"<>|]/.test(clean))
      throw Error(
        'Choose a name of 1–96 characters without path separators or special filename characters.',
      );
    return clean;
  }
  async overwrite(target: Summary) {
    await this.flush();
    const current = this.draft!;
    const files = rename(current.files, target.name);
    this.activate(
      { ...current, id: target.id, installed: undefined, name: target.name, files },
      target.revision,
    );
    this.persist();
  }
  async open(skin?: InstalledSkin, donor = false, folder = false, client?: Client) {
    if (!this.bridge) throw Error('Open the desktop app to import a skin.');
    const raw = await this.bridge.open(skin?.id ?? null, folder);
    if (!raw) return;
    const { files, wrapper } = unwrap(raw);
    const source =
      skin?.source ?? (readText(files, 'skininfo.json') ? 'lazer' : (client ?? 'stable'));
    const name = skin?.name || title(files) || 'Imported skin';
    const signature = await fingerprint(await indexFiles(files));
    const incoming: Draft = {
      id: crypto.randomUUID(),
      files,
      wrapper,
      client: source,
      signature,
      installed: skin,
      name,
    };
    const existing = this.summaries.find((d) =>
      skin
        ? d.installed?.id === skin.id && d.client === source
        : d.signature === signature && d.client === source && !d.installed,
    );
    if (existing) incoming.id = existing.id;
    else if (!skin) {
      const archived = this.favorites.find(
        (f) =>
          !f.installed &&
          f.signature === signature &&
          f.client === source &&
          !this.summaries.some((d) => d.id === f.id),
      );
      if (archived) incoming.id = archived.id;
    }
    if (skin) this.reconnect(incoming);
    if (donor) {
      this.setDonor(incoming);
      return;
    }
    if (existing) {
      await this.resume(existing.id);
      this.notice = 'Opened the saved working copy. Use the original as a donor to compare.';
      return;
    }
    await this.flush();
    this.activate(incoming);
    this.persist();
  }
  async adoptDonor() {
    await this.flush();
    if (!this.donor) return;
    this.activate(this.donor);
    this.persist();
  }
  setDonor(draft: Draft) {
    this.donor = draft;
    this.source = 'donor';
    this.selected = '';
    this.query = '';
    if (this.draft) {
      if (this.choosingComparison) {
        this.page = 'workspace';
        this.choosingComparison = false;
        return;
      }
      this.page = 'elements';
      this.notice = 'Preview the donor files and choose what to copy.';
    } else this.notice = 'Reference loaded. Create or open the destination skin.';
  }
  edit(files: Files, name?: string, combine = false, move?: Parameters<typeof shifted>[1]) {
    const d = this.draft!;
    if (!combine) this.past = [...this.past.slice(-29), d];
    this.future = [];
    this.issueList = undefined;
    this.draft = {
      ...d,
      files,
      hudKeys: identities(d, files, this.mode, move),
      name: name ?? d.name,
    };
    this.persist();
  }
  undo(redo = false) {
    const stack = redo ? this.future : this.past;
    const next = stack.at(-1);
    if (!next) return;
    if (redo) {
      this.past = [...this.past, this.draft!];
      this.future = stack.slice(0, -1);
    } else {
      this.future = [...this.future, this.draft!];
      this.past = stack.slice(0, -1);
    }
    this.draft = next;
    this.issueList = undefined;
    this.persist();
  }
  update(patch: Parameters<typeof changeLayer>[3], id = this.layer?.id) {
    if (!id || this.draft?.client !== 'lazer') return;
    try {
      const files = changeLayer(this.draft.files, this.mode, id, patch, this.scene);
      if (files !== this.draft.files) {
        const move = typeof patch === 'string' ? { id, op: patch } : undefined;
        this.edit(files, undefined, false, this.scene === 'hud' ? move : undefined);
        this.layerId = shifted(id, move) ?? '';
      }
    } catch (e) {
      this.problem = message(e);
    }
  }
  add(entry?: Entry, image?: string) {
    if (this.draft?.client !== 'lazer') return;
    const scope = entry?.modes.length
      ? (['osu', 'taiko', 'fruits', 'mania'][this.mode] as LayoutScope)
      : undefined;
    this.scene = 'hud';
    this.edit(
      addLayer(this.draft.files, this.mode, entry?.id ?? 'SkinnableSprite', entry?.type, image, {
        scope,
      }),
    );
    this.layerId = this.stack.filter((l) => l.scope === (scope ?? 'global')).at(-1)?.id ?? '';
    this.page = 'workspace';
    this.view = 'edit';
  }
  assets(files: Files, images: boolean) {
    const d = this.draft!;
    let next = { ...d.files };
    for (const name of media(files)) {
      const old = Object.keys(next).find((f) => f.toLowerCase() === name.toLowerCase());
      if (old) delete next[old];
      next[name] = files[name]!;
      if (images && d.client === 'lazer' && isImage(name))
        next = addLayer(next, this.mode, 'SkinnableSprite', undefined, name);
    }
    this.edit(next);
    this.selected = media(files)[0] ?? '';
    this.source = 'draft';
    if (images) {
      this.scene = 'hud';
      this.page = 'workspace';
      this.view = 'edit';
      this.layerId = this.stack.filter((l) => l.scope === 'global').at(-1)?.id ?? '';
    }
  }
  async check() {
    const d = this.draft!;
    const issues = await inspect(d.files);
    if (this.draft === d) this.issueList = issues;
  }
  async export() {
    const d = this.draft!;
    if (!this.bridge) throw Error('Open the desktop app to export an .osk file.');
    if (!this.issueList || this.issueList.some((i) => i.fatal)) return;
    if (await this.bridge.export(d.name, archive(d))) this.notice = 'Skin archive exported.';
    this.issueList = undefined;
  }
  refreshFavorites() {
    this.favorites = read('favorites', this.favorites);
  }
  star(d: Reference, asset = '') {
    this.refreshFavorites();
    const old = this.favorites.find((f) => matches(f, d) && f.asset === asset);
    const next = old
      ? this.favorites.filter((f) => f !== old)
      : [...this.favorites, { ...reference(d), asset }];
    try {
      this.write('favorites', next);
      this.favorites = next;
    } catch (e) {
      this.problem = message(e);
    }
  }
  linked(f: Favorite) {
    return f.installed
      ? this.installed.some((s) => s.source === f.client && s.id === f.installed!.id)
      : this.summaries.some((s) => s.id === f.id) || this.donor?.id === f.id;
  }
  reconnect(d: Reference) {
    if (!d.installed) return;
    this.refreshFavorites();
    const next = this.favorites.map((f) =>
      !this.linked(f) && f.installed && f.client === d.client && f.signature === d.signature
        ? { ...f, installed: d.installed }
        : f,
    );
    if (next.some((f, i) => f !== this.favorites[i])) {
      this.write('favorites', next);
      this.favorites = next;
    }
  }
  async findMoved(all = false) {
    if (!this.bridge) return;
    const missing = this.favorites.filter((f) => f.installed && !this.linked(f));
    if (!missing.length) return;
    const found: Record<string, InstalledSkin[]> = Object.create(null);
    for (const skin of this.installed) {
      if (
        !missing.some((f) => f.client === skin.source && (all || skin.name === f.installed?.name))
      )
        continue;
      try {
        const files = await this.bridge.open(skin.id);
        if (!files) continue;
        const key = skin.source + (await fingerprint(await indexFiles(unwrap(files).files)));
        (found[key] ??= []).push(skin);
      } catch {
        /* Keep unavailable entries until the source can be read again. */
      }
    }
    for (const f of missing) {
      const options = found[f.client + f.signature];
      if (options?.length === 1) this.reconnect({ ...f, installed: options[0] });
      else if (options?.length)
        this.notice = 'Multiple copies match. Choose a matching skin in the library to relink.';
    }
  }
  stop() {
    this.audition?.abort();
    this.audition = undefined;
  }
  async listen(data: string, gain = 1, normalize = false) {
    this.stop();
    const c = (this.audition = new AbortController());
    try {
      await audition(this.p.audio.audio, data, gain, normalize, c.signal);
    } catch (error) {
      if (!c.signal.aborted) this.problem = message(error);
    }
  }
}
