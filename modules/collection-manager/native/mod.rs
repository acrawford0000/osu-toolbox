//! Offline collection editing and bounded exchange for both Slint hosts.
#![forbid(unsafe_code)]

mod draft;
use crate::{CollectionManagerState as State, Toolbox};
use draft::Draft;
use score_engine::{
    BeatmapRefresh, CollectionInfo, FolderRegistry, Profile,
    catalog::{Beatmap, Query, Sort},
    collection_copies::{Copy, Version, exchange},
};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

type Result<T> = std::result::Result<T, &'static str>;
const RESTORE_FAILED: &str =
    "Restore failed. Check storage and reload the latest version. Your current copy was preserved.";
const STORAGE: &str = "Could not open shared Toolbox storage. Check permissions and retry.";
const SAVE: &str = "Save failed. Check the copy name and storage, or reload if another window saved first. Your draft is intact.";
const STALE_SAVE: &str = "A newer version was saved. Your draft is intact. Reload to discard your edits and open the latest version.";
const SIZES: [usize; 3] = [20, 40, 80];

struct Store {
    profile: Profile,
    home: PathBuf,
    _scratch: tempfile::TempDir,
}

impl Store {
    fn open() -> Result<Self> {
        let root = crate::data_root().ok_or(STORAGE)?;
        let home = toolbox_storage::shared_home(&root);
        let scratch = tempfile::tempdir().map_err(|_| STORAGE)?;
        let profile = Profile::open_shared(scratch.path(), &home).map_err(|_| STORAGE)?;
        Ok(Self {
            profile,
            home,
            _scratch: scratch,
        })
    }
}

#[derive(Default)]
struct Local {
    head: Option<Version>,
    draft: Draft,
}

fn stamp(version: &Version) -> String {
    chrono::DateTime::from_timestamp_millis(version.saved_at)
        .map(|date| {
            date.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S %:z")
                .to_string()
        })
        .unwrap_or_else(|| "Date unavailable".into())
}

fn restore_allowed(local: &Local, versions: &[Version], selected: usize) -> bool {
    let Some(current) = &local.head else {
        return false;
    };
    !local.dirty()
        && versions.first() == Some(current)
        && versions
            .get(selected)
            .is_some_and(|old| old.id == current.id && old.version < current.version)
}

impl Local {
    fn saved(copy: Copy) -> Self {
        let draft = Draft::new(copy.version.name.clone(), copy.hashes);
        Self {
            head: Some(copy.version),
            draft,
        }
    }
    fn dirty(&self) -> bool {
        self.draft.edits() > 0
            || self.draft.name != self.head.as_ref().map_or("", |v| v.name.as_str())
    }
}

enum Mode {
    Edit,
    Import(Vec<exchange::Preview>),
    Game(Vec<CollectionInfo>),
    History(Vec<Version>),
    Catalog(Vec<Beatmap>, usize),
}

#[derive(Default)]
struct Filter {
    search: String,
    sort: usize,
    reverse: bool,
    missing: bool,
    ungrouped: bool,
    closed: HashSet<String>,
    offset: usize,
}

impl Filter {
    fn ordered(&self) -> bool {
        self.ungrouped
            && self.sort == 0
            && !self.reverse
            && !self.missing
            && self.search.is_empty()
            && self.closed.is_empty()
    }
}

#[derive(Default)]
struct Scope {
    label: String,
    installation: String,
    collection: String,
    revision: Option<String>,
}

struct Session {
    scopes: Vec<Scope>,
    preview_ready: bool,
    origin: String,
    locals: Vec<Local>,
    active: usize,
    other: Vec<Version>,
    mode: Mode,
    preview: Draft,
    option: usize,
    filter: Filter,
    editor_size: usize,
    catalog_size: usize,
    metadata: HashMap<String, score_engine::collection_copies::Map>,
    known: HashSet<String>,
    rows: Vec<(usize, Option<String>)>,
}

impl Session {
    fn new() -> Self {
        Self {
            scopes: Vec::new(),
            preview_ready: false,
            origin: String::new(),
            locals: vec![Local::default()],
            active: 0,
            other: Vec::new(),
            mode: Mode::Edit,
            preview: Draft::default(),
            option: 0,
            filter: Filter::default(),
            editor_size: SIZES[0],
            catalog_size: SIZES[0],
            metadata: HashMap::new(),
            known: HashSet::new(),
            rows: Vec::new(),
        }
    }

    fn size(&self) -> usize {
        match self.mode {
            Mode::Edit => self.editor_size,
            Mode::Catalog(..) => self.catalog_size,
            _ => SIZES[0],
        }
    }

    fn local(&self) -> &Local {
        &self.locals[self.active]
    }
    fn draft(&self) -> &Draft {
        match self.mode {
            Mode::Edit => &self.local().draft,
            _ => &self.preview,
        }
    }
    // In Catalog the draft selection is the replacement target, not the candidate.
    fn selected_map(&self) -> Option<&Beatmap> {
        let draft = self.draft();
        let index = draft.selected?;
        if !self
            .rows
            .iter()
            .any(|(i, group)| *i == index && group.is_none())
        {
            return None;
        }
        let map = match &self.mode {
            Mode::Catalog(items, _) => items.get(index)?,
            _ => &self.metadata.get(draft.entries.get(index)?)?.beatmap,
        };
        Some(map)
    }

    fn reset(&mut self, mode: Mode) {
        self.mode = mode;
        self.scopes.clear();
        self.preview_ready = false;
        self.origin.clear();
        self.preview = Draft::default();
        self.filter = Filter::default();
        self.option = 0;
        self.metadata.clear();
        self.known.clear();
    }

