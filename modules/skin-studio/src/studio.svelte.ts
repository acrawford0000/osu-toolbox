import { grades } from './results';
import { remapKeys, shifted, identities, replacementIdentities } from './hud-identity';
import {
  Player,
  Linked,
  ReplayFilters,
  SkinFilters,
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
import {
  upload,
  uploads,
  workingFiles,
  list,
  load,
  save,
  saveEdits,
  indexFiles,
  fingerprint,
  type Summary,
} from './storage';
import { mark, restore, defaultMark, type Bookmark } from './preview';
import { inspect, type Entry, type Issue } from './catalog';
import { audition } from './audio';
import { folderView, reconcileFolders } from './files';
export type Page =
  | 'library'
  | 'workspace'
  | 'folders'
  | 'elements'
  | 'sounds'
  | 'ini'
  | 'favorites'
  | 'settings'
  | 'examples';
function read<T>(key: string, fallback: T): T {
  try {
    return JSON.parse(localStorage.getItem('studio.' + key) ?? 'null') ?? fallback;
  } catch {
    return fallback;
  }
}
class AssetFilters {
  query = $state('');
  group = $state('');
  status = $state('');
  page = $state(0);
  kind = $state('');
  sort = $state('default');
  stars = $state(true);
  allModes = $state(false);
  alternatives = $state({ term: '', filter: '', sort: 'name', prioritize: true });
  focus(query: string) {
    this.query = query;
    this.group = this.status = this.kind = '';
    this.page = 0;
  }
}

export class Studio {
  readonly p: Player;
  readonly links: Linked;
  readonly skinSearch = new SkinFilters();
  readonly favoriteSearch = new SkinFilters();
  importTarget = $state<Client>('stable');
  readonly filters = new ReplayFilters();
  readonly viewer: Viewer;
  readonly bridge?: StudioBridge;
  page = $state<Page>('library');
  view = $state('edit');
  scene = $state<LayoutScene>('hud');
  modsOpen = $state(false);
  grade = $state<import('./results').Grade>('A');
  preparing = $state(false);
  proposal = $state.raw<{ base: Draft; files: Files; label: string }>();
  layoutDialogOpen = $state(false);
  layoutProposal = $state.raw<{
    base: Draft;
    files: Files;
    label: string;
    mode: number;
    scene: LayoutScene;
  }>();
  layoutReview = $derived.by(() =>
    this.layoutProposal?.base === this.draft &&
    this.layoutProposal?.mode === this.mode &&
    this.layoutProposal?.scene === this.scene &&
    this.page === 'workspace'
      ? this.layoutProposal
      : undefined,
  );
  previewError = $state('');
  ratio = $state('16:9');
  split = $state(0.5);
  grid = $state(false);
  draft = $state.raw<Draft>();
  donor = $state.raw<Draft>();
  // A raw import can share a library ID. Only a loaded snapshot authorizes a write.
  private donorHead = $state.raw<{ draft: Draft; revision: number }>();
  get editableDonor() {
    const head = this.donorHead;
    return head && head.draft === this.donor && this.draft && this.draft.id !== head.draft.id
      ? head
      : undefined;
  }
  summaries = $state.raw<Summary[]>([]);
  installed = $state.raw<InstalledSkin[]>([]);
  unavailable = $state(0);
  favorites = $state.raw<Favorite[]>(read('favorites', []));
  bookmarks = $state.raw<Record<number, Bookmark>>(read('bookmarks', {}));
  private readonly legacy = read<Bookmark | undefined>('default', undefined);
  private homes = $state.raw<Record<number, Bookmark>>(
    read('defaults', this.legacy ? { [this.legacy.mode]: this.legacy } : {}),
  );
  get home() {
    return this.homes[this.mode];
  }
  setPlaybackRate(value: string) {
    this.p.rate = value;
    this.write('previewSpeed', value);
  }
  async switchMode(mode: number, startup = false) {
    if (!Number.isInteger(mode) || mode < 0 || mode > 3) return;
    const source = this.homes[mode] ?? (!startup ? this.bookmarks[mode] : undefined);
    const fallback = { ...defaultMark(mode), ratio: this.ratio };
    await this.preview(source ?? fallback);
    if (source && (this.p.problem || !this.p.map || this.mode !== mode)) {
      const error = this.p.problem;
      await this.preview(fallback);
      this.notice = 'The saved map is unavailable. Using the built-in preview. ' + error;
    }
    // Explicit checkpoint loads keep their recorded speed.
    const rate = read('previewSpeed', '');
    if (['0.25', '0.5', '0.75', '1', '1.25', '1.5', '2'].includes(rate)) this.p.rate = rate;
  }
  get mode() {
    return this.p.replay?.mode ?? 0;
  }
  motion = $state(
    read('motion', matchMedia('(prefers-reduced-motion: reduce)').matches ? 'off' : 'visible'),
  );
  get showAllModes() {
    return this.elementFilters.allModes;
  }
  set showAllModes(value: boolean) {
    this.elementFilters.allModes = value;
  }
  sourceIndex = $state.raw<Awaited<ReturnType<StudioBridge['catalog']>>>([]);
  shelf = $state.raw<Awaited<ReturnType<typeof uploads>>>([]);
  uploadStars = $state.raw<string[]>(read('uploadStars', []));
  order = $state.raw<string[]>(read('order', []));
  indexing = $state(false);
  skipped = $state(0);
  private indexed?: InstalledSkin[];
  releaseIndex() {
    this.indexed = undefined;
  }
  async indexSources() {
    if (this.indexing) return;
    this.shelf = await uploads();
    if (!this.bridge || this.indexed === this.installed || this.indexing) return;
    this.indexing = true;
    const skins = this.installed;
    this.sourceIndex = [];
    this.skipped = 0;
    try {
      for (let i = 0; i < skins.length && this.installed === skins; i += 32) {
        const ids = skins.slice(i, i + 32).map((k) => k.id);
        try {
          const rows = await this.bridge.catalog(ids);
          if (rows?.length) this.sourceIndex = [...this.sourceIndex, ...rows];
          this.skipped += ids.length - (rows?.length ?? 0);
        } catch {
          this.skipped += ids.length;
        }
      }
      this.indexed = skins;
    } finally {
      this.indexing = false;
    }
  }
  async keep(files: Files | null) {
    if (!files) return;
    const picked = Object.fromEntries(media(files).map((k) => [k, files[k]!]));
    if (!Object.keys(picked).length) throw Error('Choose images or sounds.');
    const id = await upload(picked);
    this.shelf = await uploads();
    this.notice = 'Saved to Toolbox uploads. Select a slot and apply a replacement to use it.';
    return id;
  }
  async starInstalled(skin: InstalledSkin, asset: string) {
    const current = this.favorites.find((f) => f.installed?.id === skin.id && f.asset === asset);
    if (current) {
      this.star(current, asset);
      return;
    }
    const raw = await this.bridge?.open(skin.id);
    if (!raw) throw Error('Skin unavailable.');
    const signature = await fingerprint(await indexFiles(unwrap(raw).files));
    this.star(
      { id: crypto.randomUUID(), installed: skin, signature, client: skin.source, name: skin.name },
      asset,
    );
  }
  source = $state('draft');
  readonly elementFilters = new AssetFilters();
  readonly soundFilters = new AssetFilters();
  get query() {
    return this.elementFilters.query;
  }
  set query(value: string) {
    this.elementFilters.focus(value);
  }
  example = $state({ index: 0, step: 0 });
  selected = $state('');
  // Only HUD identities persist for favorites. Other scenes keep their addresses
  // paired with the undo snapshots for the lifetime of this editor.
  private sceneKeys = new WeakMap<Draft, Record<string, Record<string, string>>>();
  private locks = $state.raw(new Set<string>());
  resetLocks() {
    this.locks = new Set();
  }
  private keyFor(id: string) {
    const d = this.draft!;
    const keys = this.scene === 'hud' ? d.hudKeys : this.sceneKeys.get(d)?.[this.scene];
    return keys?.[id] ?? id;
  }
  toggleLock(id: string) {
    const key = this.keyFor(id);
    const next = new Set(this.locks);
    if (!next.delete(key)) next.add(key);
    this.locks = next;
  }
  protectedLayer(id: string) {
    for (const lock of this.locked)
      if (id === lock || id.startsWith(lock + '.') || lock.startsWith(id + '.')) return true;
    return false;
  }
  canChange(id: string, action?: 'up' | 'down' | 'delete' | 'duplicate') {
    if (this.busy || this.layoutReview || this.protectedLayer(id)) return false;
    if (action !== 'up' && action !== 'down') return true;
    const neighbor = shifted(id, { id, op: action });
    return (
      !!neighbor && this.stack.some((l) => l.id === neighbor) && !this.protectedLayer(neighbor)
    );
  }
  layerId = $state('');
  focusAddedLayer = false;
  stack = $derived(
    this.draft?.client === 'lazer'
      ? layers(this.layoutReview?.files ?? this.draft.files, this.mode, this.scene)
      : [],
  );
  locked = $derived(
    new Set(this.stack.filter((l) => this.locks.has(this.keyFor(l.id))).map((l) => l.id)),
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
  // A late picker result must not turn into a transfer after Cancel or Back.
  comparisonRequest = $state<symbol>();
  comparisonTarget = $state<'workspace' | 'elements' | 'sounds' | 'folders'>('workspace');
  folders = $state(folderView());
  get choosingComparison() {
    return !!this.comparisonRequest;
  }
  set choosingComparison(active: boolean) {
    this.comparisonRequest = active ? Symbol() : undefined;
    this.comparisonTarget = 'workspace';
  }
  private prior?: { files: Files; index: Files };
  private queue = Promise.resolve();
  private audition?: AbortController;
  constructor(viewer: Viewer, bridge?: StudioBridge) {
    this.viewer = viewer;
    this.bridge = bridge;
    this.p = new Player(viewer, false);
    this.links = new Linked(this.p, viewer);
    this.links.onStage = (scene) => {
      if (scene !== 'hud' && scene !== 'song-select' && scene !== 'mods' && scene !== 'results')
        return;
      this.modsOpen = scene === 'mods';
      this.scene = scene === 'mods' ? 'song-select' : scene;
      this.layerId = '';
    };
    this.links.onGrade = (value) => {
      const grade = grades.find((g) => g.value === value);
      if (grade) this.grade = grade.value;
    };
  }
  changeReplay() {
    this.p.pause();
    this.filters.focusSearch();
    this.p.page = 'recent';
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
      const startMode = read('startMode', this.legacy?.mode ?? 0);
      await this.switchMode([0, 1, 2, 3].includes(startMode) ? startMode : 0, true);
      this.summaries = await list();
      const id = read('active', '');
      if (this.summaries.some((s) => s.id === id)) {
        await this.resume(id);
        this.notice ||= 'Restored your last working copy.';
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
      const next = { ...this.homes, [item.mode]: item };
      this.write('defaults', next);
      this.write('startMode', item.mode);
      this.homes = next;
      this.notice = 'Default Auto map saved for this mode.';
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
    let pending;
    do {
      pending = this.queue;
      await pending;
    } while (pending !== this.queue);
    if (this.saveError) throw Error(this.saveError);
  }
  async reviewSave() {
    await this.flush();
    this.summaries = await list();
    const current = this.summaries.find((item) => item.id === this.draft?.id);
    if (!current || current.revision !== this.revision)
      throw Error('This skin changed in another window. Duplicate your edits before reopening it.');
    return current;
  }
  async saveEdits(reviewed: Summary) {
    await this.flush();
    if (reviewed.id !== this.draft?.id || reviewed.revision !== this.revision)
      throw Error('The working copy changed. Review it before saving again.');
    await saveEdits(reviewed.id, reviewed.revision, reviewed.saved?.revision);
    this.summaries = await list();
    this.notice = 'Saved “' + reviewed.name + '” in Skin Studio.';
  }
  persist() {
    this.notice = '';
    this.saving = true;
    const draft = this.draft!;
    this.queue = this.queue.then(async () => {
      if (this.draft !== draft) return;
      try {
        const files = workingFiles(draft);
        const index = await indexFiles(files, this.prior);
        this.revision = await save(draft, index, this.revision);
        this.prior = { files, index };
        this.summaries = await list();
        this.write('active', draft.id);
        this.saveError = '';
      } catch (error) {
        this.saveError = 'Could not update the recovery copy. ' + message(error);
      } finally {
        if (this.draft === draft) this.saving = false;
      }
    });
  }
  private activate(draft: Draft, version = 0, index?: Files) {
    this.stop();
    this.proposal = undefined;
    this.layoutProposal = undefined;
    this.draft = draft;
    this.folders = folderView();
    this.past = [];
    this.future = [];
    this.revision = version;
    this.saveError = '';
    this.layerId = '';
    this.source = 'draft';
    this.selected = '';
    this.modsOpen = false;
    this.links.mods = '';
    this.scene = 'hud';
    this.view = 'edit';
    this.issueList = undefined;
    this.page = 'workspace';
    this.choosingComparison = false;
    this.prior = index ? { files: workingFiles(draft), index } : undefined;
  }
  // A rejected revision check or failed transaction must leave the source,
  // including its Undo history, available for duplication or export.
  private async commitCopy(draft: Draft, index: Files, revision: number, restoringSave?: number) {
    const source = this.draft;
    const next = await save(draft, index, revision, restoringSave);
    this.summaries = await list();
    if (this.draft !== source) {
      this.notice = 'The copy was updated in the library. Your newer edits are still open.';
      return;
    }
    this.write('active', draft.id);
    this.activate(draft, next, index);
  }
  async restoreVersion(target: Summary, version: 'saved' | 'previous') {
    await this.flush();
    const saved = version === 'saved';
    const { draft, index, revision, savedRevision } = await load(target.id, saved ? 'saved' : true);
    if (revision !== target.revision || (saved && savedRevision !== target.saved?.revision))
      throw Error('This skin changed in another window. Refresh the library and try again.');
    await this.commitCopy(draft, index, revision, saved ? savedRevision : undefined);
  }
  async resume(id: string, donor = false) {
    const request = this.comparisonRequest;
    await this.flush();
    const { draft, index, revision } = await load(id);
    if (donor) {
      if (request === this.comparisonRequest) {
        this.setDonor(draft);
        this.donorHead = { draft, revision };
      }
      return;
    }
    this.write('active', draft.id);
    this.activate(draft, revision, index);
  }
  async create(name: string, client: Client, copy = false) {
    const clean = this.validName(name);
    const files = copy ? rename(this.draft!.files, clean) : newLazer(clean);
    if (client === 'stable' && !copy) delete files['skininfo.json'];
    const index = await indexFiles(files);
    const signature = await fingerprint(index);
    if (!copy || !this.saveError) await this.flush();
    const draft = {
      files,
      id: crypto.randomUUID(),
      signature,
      client,
      name: clean,
      wrapper: copy ? this.draft!.wrapper : '',
      disabled: copy ? this.draft!.disabled : undefined,
      hudKeys: copy ? this.draft!.hudKeys : undefined,
    };
    const manifest = draft.disabled
      ? await indexFiles(workingFiles(draft), { files, index })
      : index;
    await this.commitCopy(draft, manifest, 0);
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
    if (target.id === current.id || target.client !== current.client)
      throw Error('Choose a different working copy for the same game client.');
    const files = rename(current.files, target.name);
    const draft = { ...current, id: target.id, installed: undefined, name: target.name, files };
    const index = await indexFiles(workingFiles(draft), this.prior);
    await this.commitCopy(draft, index, target.revision);
  }
  async open(skin?: InstalledSkin, donor = false, folder = false, client?: Client) {
    if (!this.bridge) throw Error('Open the desktop app to import a skin.');
    const request = this.comparisonRequest;
    const raw = await this.bridge.open(skin?.id ?? null, folder);
    if (raw) await this.openFiles(raw, client, skin, donor, request);
  }
  async openFiles(
    raw: Files,
    client?: Client,
    skin?: InstalledSkin,
    donor = false,
    request?: symbol,
  ) {
    if (donor && request !== this.comparisonRequest) return;
    const { files, wrapper } = unwrap(raw);
    const source =
      skin?.source ?? (readText(files, 'skininfo.json') ? 'lazer' : (client ?? 'stable'));
    const name = skin?.name || title(files) || 'Imported skin';
    const index = await indexFiles(files);
    const signature = await fingerprint(index);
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
    if (donor && request !== this.comparisonRequest) return;
    if (skin) this.reconnect(incoming);
    if (donor) {
      this.setDonor(incoming);
      return;
    }
    if (existing) {
      await this.resume(existing.id);
      this.notice = 'Opened the saved working copy. Select the original as Skin 2.';
      return;
    }
    await this.flush();
    await this.commitCopy(incoming, index, 0);
  }
  async adoptDonor() {
    await this.flush();
    if (!this.donor) return;
    this.activate(this.donor);
    this.persist();
  }
  async copyRight(source: Draft, target: Draft, files: Files) {
    const head = this.editableDonor;
    if (!head || head.draft !== target || source !== this.draft)
      throw Error('The skin changed. Select Skin 2 again.');
    await this.flush();
    if (
      Object.keys(target.files).length === Object.keys(files).length &&
      Object.entries(files).every(([key, data]) => target.files[key] === data)
    ) {
      const stored = (await list()).find((d) => d.id === target.id);
      if (
        stored?.revision !== head.revision ||
        head !== this.editableDonor ||
        source !== this.draft
      )
        throw Error('The selected working copy changed in another window.');
      this.notice = 'These files are already identical in the selected copy.';
      return;
    }
    const next = { ...target, files, hudKeys: identities(target, files, this.mode) };
    const index = await indexFiles(workingFiles(next));
    if (head !== this.editableDonor || source !== this.draft)
      throw Error('The skin changed. Select Skin 2 again.');
    const revision = await save(next, index, head.revision);
    if (head === this.donorHead) {
      this.donor = next;
      this.donorHead = { draft: next, revision };
    }
    this.notice =
      'Copied to ' +
      target.name +
      '. Use Switch skin → Restore previous revision before its next edit. Undo applies only to ' +
      source.name +
      '.';
    try {
      this.summaries = await list();
    } catch {
      this.problem = 'The copy was saved. Refresh the library to see its new revision.';
    }
  }
  setDonor(draft: Draft) {
    this.donorHead = undefined;
    this.donor = draft;
    this.folders.paths[1] = '';
    this.folders.pages[1] = 0;
    if (this.draft && this.comparisonTarget === 'folders') {
      this.choosingComparison = false;
      this.page = 'folders';
      this.notice = 'Skin 2 loaded.';
      return;
    }
    if (this.draft && this.comparisonTarget === 'workspace' && this.page !== 'favorites') {
      if (this.view !== 'wipe') this.view = 'compare';
      this.page = 'workspace';
      this.choosingComparison = false;
      return;
    }
    const target = this.comparisonTarget === 'sounds' ? 'sounds' : 'elements';
    const filters = target === 'sounds' ? this.soundFilters : this.elementFilters;
    if (!this.choosingComparison) filters.focus('');
    else {
      // Donors contain actual files. Fallback-only rows and lazer HUD groups may disappear.
      if (filters.status === 'missing') filters.status = '';
      if (filters.group === 'layout' && draft.client !== 'lazer') filters.group = '';
    }
    this.choosingComparison = false;
    this.source = 'donor';
    this.selected = '';
    if (this.draft) {
      this.page = target;
      this.notice = 'Preview files from Skin 2 and choose what to copy.';
    } else this.notice = 'Reference loaded. Create or open the destination skin.';
  }
  edit(
    files: Files,
    name?: string,
    combine = false,
    move?: Parameters<typeof shifted>[1],
    disabled: Files | undefined = this.draft?.disabled,
  ) {
    const d = this.draft!;
    const replaceLayout = this.layoutReview?.files === files;
    const replaceHud = replaceLayout && this.scene === 'hud';
    if (!combine) this.past = [...this.past.slice(-29), d];
    this.future = [];
    this.issueList = undefined;
    this.proposal = undefined;
    this.layoutProposal = undefined;
    this.draft = {
      ...d,
      files,
      disabled,
      hudKeys: replaceHud
        ? replacementIdentities(d, files, this.mode)
        : identities(d, files, this.mode, this.scene === 'hud' ? move : undefined),
      name: name ?? d.name,
    };
    const keys = this.sceneKeys.get(d);
    if (this.scene !== 'hud' && (move || replaceLayout)) {
      const current = layers(files, this.mode, this.scene);
      const previous = replaceLayout ? [] : layers(d.files, this.mode, this.scene);
      this.sceneKeys.set(this.draft, {
        ...keys,
        [this.scene]: remapKeys(
          replaceLayout ? undefined : keys?.[this.scene],
          previous,
          current,
          move,
        ),
      });
    } else if (keys) this.sceneKeys.set(this.draft, keys);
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
    this.proposal = undefined;
    this.layoutProposal = undefined;
    this.draft = next;
    reconcileFolders(this.folders, next.files);
    this.notice = '';
    this.issueList = undefined;
    this.persist();
  }
  update(patch: Parameters<typeof changeLayer>[3], id = this.layer?.id) {
    if (this.layoutReview) return;
    if (!id || this.draft?.client !== 'lazer') return;
    if (!this.canChange(id, typeof patch === 'string' ? patch : undefined)) return;
    try {
      const files = changeLayer(this.draft.files, this.mode, id, patch, this.scene);
      if (files !== this.draft.files) {
        const move = typeof patch === 'string' ? { id, op: patch } : undefined;
        const index = this.stack.findIndex((l) => l.id === id);
        this.edit(files, undefined, false, move);
        if (patch === 'duplicate') this.layerId = shifted(id, { id, op: 'down' })!;
        else
          this.layerId =
            shifted(id, move) ?? this.stack[Math.min(index, this.stack.length - 1)]?.id ?? '';
      }
    } catch (e) {
      this.problem = message(e);
    }
  }
  add(entry?: Entry, image?: string) {
    if (this.draft?.client !== 'lazer') return;
    const scene =
      entry?.scene === 'song-select' || entry?.scene === 'results'
        ? entry.scene
        : entry?.scene === 'gameplay' && this.scene !== 'playfield'
          ? 'hud'
          : this.scene;
    const scope =
      scene === 'playfield' || (scene === 'hud' && entry?.modes.length)
        ? (['osu', 'taiko', 'fruits', 'mania'][this.mode] as LayoutScope)
        : undefined;
    const files = addLayer(
      this.draft.files,
      this.mode,
      entry?.id ?? 'SkinnableSprite',
      entry?.type,
      image,
      {
        scope,
        scene,
      },
    );
    this.scene = scene;
    if (scene === 'results') {
      if (!this.links.slots.length) this.p.pause();
      this.focusAddedLayer = true;
    }
    this.edit(files);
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
        next = addLayer(next, this.mode, 'SkinnableSprite', undefined, name, this.scene);
    }
    this.edit(next);
    this.selected = media(files)[0] ?? '';
    this.source = 'draft';
    if (images) {
      this.page = 'workspace';
      this.view = 'edit';
      this.layerId =
        this.stack
          .filter(
            (l) =>
              l.scope ===
              (this.scene === 'playfield'
                ? ['osu', 'taiko', 'fruits', 'mania'][this.mode]
                : 'global'),
          )
          .at(-1)?.id ?? '';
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
  async referenceSound(stem: string) {
    this.stop();
    if (this.donor?.name.toLowerCase() === 'default') {
      const sample = media(this.donor.files).find(
        (key) => key.toLowerCase().replace(/\.(wav|ogg|mp3)$/, '') === stem,
      );
      if (sample) return this.listen(this.donor.files[sample]!, sample);
    }
    const installed = this.installed.find(
      (s) => s.name.toLowerCase() === 'default' && s.source === this.draft?.client,
    );
    const sample = this.sourceIndex
      .find((s) => s.id === installed?.id)
      ?.files.find((f) => f.name.toLowerCase().replace(/\.(wav|ogg|mp3)$/, '') === stem);
    if (sample && installed && this.bridge) {
      const files = await this.bridge.members(installed.id, [sample.name]);
      if (files[sample.name] !== undefined) return this.listen(files[sample.name]!, sample.name);
    }
    this.notice = 'Synthesized reference · Original sample unavailable.';
    const ctx = this.p.audio.audio;
    await ctx.resume();
    const osc = ctx.createOscillator(),
      gain = ctx.createGain();
    osc.type = stem.includes('clap') ? 'triangle' : 'sine';
    osc.frequency.value = stem.includes('whistle')
      ? 1160
      : stem.includes('drum')
        ? 150
        : stem.includes('finish')
          ? 520
          : 760;
    gain.gain.setValueAtTime(0.12, ctx.currentTime);
    gain.gain.exponentialRampToValueAtTime(0.001, ctx.currentTime + 0.1);
    osc.connect(gain);
    gain.connect(ctx.destination);
    osc.start();
    osc.stop(ctx.currentTime + 0.11);
    osc.onended = () => {
      osc.disconnect();
      gain.disconnect();
    };
  }
  async listen(data: string, name: string, gain = 1, normalize = false) {
    this.stop();
    const c = (this.audition = new AbortController());
    try {
      await audition(this.p.audio.audio, data, gain, normalize, c.signal, name);
    } catch (error) {
      if (!c.signal.aborted) this.problem = message(error);
    }
  }
}