    fn choose(&mut self, index: usize, p: &Profile, stop: &AtomicBool) -> Result<()> {
        let draft = match &self.mode {
            Mode::Edit => {
                if index >= self.locals.len() {
                    let v = self.other.get(index - self.locals.len()).ok_or(STORAGE)?;
                    let copy = p.collection_copy(&v.id, v.version).map_err(|_| STORAGE)?;
                    self.other.remove(index - self.locals.len());
                    self.active = self.locals.len();
                    self.locals.push(Local::saved(copy));
                } else {
                    self.active = index;
                }
                self.reset(Mode::Edit);
                return Ok(());
            }
            Mode::History(history) => {
                let v = history.get(index).ok_or(STORAGE)?;
                let copy = p
                    .collection_copy(&v.id, v.version)
                    .map_err(|_| "Backup verification failed.")?;
                if copy.version != *v {
                    return Err("Backup changed. Reopen copy history.");
                }
                Draft::new(v.name.clone(), copy.hashes)
            }
            Mode::Import(files) => {
                let item = files.get(index).ok_or("No collection selected.")?;
                Draft::new(item.name.clone(), item.hashes.clone())
            }
            Mode::Game(games) => {
                let g = games.get(index).ok_or("No collection selected.")?;
                let mut hashes = Vec::new();
                loop {
                    if stop.load(Ordering::Relaxed) {
                        return Err("Preview cancelled.");
                    }
                    let page = p
                        .collection_page(&g.id, &g.revision, hashes.len() as u32, 500)
                        .map_err(|_| "Source unavailable or changed. Refresh and preview again.")?;
                    let empty = page.hashes.is_empty();
                    hashes.extend(page.hashes);
                    if hashes.len() == page.total as usize {
                        self.origin = page.source;
                        break Draft::new(page.name, hashes);
                    }
                    if empty || hashes.len() >= 100_000 {
                        return Err("Incomplete game collection.");
                    }
                }
            }
            Mode::Catalog(..) => {
                let previous = self.option;
                let offset = self.filter.offset;
                self.option = index;
                self.filter.offset = 0;
                if let Err(error) = self.catalog(p) {
                    self.option = previous;
                    self.filter.offset = offset;
                    return Err(error);
                }
                return Ok(());
            }
        };
        self.preview_ready = true;
        self.preview = draft;
        self.option = index;
        self.filter = Filter::default();
        self.metadata.clear();
        self.known.clear();
        Ok(())
    }

    fn catalog(&mut self, p: &Profile) -> Result<()> {
        let f = &self.filter;
        let scope = self
            .scopes
            .get(self.option)
            .ok_or("Select a search scope.")?;
        let page = p
            .beatmaps(&Query {
                installation: scope.installation.clone(),
                collection: scope.collection.clone(),
                collection_revision: scope.revision.clone(),
                search: f.search.clone(),
                offset: f.offset as u32,
                limit: self.catalog_size as u32,
                sort: match f.sort {
                    1 => Sort::Artist,
                    3 => Sort::Difficulty,
                    _ => Sort::Title,
                },
                descending: f.reverse,
                ..Query::default()
            })
            .map_err(|_| "Catalog unavailable. Refresh game sources or add an MD5 directly.")?;
        self.preview.selected = None;
        self.mode = Mode::Catalog(page.items, page.total as usize);
        Ok(())
    }

    fn run(&mut self, job: &Job, store: &Store) -> Result<String> {
        let p = &store.profile;
        let index = job.index;
        // History can only revisit read-only destinations. Never replay a
        // user operation such as save, replace, import, or restore-backup.
        let cmd = match job.command.as_str() {
            "navigate-edit" => "back",
            "navigate-catalog" => "catalog",
            "navigate-history" => "history",
            "navigate-game" => "game",
            "navigate-current" => "jump",
            other => other,
        };
        let stop = &job.stop;
        let mut status = String::new();
        let opening = matches!(cmd, "new" | "create")
            || (cmd == "choose" && matches!(self.mode, Mode::Edit) && index >= self.locals.len());
        if opening
            && (self.locals.len() >= 100
                || self
                    .locals
                    .iter()
                    .map(|l| l.draft.entries.len())
                    .sum::<usize>()
                    >= 500_000)
        {
            return Err("Close a draft before opening another.");
        }
        match cmd {
            "close" => {
                self.locals.remove(self.active);
                if self.locals.is_empty() {
                    self.locals.push(Local::default());
                }
                self.active = self.locals.len() - 1;
                self.reset(Mode::Edit);
                status = "Closed the draft. Use Local copies to reopen saved versions.".into();
            }
            "new" => {
                self.active = self.locals.len();
                self.locals.push(Local::default());
                self.reset(Mode::Edit);
            }
            "copies" => {
                self.other = p.collection_copies().map_err(|_| STORAGE)?;
                let open: HashSet<_> = self
                    .locals
                    .iter()
                    .filter_map(|l| l.head.as_ref().map(|v| &v.id))
                    .collect();
                self.other.retain(|v| !open.contains(&v.id));
                status = format!(
                    "{} saved copies. Choose a copy in Collection preview.",
                    self.other.len() + open.len()
                );
            }
            "choose" => {
                if let Err(message) = self.choose(index, p, stop) {
                    if matches!(self.mode, Mode::History(_) | Mode::Game(_)) {
                        self.preview_ready = false;
                        self.preview = Draft::default();
                        self.option = index;
                    }
                    return Err(message);
                }
            }
            "back" => self.reset(Mode::Edit),
            "import" => {
                let path = job.path.as_ref().ok_or("Import cancelled.")?;
                let files = exchange::preview(path, stop)?;
                if files.is_empty() {
                    return Err("This file contains no collections.");
                }
                self.reset(Mode::Import(files));
                self.choose(0, p, stop)?;
                status = "Preview the selected collection before creating a separate copy.".into();
            }
            "game" | "refresh" => {
                if cmd == "refresh" {
                    let report = p.refresh_beatmaps_with(&job.refresh).map_err(
                        |_| "Refresh cancelled or unavailable. Check approved installations.",
                    )?;
                    status = format!("Refresh completed with {} warnings.", report.warnings);
                }
                let Ok(games) = p.collections() else {
                    self.reset(Mode::Game(Vec::new()));
                    return Err("Could not read the catalog. Refresh approved sources and retry.");
                };
                let empty = games.is_empty();
                self.reset(Mode::Game(games));
                if empty {
                    return Err(
                        "No indexed collections available. Check approved folders and refresh all sources.",
                    );
                }
                self.choose(0, p, stop)?;
            }
            "history" => {
                let v = self.local().head.as_ref().ok_or(STORAGE)?;
                let versions = p.collection_history(&v.id).map_err(|_| STORAGE)?;
                if versions.first() != Some(v) {
                    return Err(
                        "A newer save is available. Reload the copy before opening history.",
                    );
                }
                self.reset(Mode::History(versions));
                self.choose(0, p, stop)?;
                status = "Select a saved version. Restore appends a new version and retains the current one.".into();
            }
            "export" => {
                if matches!(self.mode, Mode::History(_)) && !self.preview_ready {
                    return Err("Preview a verified version first.");
                }
                let folder = job.path.as_ref().ok_or("Export cancelled.")?;
                let v = match &self.mode {
                    Mode::History(rows) => rows.get(self.option),
                    _ => self.local().head.as_ref(),
                }
                .ok_or(STORAGE)?;
                let registry = FolderRegistry::open(&store.home).map_err(|_| STORAGE)?;
                let file = p.export_osdb(&registry, folder, &v.id, v.version, stop)?;
                status = format!("Exported saved version {} to {file}.", v.version);
            }
            "reload" => {
                let v = self.local().head.as_ref().ok_or(STORAGE)?;
                let history = p.collection_history(&v.id).map_err(|_| STORAGE)?;
                let head = history.first().ok_or(STORAGE)?;
                let copy = p
                    .collection_copy(&v.id, head.version)
                    .map_err(|_| STORAGE)?;
                self.locals[self.active] = Local::saved(copy);
                self.reset(Mode::Edit);
                status = "Reloaded the latest saved copy.".into();
            }
            "save" | "restore" | "create" => {
                if !matches!(
                    (cmd, &self.mode),
                    ("save", Mode::Edit)
                        | ("create", Mode::Game(_) | Mode::Import(_))
                        | ("restore", Mode::History(_))
                ) {
                    return Err("The selection changed. Preview the copy again.");
                }
                if !matches!(self.mode, Mode::Edit) && !self.preview_ready {
                    return Err("Preview a collection first.");
                }
                let d = self.draft();
                let name = d.name.trim();
                if name.is_empty() || name.len() > 256 || name.contains(char::is_control) {
                    return Err("Use a name of 1–256 UTF-8 bytes without control characters.");
                }
                let copy = match &self.mode {
                    Mode::Edit => match &self.local().head {
                        Some(v) => p.save_collection_copy(&v.id, v.version, name, &d.entries),
                        None => p.create_collection_from_hashes(name, &d.entries),
                    },
                    Mode::Import(_) => p.create_collection_from_hashes(name, &d.entries),
                    Mode::Game(games) => {
                        let g = games
                            .get(self.option)
                            .ok_or("Choose a game collection first.")?;
                        p.create_collection_copy(&g.id, &g.revision, name)
                    }
                    Mode::History(rows) => {
                        if !restore_allowed(self.local(), rows, self.option) {
                            return Err("Save or discard edits and preview an earlier version before restoring.");
                        }
                        let v = self.local().head.as_ref().ok_or(STORAGE)?;
                        let old = rows.get(self.option).ok_or(STORAGE)?;
                        let verified = p.collection_copy(&v.id,old.version).map_err(|_| "Backup verification failed. Your copy was preserved.")?;
                        if verified.version != *old || verified.hashes != d.entries || old.name != d.name {
                            return Err("The backup changed. Preview it again.");
                        }
                        if stop.load(Ordering::Relaxed) {return Err("Restore cancelled.");}
                        p.restore_collection_copy(&v.id, v.version, old.version)
                    }
                    _ => return Err("Return to the copy to save."),
                }
                .map_err(|_| match (cmd, &self.local().head) {
                    ("restore", _) => RESTORE_FAILED,
                    ("save", Some(base))
                        if p.collection_history(&base.id).is_ok_and(|versions| {
                            versions.first().is_some_and(|v| v.version > base.version)
                        }) =>
                    {
                        STALE_SAVE
                    }
                    _ => SAVE,
                })?;
                status = format!(
                    "Saved local copy · Version {} · {} entries",
                    copy.version.version, copy.version.count
                );
                if cmd == "create" {
                    self.active = self.locals.len();
                    self.locals.push(Local::saved(copy));
                } else {
                    self.locals[self.active] = Local::saved(copy);
                }
                self.reset(Mode::Edit);
            }
            "catalog" => {
                if !self
                    .rows
                    .iter()
                    .any(|(i, key)| key.is_none() && Some(*i) == self.local().draft.selected)
                {
                    self.locals[self.active].draft.selected = None;
                }
                self.reset(Mode::Catalog(Vec::new(), 0));
                self.scopes.push(Scope {
                    label: "All installations".into(),
                    ..Scope::default()
                });
                for (i, source) in p.sources().map_err(|_| STORAGE)?.iter().enumerate() {
                    self.scopes.push(Scope {
                        label: format!("osu!{} {}", source.kind, i + 1),
                        installation: source.id(),
                        ..Scope::default()
                    });
                }
                for g in p.collections().unwrap_or_default() {
                    self.scopes.push(Scope {
                        label: format!("{} · {}", g.source, g.name),
                        collection: g.id,
                        revision: Some(g.revision),
                        ..Scope::default()
                    });
                }
                self.filter.sort = 2;
                self.catalog(p)?;
            }
            "select" => {
                let (pos, group) = self.rows.get(index).ok_or("Choose an entry.")?;
                if let Some(key) = group {
                    if !self.filter.closed.remove(key) {
                        self.filter.closed.insert(key.clone());
                    }
                } else if matches!(self.mode, Mode::Edit) {
                    self.locals[self.active].draft.selected = Some(*pos);
                } else {
                    self.preview.selected = Some(*pos);
                }
            }
            "order" => {
                self.filter = Filter {
                    ungrouped: true,
                    offset: self.local().draft.selected.unwrap_or_default() / self.editor_size
                        * self.editor_size,
                    ..Filter::default()
                };
            }
            "expand" => {
                self.filter.closed.clear();
            }
            "filter" | "sort" | "direction" | "missing" | "next" | "prev" | "resize" | "jump" => {
                let size = self.size();
                if cmd == "resize" {
                    let value = *SIZES.get(index).ok_or("Unknown page size.")?;
                    match self.mode {
                        Mode::Edit => self.editor_size = value,
                        Mode::Catalog(..) => self.catalog_size = value,
                        _ => return Err("Fixed page size."),
                    }
                }
                if cmd == "jump"
                    && matches!(self.mode, Mode::Catalog(_, total) if index >= total.div_ceil(size))
                {
                    return Err("Page no longer available.");
                }
                let f = &mut self.filter;
                if !matches!(cmd, "next" | "prev") {
                    f.offset = 0;
                }
                match cmd {
                    "filter" => f.search = job.query.trim().to_lowercase(),
                    "sort" => {
                        if matches!(self.mode, Mode::Catalog(..)) {
                            f.sort = index + 1;
                        } else {
                            f.ungrouped = index != 0;
                            f.sort = index.saturating_sub(1);
                            f.closed.clear();
                        }
                    }
                    "direction" => f.reverse = !f.reverse,
                    "missing" => f.missing = !f.missing,
                    "next" => f.offset += size,
                    "jump" => f.offset = index.saturating_mul(size),
                    "prev" => f.offset = f.offset.saturating_sub(size),
                    _ => {}
                }
                if matches!(self.mode, Mode::Catalog(..)) {
                    if self.filter.sort == 0 {
                        self.filter.sort = 2;
                    }
                    if let Err(error) = self.catalog(p) {
                        self.preview.selected = None;
                        self.mode = Mode::Catalog(Vec::new(), 0);
                        self.filter.offset = 0;
                        return Err(error);
                    }
                }
            }
            "up" | "down" | "move" | "remove" | "replace" | "add" | "undo" => {
                if matches!(cmd, "up" | "down" | "move") && !self.filter.ordered() {
                    return Err("Show unfiltered collection order first.");
                }
                let catalog = matches!(self.mode, Mode::Catalog(..));
                if !catalog
                    && matches!(cmd, "up" | "down" | "move" | "remove" | "replace")
                    && !self
                        .rows
                        .iter()
                        .any(|(i, key)| key.is_none() && Some(*i) == self.local().draft.selected)
                {
                    return Err("Select a visible entry first.");
                }
                let input = if let Mode::Catalog(items, _) = &self.mode {
                    let map = self
                        .preview
                        .selected
                        .and_then(|i| items.get(i))
                        .ok_or("Choose a beatmap.")?;
                    if p.collection_maps(std::slice::from_ref(&map.revision), "")
                        .map_err(|_| STORAGE)?
                        .is_empty()
                    {
                        return Err("Beatmap unavailable. Search again.");
                    }
                    &map.revision
                } else {
                    &job.hash
                };
                self.locals[self.active].draft.edit(cmd, input)?;
                if catalog {
                    self.reset(Mode::Edit);
                }
                if matches!(cmd, "up" | "down" | "move") {
                    self.filter.offset = self.local().draft.selected.unwrap_or_default()
                        / self.editor_size
                        * self.editor_size;
                }
                if cmd == "add" {
                    self.filter = Filter {
                        ungrouped: true,
                        ..Filter::default()
                    };
                    self.filter.offset = (self.local().draft.entries.len() - 1) / self.editor_size
                        * self.editor_size;
                }
            }
            _ => return Err("Unknown command."),
        }
        Ok(status)
    }

    fn resolve(&mut self, p: &Profile, stop: &AtomicBool) -> bool {
        if matches!(self.mode, Mode::Catalog(..)) {
            return true;
        }
        let source = match &self.mode {
            Mode::Game(_) | Mode::Import(_) => self.origin.clone(),
            _ => self
                .local()
                .head
                .as_ref()
                .map(|v| v.source.clone())
                .unwrap_or_default(),
        };
        let pending: Vec<_> = self
            .draft()
            .entries
            .iter()
            .filter(|h| !self.known.contains(*h))
            .cloned()
            .collect();
        for batch in pending.chunks(100) {
            if stop.load(Ordering::Relaxed) {
                return false;
            }
            let Ok(maps) = p.collection_maps(batch, &source) else {
                return false;
            };
            for map in maps {
                self.metadata.insert(map.beatmap.revision.clone(), map);
            }
            self.known.extend(batch.iter().cloned());
        }
        true
    }

    fn page(&mut self) -> (Vec<String>, usize, usize) {
        if let Mode::Catalog(items, total) = &self.mode {
            self.rows = (0..items.len()).map(|i| (i, None)).collect();
            return (items.iter().map(label).collect(), *total, 0);
        }
        let f = &self.filter;
        let d = self.draft();
        let mut missing = 0;
        let mut indices = Vec::new();
        for (i, h) in d.entries.iter().enumerate() {
            let map = self.metadata.get(h);
            let absent = map.is_none() && self.known.contains(h);
            if absent {
                missing += 1;
            }
            if f.missing && !absent {
                continue;
            }
            if !f.search.is_empty()
                && !h.contains(&f.search)
                && !map.is_some_and(|m| label(&m.beatmap).to_lowercase().contains(&f.search))
            {
                continue;
            }
            indices.push(i);
        }
        if f.sort != 0 {
            indices.sort_by_cached_key(|&i| {
                self.metadata.get(&d.entries[i]).map(|m| match f.sort {
                    1 => m.beatmap.artist.to_lowercase(),
                    3 => m.beatmap.difficulty.to_lowercase(),
                    _ => m.beatmap.title.to_lowercase(),
                })
            });
        }
        if f.reverse {
            indices.reverse();
        }
        let group = |i: usize| {
            self.metadata
                .get(&d.entries[i])
                .and_then(|m| m.set_key.as_deref())
        };
        let mut sets: HashMap<&str, Vec<usize>> = HashMap::new();
        if !f.ungrouped {
            for &i in &indices {
                if let Some(k) = group(i) {
                    sets.entry(k).or_default().push(i);
                }
            }
            sets.retain(|_, rows| rows.iter().any(|&n| d.entries[n] != d.entries[rows[0]]));
        }
        let mut all = Vec::new();
        for i in indices {
            if let Some(k) = group(i).filter(|k| sets.contains_key(k)) {
                let members = &sets[k];
                if members[0] != i {
                    continue;
                }
                all.push((i, Some(k.to_owned())));
                if !f.closed.contains(k) {
                    all.extend(members.iter().map(|&n| (n, None)));
                }
            } else {
                all.push((i, None));
            }
        }
        let total = all.len();
        let size = self.size();
        let offset = f.offset.min(total.saturating_sub(1) / size * size);
        let rows: Vec<_> = all.into_iter().skip(offset).take(size).collect();
        let names = rows
            .iter()
            .map(|(i, key)| {
                let hash = &d.entries[*i];
                if let Some(k) = key {
                    let arrow = if f.closed.contains(k) { "▸" } else { "▾" };
                    let count = sets[k.as_str()]
                        .iter()
                        .map(|&j| &d.entries[j])
                        .collect::<HashSet<_>>()
                        .len();
                    format!(
                        "{arrow}  {count} difficulties · {}",
                        self.metadata[hash].beatmap.title
                    )
                } else {
                    let title = self
                        .metadata
                        .get(hash)
                        .map(|m| label(&m.beatmap))
                        .unwrap_or_else(|| {
                            if self.known.contains(hash) {
                                format!("Missing · {hash}")
                            } else {
                                hash.clone()
                            }
                        });
                    format!("#{}    {title}", i + 1)
                }
            })
            .collect();
        self.filter.offset = offset;
        self.rows = rows;
        (names, total, missing)
    }

    fn render(
        &mut self,
        mut status: String,
        clear: bool,
        resolved: bool,
        refresh: bool,
    ) -> impl FnOnce(Toolbox) + Send + 'static + use<> {
        let (rows, total, missing) = self.page();
        let selected_map = self.selected_map().filter(|_| resolved);
        let preview_revision = selected_map
            .map(|map| map.revision.clone())
            .unwrap_or_default();
        let audio_revision = selected_map
            .filter(|map| map.has_audio)
            .map(|map| map.revision.clone())
            .unwrap_or_default();
        let d = self.draft();
        let l = self.local();
        let dirty = self.locals.iter().any(Local::dirty);
        let saved = l.head.is_some();
        let edited = l.draft.edits() > 0;
        let undo = l.draft.can_undo();
        let baseline = l.head.as_ref().map(|v| v.name.clone()).unwrap_or_default();
        let name = d.name.clone();
        let mut option = self.option;
        let mut candidate = String::new();
        let mut restore = false;
        let ready = self.preview_ready;
        let mut change = match &l.head {
            Some(v) => format!(
                "Saved v{} · {} entries · {} edits",
                v.version,
                v.count,
                l.draft.edits()
            ),
            None => format!("New local copy · {} edits", l.draft.edits()),
        };
        let (mode, options): (&str, Vec<String>) = match &self.mode {
            Mode::Edit => {
                option = self.active;
                let drafts = self.locals.iter().enumerate().map(|(i, l)| {
                    let title = if l.draft.name.is_empty() {
                        format!("Untitled {}", i + 1)
                    } else {
                        l.draft.name.clone()
                    };
                    format!(
                        "{}{}{}",
                        title,
                        l.head
                            .as_ref()
                            .map(|v| format!(" · v{}", v.version))
                            .unwrap_or_default(),
                        if l.dirty() { " *" } else { "" }
                    )
                });
                (
                    "edit",
                    drafts
                        .chain(
                            self.other
                                .iter()
                                .map(|v| format!("{} · v{}", v.name, v.version)),
                        )
                        .collect(),
                )
            }
            Mode::Game(items) => {
                change = "Read-only game collection".into();
                (
                    "game",
                    items
                        .iter()
                        .map(|g| format!("{} · {}", g.source, g.name))
                        .collect(),
                )
            }
            Mode::Import(items) => {
                change = "Portable backup · New history".into();
                (
                    "import",
                    items
                        .iter()
                        .enumerate()
                        .map(|(i, g)| format!("#{} · {}", i + 1, g.name))
                        .collect(),
                )
            }
            Mode::History(items) => {
                if !ready {
                    change = "This version could not be verified. Choose another backup.".into();
                } else if let Some(v) = items.get(option) {
                    restore = restore_allowed(l, items, option);
                    change = format!("Version {} · {} entries\n{}", v.version, v.count, stamp(v));
                    if l.dirty() {
                        change.push_str("\nSave or discard this draft before restoring.");
                    } else if option == 0 {
                        change.push_str("\nCurrent save");
                    } else {
                        let changed = d
                            .entries
                            .iter()
                            .zip(&l.draft.entries)
                            .filter(|(a, b)| a != b)
                            .count()
                            + d.entries.len().abs_diff(l.draft.entries.len());
                        change.push_str(&format!("\n{changed} changed positions"));
                    }
                }
                (
                    "history",
                    items
                        .iter()
                        .map(|v| {
                            format!(
                                "v{} · {} · {} entries · {}",
                                v.version,
                                stamp(v),
                                v.count,
                                v.name
                            )
                        })
                        .collect(),
                )
            }
            Mode::Catalog(items, _) => {
                candidate = d
                    .selected
                    .and_then(|i| items.get(i))
                    .map(|m| m.revision.clone())
                    .unwrap_or_default();
                (
                    "catalog",
                    self.scopes.iter().map(|s| s.label.clone()).collect(),
                )
            }
        };
        let target = if mode == "catalog" { &l.draft } else { d };
        let selection = target
            .selected
            .and_then(|i| target.entries.get(i).map(|h| format!("#{} · {h}", i + 1)))
            .unwrap_or_default();
        let selected = self
            .rows
            .iter()
            .position(|(i, k)| k.is_none() && Some(*i) == d.selected)
            .map_or(-1, |i| i as i32);
        let f = &self.filter;
        let (sort, reverse, grouped, only, query) =
            (f.sort, f.reverse, !f.ungrouped, f.missing, f.search.clone());
        let can_move = f.ordered() && selected >= 0;
        let selection = if mode == "edit" && selected < 0 {
            String::new()
        } else {
            selection
        };
        let other_dirty = self
            .locals
            .iter()
            .enumerate()
            .any(|(i, local)| i != self.active && local.dirty());
        let sort_index = if mode == "catalog" {
            sort.saturating_sub(1)
        } else if grouped {
            0
        } else {
            sort + 1
        };
        let position = if selected >= 0 {
            d.selected.map_or(0, |i| i + 1)
        } else {
            0
        };
        let count = d.entries.len();
        let collapsed = !f.closed.is_empty();
        let origin = l
            .head
            .as_ref()
            .filter(|v| !v.origin.is_empty())
            .map(|v| format!("From {} · ", v.origin))
            .unwrap_or_default();
        let backup = l
            .head
            .as_ref()
            .map(|v| format!("Saved {} · Version {}", stamp(v), v.version))
            .unwrap_or_default();
        let saved_count = l.head.as_ref().map_or(0, |v| v.count);
        let changes = l.draft.recent_changes();
        let mut positions = Vec::new();
        let mut details = Vec::new();
        let mut titles = Vec::new();
        let mut revisions = Vec::with_capacity(rows.len());
        for (row, (i, key)) in rows.iter().zip(&self.rows) {
            if key.is_some() {
                revisions.push(String::new());
                positions.push(String::new());
                titles.push(row.clone());
                details.push(String::new());
                continue;
            }
            let map = match &self.mode {
                Mode::Catalog(items, _) => items.get(*i),
                _ => self.metadata.get(&d.entries[*i]).map(|m| &m.beatmap),
            };
            revisions.push(
                map.filter(|m| m.has_background)
                    .map(|m| m.revision.clone())
                    .unwrap_or_default(),
            );
            positions.push((*i + 1 + if mode == "catalog" { f.offset } else { 0 }).to_string());
            if let Some(map) = map {
                titles.push(map.title.clone());
                details.push(format!(
                    "{} · {} · {}",
                    map.artist, map.difficulty, map.mapper
                ));
            } else {
                let hash = &d.entries[*i];
                titles.push(
                    if self.known.contains(hash) {
                        "Missing difficulty · Kept"
                    } else {
                        "Unresolved difficulty"
                    }
                    .to_string(),
                );
                details.push(format!("MD5 {hash}"));
            }
            if mode == "history"
                && !l.dirty()
                && l.draft.entries.get(*i) != d.entries.get(*i)
                && let Some(title) = titles.last_mut()
            {
                title.push_str(" · Changed position");
            }
        }
        let prev = f.offset > 0;
        let size = self.size();
        let page = f.offset / size;
        let next = f.offset + size < total;
        let mut summary = if mode == "catalog" {
            format!("{total} installed difficulties")
        } else {
            format!(
                "{} entries · {} missing",
                d.entries.len(),
                if resolved {
                    missing.to_string()
                } else {
                    "unknown".into()
                }
            )
        };
        if prev || next {
            summary.push_str(&format!(" · Page {} of {}", page + 1, total.div_ceil(size)));
        }
        if !resolved {
            status.push_str(" Map details unavailable. Hashes are preserved.");
        }
        move |ui| {
            let s = ui.global::<State>();
            s.set_mode(mode.into());
            s.set_options(model(options));
            s.set_option(option as i32);
            s.invoke_artwork(model(revisions), refresh);
            s.set_positions(model(positions));
            s.set_titles(model(titles));
            s.set_details(model(details));
            s.set_rows(model(rows));
            s.set_other_dirty(other_dirty);
            s.set_count(count as i32);
            s.set_position(position as i32);
            s.set_destination("".into());
            s.set_collapsed(collapsed);
            s.set_origin(origin.into());
            s.set_backup(backup.into());
            s.set_saved_count(saved_count as i32);
            s.set_changes(model(changes));
            s.set_missing_count(if resolved { missing as i32 } else { -1 });
            s.set_selected(selected);
            s.set_audio_revision(audio_revision.into());
            s.set_preview_revision(preview_revision.into());
            s.set_change(change.into());
            s.set_name(name.into());
            s.set_baseline(baseline.into());
            s.set_summary(summary.into());
            s.set_selection(selection.into());
            s.set_candidate(candidate.into());
            s.set_status(status.into());
            s.set_dirty(dirty);
            s.set_edited(edited);
            s.set_saved(saved);
            s.set_restorable(restore && ready);
            s.set_ready(ready);
            s.set_has_undo(undo);
            s.set_can_move(can_move);
            s.set_total(total as i32);
            s.set_page_index(page as i32);
            s.set_page_size(size as i32);
            s.set_previous(prev);
            s.set_next(next);
            s.set_sorting(sort_index as i32);
            s.set_descending(reverse);
            s.set_grouped(grouped);
            s.set_missing(only);
            s.set_query(query.into());
            if clear {
                s.set_hash("".into());
            }
            let _ = s.invoke_name_edit(false);
            s.set_busy(false);
        }
    }
}

fn label(m: &Beatmap) -> String {
    format!("{} — {} [{}]", m.artist, m.title, m.difficulty)
}
fn model(items: Vec<String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        items
            .into_iter()
            .map(SharedString::from)
            .collect::<Vec<_>>(),
    ))
}

struct ListPosition {
    option: usize,
    size: usize,
    sort: usize,
    reverse: bool,
    missing: bool,
}

struct Job {
    song: Option<Arc<crate::music::SongRequest>>,
    position: Option<ListPosition>,
    command: String,
    index: usize,
    name: String,
    hash: String,
    query: String,
    path: Option<PathBuf>,
    stop: Arc<AtomicBool>,
    refresh: Arc<BeatmapRefresh>,
}

pub(crate) fn finish_preview(
    ui: &Toolbox,
    revision: &str,
    position: usize,
    cancelled: bool,
    preview: Result<crate::viewer::Preview>,
) {
    let s = ui.global::<State>();
    s.set_previewing(false);
    s.set_busy(false);
    if ui.get_route() != "collection-manager"
        || ui.get_settings_open()
        || s.get_selected() < 0
        || s.get_position() as usize != position
        || s.get_preview_revision() != revision
    {
        s.set_status("Preview cancelled.".into());
        return;
    }
    s.set_resume_preview(true);
    let result = if cancelled {
        Err("Preview cancelled.")
    } else {
        preview.and_then(|preview| preview.open(ui))
    };
    if let Err(message) = result {
        s.set_status(message.into());
        ui.invoke_focus_page();
    } else {
        s.set_status(Default::default());
    }
}

fn worker(rx: mpsc::Receiver<Job>, ui: slint::Weak<Toolbox>) {
    let mut session = Session::new();
    let mut store = None::<Store>;
    let mut lease = None;
    while let Ok(job) = rx.recv() {
        if lease.is_none() {
            lease = toolbox_storage::work().ok();
        }
        if job.command == "preview" {
            let result = match (lease.as_ref(), session.selected_map()) {
                (Some(_), Some(map))
                    if map.revision == job.hash && !job.stop.load(Ordering::Relaxed) =>
                {
                    crate::viewer::Preview::prepare(&map.revision)
                }
                _ => Err("Select an installed difficulty and retry."),
            };
            if !session.locals.iter().any(Local::dirty) {
                lease = None;
            }
            if ui
                .upgrade_in_event_loop(move |ui| {
                    finish_preview(
                        &ui,
                        &job.hash,
                        job.index,
                        job.stop.load(Ordering::Relaxed),
                        result,
                    )
                })
                .is_err()
            {
                break;
            }
            continue;
        }
        if let Some(song) = job.song {
            let result = match (lease.as_ref(), store.as_ref(), session.selected_map()) {
                (Some(_), Some(store), Some(map))
                    if map.has_audio && map.revision == song.revision =>
                {
                    crate::music::read_song(&store.profile, map)
                }
                _ => Err("Select an installed difficulty and retry."),
            };
            if !session.locals.iter().any(Local::dirty) {
                lease = None;
            }
            if ui
                .upgrade_in_event_loop(move |ui| crate::music::finish_song(&ui, &song, result))
                .is_err()
            {
                break;
            }
            continue;
        }
        if matches!(session.mode, Mode::Edit) {
            session.locals[session.active].draft.name = job.name.clone();
        } else {
            session.preview.name = job.name.clone();
        }
        let outcome = if lease.is_some() {
            if store.is_none() || job.command == "refresh" {
                store = Store::open().ok();
            }
            store
                .as_ref()
                .ok_or(STORAGE)
                .and_then(|db| session.run(&job, db))
        } else {
            Err("An update is being installed.")
        };
        let clear = outcome.is_ok()
            && matches!(
                job.command.as_str(),
                "add" | "replace" | "choose" | "new" | "create" | "close" | "reload"
            );
        let outcome = outcome.and_then(|status| {
            if let Some(pos) = &job.position {
                if matches!(session.mode, Mode::Catalog(..)) && pos.option < session.scopes.len() {
                    session.option = pos.option;
                }
                if SIZES.contains(&pos.size) {
                    match session.mode {
                        Mode::Edit => session.editor_size = pos.size,
                        Mode::Catalog(..) => session.catalog_size = pos.size,
                        _ => {}
                    }
                }
                let size = session.size();
                let catalog = matches!(session.mode, Mode::Catalog(..));
                let f = &mut session.filter;
                f.search = job.query.trim().to_lowercase();
                f.reverse = pos.reverse;
                f.missing = pos.missing;
                f.ungrouped = pos.sort != 0;
                f.sort = if catalog {
                    pos.sort + 1
                } else {
                    pos.sort.saturating_sub(1)
                };
                f.offset = job.index.saturating_mul(size);
                if catalog {
                    session.catalog(&store.as_ref().ok_or(STORAGE)?.profile)?;
                }
            }
            Ok(status)
        });
        let status = outcome.unwrap_or_else(String::from);
        let resolved = store
            .as_ref()
            .is_some_and(|db| session.resolve(&db.profile, &job.stop));
        if !session.locals.iter().any(Local::dirty) {
            lease = None;
        }
        if ui
            .upgrade_in_event_loop(session.render(
                status,
                clear,
                resolved,
                job.command == "refresh" || job.command == "catalog",
            ))
            .is_err()
        {
            break;
        }
    }
}

fn confirm(title: &str, detail: &str) -> bool {
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(detail)
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes
}

pub(crate) fn connect(ui: &Toolbox) {
    ui.global::<State>().on_artwork(crate::artwork::loader(
        ui,
        (160, 112),
        |ui| ui.global::<State>().get_covers(),
        |ui, model| ui.global::<State>().set_covers(model),
    ));
    let (tx, rx) = mpsc::sync_channel(1);
    let weak = ui.as_weak();
    std::thread::spawn(move || worker(rx, weak));
    let weak = ui.as_weak();
    let s = ui.global::<State>();
    let stop = Arc::new(AtomicBool::new(false));
    let refresh = std::rc::Rc::new(std::cell::RefCell::new(Arc::new(BeatmapRefresh::default())));
    let cancel = stop.clone();
    let current = refresh.clone();
    let rename_lease = std::cell::RefCell::new(None);
    s.on_name_edit(move |renamed| {
        let mut lease = rename_lease.borrow_mut();
        if !renamed {
            *lease = None;
            return true;
        }
        if lease.is_none() {
            *lease = toolbox_storage::work().ok();
        }
        lease.is_some()
    });
    s.on_cancel(move || {
        cancel.store(true, Ordering::Relaxed);
        current.borrow().cancel();
    });
    s.on_run(move |cmd, index| {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let s = ui.global::<State>();
        if s.get_busy() || index < 0 {
            return;
        }
        let path = match cmd.as_str() {
            "preview" => {
                if s.get_preview_revision().is_empty() || s.get_selected() < 0 { return; }
                if let Err(message) = crate::viewer::Preview::confirm(&ui) {
                    s.set_status(message.into());
                    return;
                }
                None
            }
            "restore" => {
                if !s.get_restorable() || !s.get_ready() { return; }
                let detail = format!(
                    "{}\n{}\n{}\nThis will append a new version and keep the current save.",
                    s.get_name(), s.get_change(), s.get_backup()
                );
                if !confirm("Restore local copy?", &detail) { return; }
                None
            }
            "replace" => {
                let hash = if s.get_mode().as_str() == "edit" { s.get_hash() } else { s.get_candidate() };
                let detail = format!("{}\nReplace this occurrence with\n{}?", s.get_selection(), hash);
                if !confirm("Replace entry?", &detail) { return; }
                None
            }
            "import" => rfd::FileDialog::new()
                .add_filter("CollectionManager v8", &["osdb"])
                .pick_file(),
            "export" => {
                let name = if s.get_mode().as_str() == "edit" { s.get_baseline() } else { s.get_name() };
                let detail = format!(
                    "{}\n{}\nDraft changes will be excluded. Choose a folder outside the game installation.",
                    name, s.get_change()
                );
                if !confirm("Export saved version?", &detail) { return; }
                rfd::FileDialog::new().set_title("Export saved version outside osu!").pick_folder()
            }
            "close" => {
                if !confirm(
                    "Close this draft?",
                    "Discard unsaved edits to this draft? Saved versions will remain available."
                ) { return; }
                None
            }
            "reload" => {
                if !confirm(
                    "Reload saved copy?",
                    "Discard edits to this copy and load the latest saved version?"
                ) { return; }
                None
            }
            _ => None,
        };
        if matches!(cmd.as_str(), "import" | "export") && path.is_none() {
            return;
        }
        stop.store(false, Ordering::Relaxed);
        let task = Arc::new(BeatmapRefresh::default());
        *refresh.borrow_mut() = task.clone();
        let song = if cmd == "audio" {
            let revision = s.get_audio_revision().to_string();
            let position = s.get_position();
            let Some(song) = crate::music::request_song(&ui, s.get_audio_revision().as_str(), move |ui| {
                let current = ui.global::<State>();
                ui.get_route() == "collection-manager" && !ui.get_settings_open()
                    && !current.get_busy() && current.get_selected() >= 0
                    && current.get_position() == position && current.get_audio_revision() == revision.as_str()
            }, |ui, message, missing| {
                let state = ui.global::<State>();
                state.set_status(message.into());
                if missing { state.set_audio_revision(Default::default()); }
            }) else { return };
            s.set_status(Default::default());
            Some(song)
        } else { None };
        let job = Job {
            song: song.clone(),
            position: cmd.starts_with("navigate-").then(||ListPosition{
                option:s.get_option().max(0) as usize,
                size:s.get_page_size() as usize,
                sort:s.get_sorting().max(0) as usize,
                reverse:s.get_descending(),
                missing:s.get_missing(),
            }),
            command: cmd.to_string(),
            index: if cmd == "preview" { s.get_position() as usize } else { index as usize },
            name: s.get_name().to_string(),
            hash: match cmd.as_str() {
                "move" => s.get_destination(),
                "preview" => s.get_preview_revision(),
                _ => s.get_hash(),
            }.to_string(),
            query: s.get_query().to_string(),
            path,
            stop: stop.clone(),
            refresh: task,
        };
        if tx.try_send(job).is_ok() {
            if song.is_none() {
                s.set_busy(true);
                s.set_previewing(cmd == "preview");
                s.set_status(if cmd == "preview" { "Opening map preview…" } else { "Working…" }.into());
            }
        } else if let Some(song) = song {
            crate::music::finish_song(&ui, &song, Err("Audio unavailable. Retry."));
        } else {
            s.set_status("Collection worker unavailable. Reopen the app.".into());
        }
    });
}
#[cfg(test)]
mod history_tests {
    use super::*;

    #[test]
    fn preview_uses_visible_occurrence_or_catalog_candidate_even_without_media() {
        let map = |id: &str, has_audio| Beatmap {
            revision: id.into(),
            mode: Some(0),
            title: "Same".into(),
            title_reading: None,
            title_romanized: None,
            artist: "Artist".into(),
            difficulty: "Normal".into(),
            mapper: "Creator".into(),
            installations: vec![],
            has_audio,
            has_background: false,
        };
        let mut session = Session::new();
        session.locals[0].draft = Draft::new("Unsaved".into(), vec!["A".into(), "A".into()]);
        session.metadata.insert(
            "A".into(),
            score_engine::collection_copies::Map {
                beatmap: map("A", true),
                set_key: None,
            },
        );
        session.rows = vec![(0, Some("group".into())), (0, None), (1, None)];
        for index in [0, 1] {
            session.locals[0].draft.selected = Some(index);
            assert_eq!(
                session.selected_map().map(|m| m.revision.as_str()),
                Some("A")
            );
        }
        session.rows.truncate(1);
        assert!(session.selected_map().is_none());
        session.mode = Mode::Catalog(vec![map("B", true), map("C", false)], 2);
        session.rows = vec![(0, None), (1, None)];
        session.preview.selected = Some(0);
        assert_eq!(
            session.selected_map().map(|m| m.revision.as_str()),
            Some("B")
        );
        session.preview.selected = Some(1);
        let silent = session.selected_map().expect("silent preview");
        assert_eq!(silent.revision, "C");
        assert!(!silent.has_audio);
        assert_eq!(session.local().draft.selected, Some(1));
        assert_eq!(session.local().draft.entries, ["A", "A"]);
    }

    #[test]
    fn stale_save_preserves_draft_and_winner_until_explicit_reload()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let home = root.path().join("shared");
        let open = || -> std::result::Result<Store, Box<dyn std::error::Error>> {
            let scratch = tempfile::tempdir_in(root.path())?;
            Ok(Store {
                profile: Profile::open_shared(scratch.path(), &home)?,
                home: home.clone(),
                _scratch: scratch,
            })
        };
        let store = open()?;
        let peer_store = open()?;
        let original = store
            .profile
            .create_collection_from_hashes("Base", &["aa".repeat(16)])?;
        let id = &original.version.id;
        let mut first = Session::new();
        let mut second = Session::new();
        first.locals[0] = Local::saved(peer_store.profile.collection_copy(id, 1)?);
        second.locals[0] = Local::saved(store.profile.collection_copy(id, 1)?);
        let job = |command: &str| Job {
            song: None,
            position: None,
            command: command.into(),
            index: 0,
            name: String::new(),
            hash: String::new(),
            query: String::new(),
            path: None,
            stop: Arc::default(),
            refresh: Arc::default(),
        };
        let winner = "bb".repeat(16);
        let pending = "cc".repeat(16);
        first.locals[0].draft.name = "Winner".into();
        first.locals[0].draft.edit("add", &winner)?;
        second.locals[0].draft.name = "Pending".into();
        second.locals[0].draft.edit("add", &pending)?;
        first.run(&job("save"), &peer_store)?;

        assert_eq!(second.run(&job("save"), &store), Err(STALE_SAVE));
        assert_eq!(second.local().head.as_ref(), Some(&original.version));
        assert!(second.local().dirty());
        assert_eq!(second.draft().name, "Pending");
        assert_eq!(second.draft().entries, ["aa".repeat(16), pending]);
        assert_eq!(second.draft().selected, Some(1));
        assert!(second.draft().can_undo());
        second.run(&job("undo"), &store)?;
        assert_eq!(second.draft().entries, original.hashes);
        assert_eq!(second.run(&job("save"), &store), Err(STALE_SAVE));
        let saved = store.profile.collection_copy(id, 2)?;
        assert_eq!(saved.version.name, "Winner");
        assert_eq!(saved.hashes, ["aa".repeat(16), winner]);
        assert_eq!(store.profile.collection_history(id)?.len(), 2);
        assert_eq!(store.profile.collection_copy(id, 1)?, original);

        second.run(&job("reload"), &store)?;
        assert_eq!(second.local().head.as_ref(), Some(&saved.version));
        assert_eq!(second.draft().entries, saved.hashes);
        assert!(!second.local().dirty());
        assert!(!second.draft().can_undo());
        second.locals[0].draft.name = "Recovered".into();
        second.run(&job("save"), &store)?;
        let recovered = peer_store.profile.collection_copy(id, 3)?;
        assert_eq!(recovered.version.name, "Recovered");
        assert_eq!(recovered.hashes, saved.hashes);
        assert!(!second.local().dirty());
        Ok(())
    }

    fn version(number: u32) -> Version {
        Version {
            id: "a".repeat(32),
            version: number,
            name: "Practice".into(),
            count: 0,
            saved_at: 1_735_689_600_000,
            source: String::new(),
            origin: String::new(),
            collection: String::new(),
            revision: String::new(),
        }
    }

    #[test]
    fn restore_requires_clean_current_head_and_older_matching_copy() {
        let mut versions = [version(2), version(1)];
        let mut local = Local::saved(Copy {
            version: versions[0].clone(),
            hashes: vec![],
        });
        assert!(restore_allowed(&local, &versions, 1));
        assert!(!restore_allowed(&local, &versions, 0));
        assert!(!restore_allowed(&local, &versions, 2));
        local.draft.name = "Renamed".into();
        assert!(!restore_allowed(&local, &versions, 1));
        local.draft.name = "Practice".into();
        versions[0] = version(3);
        assert!(!restore_allowed(&local, &versions, 1));
        versions[0] = version(2);
        versions[1].id = "b".repeat(32);
        assert!(!restore_allowed(&local, &versions, 1));
    }

    #[test]
    fn timestamp_is_readable_and_handles_out_of_range_dates() {
        let mut saved = version(1);
        assert!(stamp(&saved).contains(':'));
        saved.saved_at = i64::MAX;
        assert_eq!(stamp(&saved), "Date unavailable");
    }
}
