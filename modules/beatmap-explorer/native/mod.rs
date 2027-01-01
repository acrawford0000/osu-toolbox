//! Offline explorer. Uses the shared Toolbox catalog with a private scratch database.
mod atlas;

use crate::{BeatmapExplorerState as State, Toolbox};
use atlas::Atlas;
use score_engine::{
    BeatmapRefresh, Installation, Profile,
    catalog::{AtlasFilter, Beatmap},
};
use slint::{
    ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel,
};
use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, mpsc},
};

const SIZES: [usize; 5] = [10, 20, 30, 40, 50];
type Result<T> = std::result::Result<T, &'static str>;
const EXPIRED: &str = "Catalog unavailable. Reconnect the folder and refresh.";

struct Request {
    op: String,
    inspecting: bool,
    selection: i32,
    page_size: usize,
    audio_revision: String,
    copy_name: String,
    destination: usize,
    index: i32,
    x: f32,
    y: f32,
    folder: Option<PathBuf>,
    job: Arc<BeatmapRefresh>,
    search: String,
    mode: usize,
    source: usize,
    collection: usize,
    tag: usize,
    estimates: bool,
}

#[derive(Default)]
struct View {
    status: String,
    summary: String,
    sources: Vec<String>,
    collections: Vec<String>,
    tags: Vec<String>,
    rows: Vec<String>,
    siblings: Vec<String>,
    title: String,
    details: String,
    audio_revision: String,
    selected: i32,
    page: usize,
    size: usize,
    total: usize,
    previous: bool,
    next: bool,
    revision: String,
    pixels: Option<Vec<u8>>,
    regions: Vec<(String, f32, f32, i32)>,
    copies: Vec<String>,
    collection: usize,
    source: usize,
    tag: usize,
    artist: String,
    mode: String,
    origin: String,
    installed: String,
    difficulties: i32,
    saved: bool,
    x: f32,
    y: f32,
    reset: bool,
}

fn model(items: Vec<String>) -> ModelRc<SharedString> {
    Rc::new(VecModel::from(
        items
            .into_iter()
            .map(SharedString::from)
            .collect::<Vec<_>>(),
    ))
    .into()
}

impl View {
    fn show(self, s: &State<'_>) {
        s.set_summary(self.summary.into());
        s.set_status(self.status.into());
        if self.reset {
            s.set_sources(model(self.sources));
            s.set_collections(model(self.collections));
            s.set_tags(model(self.tags));
            s.set_source(self.source as i32);
            s.set_collection(self.collection as i32);
            s.set_copies(model(self.copies));
            s.set_destination(0);
            if self.saved {
                s.set_copy_name("".into());
            }
            s.set_tag(self.tag as i32);
        }
        s.set_rows(model(self.rows));
        s.set_siblings(model(self.siblings));
        s.set_title(self.title.into());
        s.set_details(self.details.into());
        s.set_audio_revision(self.audio_revision.into());
        s.invoke_artwork(model(vec![self.revision]), self.reset);
        s.set_selected(self.selected);
        s.set_total(self.total as i32);
        s.set_page_index(self.page as i32);
        s.set_page_size(self.size as i32);
        s.set_previous(self.previous);
        s.set_next(self.next);
        s.set_target_x(self.x);
        s.set_target_y(self.y);
        s.set_artist(self.artist.into());
        s.set_ruleset(self.mode.into());
        s.set_origin(self.origin.into());
        s.set_installed(self.installed.into());
        s.set_difficulties(self.difficulties);
        if let Some(pixels) = self.pixels {
            s.set_atlas(Image::from_rgba8_premultiplied(SharedPixelBuffer::<
                Rgba8Pixel,
            >::clone_from_slice(
                &pixels, 1440, 800
            )));
            s.set_region_x(ModelRc::new(VecModel::from(
                self.regions.iter().map(|r| r.1).collect::<Vec<_>>(),
            )));
            s.set_region_y(ModelRc::new(VecModel::from(
                self.regions.iter().map(|r| r.2).collect::<Vec<_>>(),
            )));
            s.set_landmarks(model(
                self.regions
                    .iter()
                    .take(12)
                    .map(|r| r.0.rsplit(" / ").next().unwrap_or_default().to_owned())
                    .collect(),
            ));
            s.set_regions(model(
                self.regions
                    .into_iter()
                    .map(|r| format!("{} ({})", r.0, r.3))
                    .collect(),
            ));
        }
    }
}

struct Library {
    profile: Profile,
    audio: Option<tempfile::TempPath>,
    temp: tempfile::TempDir,
    atlas: Atlas,
    matches: Vec<usize>,
    siblings: Vec<String>,
    selected: Option<usize>,
    offset: usize,
    size: usize,
    estimates: bool,
    sources: Vec<String>,
    collections: Vec<String>,
    tags: Vec<String>,
    source_names: Vec<String>,
    warning: String,
    copies: Vec<(String, u32)>,
    rendered: bool,
    published_copy: bool,
    synced: bool,
}

impl Library {
    fn open() -> Result<Self> {
        let temp = tempfile::tempdir().map_err(|_| "Cannot create a temporary catalog.")?;
        #[cfg(not(test))]
        let home = toolbox_storage::shared_home(&crate::data_root().ok_or(EXPIRED)?);
        #[cfg(test)]
        let home = temp.path().join("shared");
        let profile = Profile::open_shared(&temp.path().join("private"), &home)
            .map_err(|_| "Cannot open the shared catalog.")?;
        Ok(Self {
            profile,
            audio: None,
            temp,
            atlas: Atlas::default(),
            matches: vec![],
            siblings: vec![],
            selected: None,
            offset: 0,
            size: SIZES[1],
            estimates: true,
            sources: vec![],
            collections: vec![],
            tags: vec![],
            warning: String::new(),
            source_names: vec![],
            copies: vec![],
            rendered: false,
            published_copy: false,
            synced: true,
        })
    }

    fn prepare_audio(&mut self, revision: &str) -> Result<PathBuf> {
        use std::io::Write;
        const MISSING: &str = "Audio unavailable. Reconnect the folder and refresh.";
        let point = self
            .selected
            .and_then(|i| self.atlas.points.get(i))
            .ok_or(EXPIRED)?;
        if !self.synced || point.id != revision {
            return Err(EXPIRED);
        }
        let rows = self
            .profile
            .beatmap_rows(&self.atlas.token, std::slice::from_ref(&point.id))
            .map_err(|_| EXPIRED)?;
        let row = rows
            .first()
            .filter(|row| row.has_audio && row.revision == revision)
            .ok_or(MISSING)?;
        self.profile
            .beatmap_bytes(revision)
            .ok()
            .flatten()
            .ok_or(EXPIRED)?;
        let bytes = self
            .profile
            .song_bytes(revision)
            .ok()
            .flatten()
            .ok_or(MISSING)?;
        // Keep one bounded scratch file alive for the shared asynchronous decoder.
        // A unique stem distinguishes even different revisions with identical titles.
        let title: String = row
            .title
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == ' ')
            .take(32)
            .collect();
        let mut file = tempfile::Builder::new()
            .prefix(&format!("Song {title} - "))
            .rand_bytes(10)
            .tempfile_in(self.temp.path())
            .map_err(|_| MISSING)?;
        file.write_all(&bytes).map_err(|_| MISSING)?;
        let path = file.path().to_owned();
        self.audio = Some(file.into_temp_path());
        Ok(path)
    }

    fn update(&mut self, r: &Request) -> Result<View> {
        if !self.synced
            && !matches!(
                r.op.as_str(),
                "open" | "add" | "refresh" | "copies" | "filter"
            )
        {
            return Err("Reload copies or refresh the library before continuing.");
        }
        self.published_copy = false;
        let paging = (self.offset, self.size);
        let result = self.apply(r);
        if result.is_err() && matches!(r.op.as_str(), "page" | "resize") {
            (self.offset, self.size) = paging;
        }
        self.synced = result.is_ok();
        if result.is_err() && self.published_copy {
            return Err("Copy saved. Reload copies to see the new version.");
        }
        result
    }

    fn apply(&mut self, r: &Request) -> Result<View> {
        if r.search.len() > 1024 || r.search.split_whitespace().count() > 31 {
            return Err("Shorten the search to at most 31 words and 1024 bytes.");
        }
        let mut view = View {
            selected: -1,
            x: 0.5,
            y: 0.5,
            ..View::default()
        };
        let previous_id = self
            .selected
            .and_then(|i| self.atlas.points.get(i))
            .map(|p| p.id.clone());
        if let Some(path) = &r.folder {
            let installation = match r.index {
                0 => Installation::Stable(path, Some(path)),
                1 => Installation::Stable(path, None),
                _ => Installation::Lazer(path),
            };
            self.profile.link_if_absent(installation).map_err(
                |_| "Cannot use that folder. Check the source type and read permissions.",
            )?;
        }
        let previous_pin = self.collections.get(r.collection).cloned();
        if matches!(r.op.as_str(), "create" | "append" | "empty") {
            let mut hashes = Vec::new();
            if r.op != "empty" {
                let p = self
                    .selected
                    .and_then(|i| self.atlas.points.get(i))
                    .ok_or("Select a difficulty first.")?;
                hashes.push(p.id.clone());
            }
            let copy = if r.op == "append" {
                let (id, version) = r
                    .destination
                    .checked_sub(1)
                    .and_then(|n| self.copies.get(n))
                    .ok_or("Choose a destination copy.")?;
                let mut draft = self
                    .profile
                    .collection_copy(id, *version)
                    .map_err(|_| "Reload copies and choose the destination again.")?;
                draft.hashes.extend(hashes);
                self.profile
                    .save_collection_copy(id, *version, &draft.version.name, &draft.hashes)
                    .map_err(|_| "Save failed. Reload copies and confirm the destination again.")?
            } else {
                self.profile
                    .create_collection_from_hashes(r.copy_name.trim(), &hashes)
                    .map_err(|_| "Could not create the copy. Check its name and storage.")?
            };
            view.status = format!(
                "Saved {} · v{} ({} entries).",
                copy.version.name, copy.version.version, copy.version.count
            );
            self.published_copy = true;
            view.saved = true;
        }
        if matches!(
            r.op.as_str(),
            "refresh" | "add" | "analyze" | "open" | "copies"
        ) || !self.synced
            || view.saved
        {
            if r.op == "analyze" {
                let cancelled = self
                    .profile
                    .analyze_beatmaps(|_, _| r.job.is_cancelled())
                    .map_err(|_| "Analysis unavailable. Check the folders and refresh.")?;
                view.status = if cancelled {
                    "Analysis stopped. Completed batches were saved."
                } else {
                    "Analysis finished."
                }
                .into();
            } else if matches!(r.op.as_str(), "refresh" | "add") {
                let report = self.profile.refresh_beatmaps_with(&r.job).map_err(|_| {
                    if r.job.is_cancelled() {
                        "Refresh cancelled before publication."
                    } else {
                        EXPIRED
                    }
                })?;
                self.warning = if report.warnings > 0 {
                    format!(
                        "{} indexing warnings. Check folders and refresh. ",
                        report.warnings
                    )
                } else {
                    String::new()
                };
            }
            let mut atlas = Atlas::decode(&self.profile.beatmap_atlas().map_err(|_| EXPIRED)?)
                .ok_or(EXPIRED)?;
            atlas.layout(r.estimates);
            let sources = self.profile.sources().map_err(|_| EXPIRED)?;
            let collections = self.profile.collections().map_err(|_| EXPIRED)?;
            let old_source = self.sources.get(r.source).cloned();
            self.sources = vec![String::new()];
            self.source_names = vec![String::new()];
            view.sources.push("All installations".into());
            for (i, source) in sources.iter().enumerate() {
                self.sources.push(source.id());
                self.source_names.push(source.kind.clone());
                view.sources.push(format!("{} · {}", source.kind, i + 1));
            }
            view.source = old_source
                .and_then(|v| self.sources.iter().position(|s| s == &v))
                .unwrap_or_default();
            self.collections = vec![String::new()];
            view.collections.push("All collections".into());
            for c in collections {
                self.collections.push(c.id);
                view.collections.push(format!("{} · {}", c.name, c.source));
            }
            self.copies.clear();
            view.copies.push("New Toolbox copy".into());
            for v in self
                .profile
                .collection_copies()
                .map_err(|_| "Toolbox copies unavailable. Reload to retry.")?
            {
                self.collections
                    .push(format!("copy:{}:{}", v.id, v.version));
                let name = format!("{} · v{} ({})", v.name, v.version, v.count);
                view.collections.push(format!("Toolbox · {name}"));
                view.copies.push(name);
                self.copies.push((v.id, v.version));
            }
            if let Some(pin) = previous_pin {
                if let Some(index) = self.collections.iter().position(|id| id == &pin) {
                    view.collection = index;
                } else if let Some(value) = pin.strip_prefix("copy:")
                    && let Some((id, version)) = value.split_once(':')
                    && let Ok(n) = version.parse::<u32>()
                    && let Ok(copy) = self.profile.collection_copy(id, n)
                {
                    view.collection = self.collections.len();
                    self.collections.push(pin.clone());
                    view.collections
                        .push(format!("Toolbox · {} · v{} (pinned)", copy.version.name, n));
                }
            }
            let old_tag = self.tags.get(r.tag).cloned();
            self.tags = atlas.choices();
            view.tag = old_tag
                .and_then(|v| self.tags.iter().position(|s| s == &v))
                .unwrap_or_default();
            view.tags = self.tags.clone();
            view.reset = true;
            self.atlas = atlas;
            self.estimates = r.estimates;
            self.matches.clear();
            self.selected = None;
            self.offset = 0;
        }
        let source = if view.reset { view.source } else { r.source };
        let installation = self.sources.get(source).ok_or(EXPIRED)?;
        if view.reset || matches!(r.op.as_str(), "filter" | "restore") {
            let tag = if view.reset { view.tag } else { r.tag };
            let collection = if view.reset {
                view.collection
            } else {
                r.collection
            };
            let filter = AtlasFilter {
                search: r.search.clone(),
                installation: installation.clone(),
                collection: self.collections.get(collection).ok_or(EXPIRED)?.clone(),
                ..AtlasFilter::default()
            };
            let masks = if self.atlas.points.is_empty()
                || (r.search.is_empty() && source == 0 && collection == 0)
            {
                vec![]
            } else {
                self.profile
                    .beatmap_matches(&self.atlas.token, &filter)
                    .map_err(|_| "Search unavailable. Try fewer words or refresh.")?
            };
            if self.estimates != r.estimates {
                self.atlas.layout(r.estimates);
                self.estimates = r.estimates;
            }
            self.rendered = false;
            self.matches = self.atlas.matching(
                &masks,
                &r.search,
                r.mode,
                tag,
                self.tags.get(tag).ok_or(EXPIRED)?,
                r.estimates,
            );
            self.selected = self
                .matches
                .iter()
                .copied()
                .find(|&i| Some(&self.atlas.points[i].id) == previous_id.as_ref())
                .or_else(|| self.matches.first().copied());
        }
        let points = &self.atlas.points;
        match r.op.as_str() {
            "resize" => {
                self.size = *SIZES.get(r.index as usize).ok_or(EXPIRED)?;
                self.offset = 0;
            }
            "restore" => {
                if SIZES.contains(&r.page_size) {
                    self.size = r.page_size;
                }
                self.offset = (r.index.max(0) as usize)
                    .min(self.matches.len().saturating_sub(1) / self.size)
                    * self.size;
                if (0..self.size as i32).contains(&r.selection) {
                    self.selected = self
                        .matches
                        .get(self.offset + r.selection as usize)
                        .copied();
                }
            }
            "page" => {
                let page = r.index as usize;
                if page >= self.matches.len().div_ceil(self.size) {
                    return Err(EXPIRED);
                }
                self.offset = page * self.size;
            }
            "select" => self.selected = self.matches.get(self.offset + r.index as usize).copied(),
            "point" => {
                self.selected = self.matches.iter().copied().min_by(|&i, &j| {
                    let distance = |k: usize| {
                        ((points[k].x - r.x) * 1.8).powi(2) + (points[k].y - r.y).powi(2)
                    };
                    distance(i).total_cmp(&distance(j))
                })
            }
            "sibling" => {
                let id = self.siblings.get(r.index as usize).ok_or(EXPIRED)?;
                self.selected = points.iter().position(|p| &p.id == id);
            }
            _ => {}
        }
        let position = self.matches.iter().position(|&i| Some(i) == self.selected);
        if view.reset || matches!(r.op.as_str(), "filter" | "point" | "sibling") {
            self.offset = position.unwrap_or_default() / self.size * self.size;
        }
        view.page = self.offset / self.size;
        view.size = self.size;
        view.total = self.matches.len();
        let ids: Vec<_> = self
            .matches
            .iter()
            .skip(self.offset)
            .take(self.size)
            .map(|&i| points[i].id.clone())
            .collect();
        if !ids.is_empty() {
            view.rows = self
                .profile
                .beatmap_rows(&self.atlas.token, &ids)
                .map_err(|_| EXPIRED)?
                .iter()
                .map(label)
                .collect();
        }
        view.previous = self.offset > 0;
        view.next = self.offset + self.size < self.matches.len();
        view.summary = if self.matches.len() == points.len() {
            format!("{} installed difficulty revisions", points.len())
        } else {
            format!("{} of {} difficulties", self.matches.len(), points.len())
        };
        if view.status.is_empty() {
            view.status = if points.is_empty() {
                "No beatmaps indexed. Add a folder or reconnect the drive and refresh."
            } else if self.matches.is_empty() {
                "No matching beatmaps. Clear search or reset filters."
            } else if position.is_none() {
                "Inspecting a sibling outside the filters."
            } else {
                ""
            }
            .into();
        }
        view.status.insert_str(0, &self.warning);
        if !self.rendered {
            view.regions = self.atlas.regions(&self.matches);
            view.pixels = Some(
                self.atlas
                    .draw(&self.matches)
                    .ok_or("Unable to render the atlas.")?,
            );
        }
        self.siblings.clear();
        if let Some(i) = self.selected {
            let p = &points[i];
            view.x = p.x;
            view.y = p.y;
            view.selected = position
                .filter(|&v| v / self.size == view.page)
                .map_or(-1, |v| (v % self.size) as i32);
            let set = self
                .profile
                .difficulty_set(&self.atlas.token, &p.id, installation, 0)
                .map_err(|_| EXPIRED)?;
            let row = set
                .items
                .iter()
                .find(|b| b.revision == p.id)
                .ok_or(EXPIRED)?;
            view.title = format!("{}   {}", row.title, row.difficulty);
            if row.has_background {
                view.revision.clone_from(&p.id);
            }
            let names = row
                .installations
                .iter()
                .filter_map(|id| self.sources.iter().position(|s| s == id))
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            let mode = match row.mode {
                Some(0) => "osu!standard",
                Some(1) => "taiko",
                Some(2) => "catch",
                Some(3) => "mania",
                _ => "Unknown mode",
            };
            view.artist = format!("{} · Mapped by {}", row.artist, row.mapper);
            view.mode = mode.into();
            view.origin = self.atlas.describe(p, self.estimates);
            view.installed = row
                .installations
                .iter()
                .filter_map(|id| self.sources.iter().position(|s| s == id))
                .filter_map(|i| self.source_names.get(i))
                .cloned()
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
                .join(" + ");
            view.difficulties = set.total as i32;
            // An indexed reference can point at a missing file. Probe only in the inspector.
            let audio = if r.inspecting && row.has_audio {
                if self.profile.song_bytes(&p.id).ok().flatten().is_some() {
                    view.audio_revision = p.id.clone();
                    "Audio available"
                } else {
                    "Audio unavailable"
                }
            } else if row.has_audio {
                "Audio indexed"
            } else {
                "No audio indexed"
            };
            let stats = match self.profile.beatmap_details(&p.id) {
                Ok(Some(d)) => format!(
                    "{}   CS {:.1}   AR {:.1}   OD {:.1}   HP {:.1}",
                    d.stars.map_or_else(String::new, |n| format!("{n:.2} ★")),
                    d.cs,
                    d.ar,
                    d.od,
                    d.hp
                ),
                _ => "File offline or changed. Reconnect and refresh for live details.".into(),
            };
            view.details = format!(
                "{} · {} · Folder {} · {}\n{}\n{}\n{}\n{} difficulties in set",
                row.mapper,
                mode,
                names,
                audio,
                stats,
                self.atlas.describe(p, self.estimates),
                p.id,
                set.total
            );
            for b in set.items {
                if b.revision != p.id {
                    view.siblings.push(b.difficulty);
                    self.siblings.push(b.revision);
                }
            }
        }
        self.rendered = true;
        Ok(view)
    }
}

fn label(b: &Beatmap) -> String {
    format!("{} — {} [{}]", b.artist, b.title, b.difficulty)
}

// Start on first use. The owning callback closes the channel, requests cancellation
// and waits for the scratch database to close before the window is destroyed.
struct Worker {
    sender: Option<mpsc::Sender<Request>>,
    active: Rc<RefCell<Arc<BeatmapRefresh>>>,
    handle: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.active.borrow().cancel();
        drop(self.sender.take());
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
impl Worker {
    fn start(ui: &Toolbox, active: Rc<RefCell<Arc<BeatmapRefresh>>>) -> std::io::Result<Self> {
        let (sender, receiver) = mpsc::channel::<Request>();
        let weak = ui.as_weak();
        let handle = std::thread::Builder::new()
            .name("beatmap-explorer".into())
            .spawn(move || {
                let mut session: Option<Library> = None;
                for request in receiver {
                    if request.op == "audio" {
                        let result = session
                            .as_mut()
                            .ok_or(EXPIRED)
                            .and_then(|library| library.prepare_audio(&request.audio_revision));
                        if weak
                            .upgrade_in_event_loop(move |ui| {
                                let s = ui.global::<State>();
                                s.set_busy(false);
                                s.set_status(Default::default());
                                let music = ui.global::<crate::bindings::MusicState>();
                                if !s.get_inspecting()
                                    || s.get_audio_revision() != request.audio_revision.as_str()
                                    || s.get_search() != request.search.as_str()
                                    || music.get_loading()
                                {
                                    return;
                                }
                                match result {
                                    Ok(path) => {
                                        let Some(title) = path.file_stem().and_then(|t| t.to_str())
                                        else {
                                            return;
                                        };
                                        s.set_track_title(title.into());
                                        s.set_track_revision(request.audio_revision.into());
                                        crate::music::play_local(&ui, path);
                                    }
                                    Err(message) => {
                                        s.set_audio_revision(Default::default());
                                        s.set_status(message.into());
                                    }
                                }
                            })
                            .is_err()
                        {
                            break;
                        }
                        continue;
                    }
                    let result = (|| {
                        if session.is_none() {
                            session = Some(Library::open()?);
                        }
                        session.as_mut().ok_or(EXPIRED)?.update(&request)
                    })();
                    let linked = session
                        .as_ref()
                        .is_some_and(|l| l.profile.sources().is_ok_and(|s| !s.is_empty()));
                    if weak
                        .upgrade_in_event_loop(move |ui| {
                            let s = ui.global::<State>();
                            s.set_busy(false);
                            s.set_cancellable(false);
                            s.set_linked(linked);
                            match result {
                                Ok(view) => {
                                    view.show(&s);
                                    if request.op == "restore" {
                                        s.set_history_restore(
                                            s.get_history_restore().wrapping_add(1),
                                        );
                                    }
                                }
                                Err(message) => s.set_status(message.into()),
                            }
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(Self {
            sender: Some(sender),
            active,
            handle: Some(handle),
        })
    }
}

pub(crate) fn connect(ui: &Toolbox) {
    let state = ui.global::<State>();
    state.on_artwork(crate::artwork::loader(
        ui,
        (640, 360),
        |ui| ui.global::<State>().get_covers(),
        |ui, model| ui.global::<State>().set_covers(model),
    ));
    let active = Rc::new(RefCell::new(Arc::new(BeatmapRefresh::default())));
    let cancel = active.clone();
    state.on_cancel(move || cancel.borrow().cancel());
    let worker = RefCell::new(None::<Worker>);
    let weak = ui.as_weak();
    state.on_run(move |op, index, x, y| {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let s = ui.global::<State>();
        if s.get_busy() {
            return;
        }
        if op == "audio" {
            let music = ui.global::<crate::bindings::MusicState>();
            if !s.get_inspecting() || s.get_audio_revision().is_empty() || music.get_loading() {
                return;
            }
            if s.get_current_track() {
                music.invoke_toggle();
                return;
            }
        } else {
            s.set_audio_revision(Default::default());
        }
        let folder = if op == "add" {
            let Some(folder) = rfd::FileDialog::new()
                .set_title("Choose a local beatmap folder")
                .pick_folder()
            else {
                return;
            };
            Some(folder)
        } else {
            None
        };
        let job = Arc::new(BeatmapRefresh::default());
        active.replace(job.clone());
        s.set_busy(true);
        s.set_cancellable(matches!(op.as_str(), "add" | "refresh" | "analyze"));
        s.set_status(
            match op.as_str() {
                "audio" => "Opening local audio…",
                "add" | "refresh" => "Refreshing local beatmaps…",
                "analyze" => "Analyzing local beatmaps…",
                "restore" | "filter" | "select" | "point" | "sibling" | "page" | "resize" => "",
                _ => "Loading difficulties…",
            }
            .into(),
        );
        let request = Request {
            op: op.to_string(),
            inspecting: s.get_inspecting(),
            selection: s.get_selected(),
            page_size: s.get_page_size() as usize,
            audio_revision: s.get_audio_revision().to_string(),
            copy_name: s.get_copy_name().to_string(),
            destination: s.get_destination().max(0) as usize,
            index,
            x,
            y,
            folder,
            job,
            search: s.get_search().to_string(),
            mode: s.get_mode().max(0) as usize,
            source: s.get_source().max(0) as usize,
            collection: s.get_collection().max(0) as usize,
            tag: s.get_tag().max(0) as usize,
            estimates: s.get_estimates(),
        };
        let mut slot = worker.borrow_mut();
        if slot.is_none() {
            *slot = Worker::start(&ui, active.clone()).ok();
        }
        if !slot
            .as_ref()
            .and_then(|w| w.sender.as_ref())
            .is_some_and(|sender| sender.send(request).is_ok())
        {
            *slot = None;
            s.set_status("The catalog worker stopped. Refresh to retry.".into());
            s.set_busy(false);
            s.set_cancellable(false);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_browses_score_free_songs_and_preserves_cancelled_snapshot()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let songs = root.path().join("Songs");
        let set = songs.join("Example");
        std::fs::create_dir_all(&set)?;
        let file = set.join("normal.osu");
        let data = "osu file format v14\n[General]\nMode:0\nAudioFilename: absent.ogg\n[Metadata]\nArtist:Summer\nTitle:Lake\nVersion:Normal\nCreator:Ink\nBeatmapSetID:7\n[Difficulty]\nCircleSize:4\n[TimingPoints]\n0,500,4,0,0,100,1,0\n[HitObjects]\n64,192,500,1,0\n";
        std::fs::write(&file, data)?;
        let mut library = Library::open()?;
        let mut request = Request {
            op: "add".into(),
            inspecting: true,
            selection: -1,
            page_size: 20,
            audio_revision: String::new(),
            copy_name: "Synthetic".into(),
            destination: 0,
            index: 0,
            x: 0.,
            y: 0.,
            folder: Some(songs),
            job: Arc::new(BeatmapRefresh::default()),
            search: String::new(),
            mode: 0,
            source: 0,
            collection: 0,
            tag: 0,
            estimates: true,
        };
        let view = library.update(&request)?;
        assert_eq!(view.rows.len(), 1);
        assert!(view.title.contains("Lake"));
        assert!(view.audio_revision.is_empty());
        let revision = library.atlas.points[0].id.clone();
        assert!(library.prepare_audio(&revision).is_err());
        let track = set.join("absent.ogg");
        std::fs::write(&track, b"OggSsynthetic")?;
        request.folder = None;
        request.op = "inspect".into();
        assert_eq!(library.update(&request)?.audio_revision, revision);
        assert!(library.prepare_audio("stale").is_err());
        let staged = library.prepare_audio(&revision)?;
        assert_eq!(std::fs::read(&staged)?, b"OggSsynthetic");
        std::fs::write(&file, "changed")?;
        assert!(library.prepare_audio(&revision).is_err());
        std::fs::write(&file, data)?;
        std::fs::remove_file(track)?;
        assert!(library.prepare_audio(&revision).is_err());
        request.folder = None;
        request.op = "create".into();
        let saved = library.update(&request)?;
        assert!(saved.saved);
        request.op = "append".into();
        request.destination = 1;
        request.collection = saved.collections.len() - 1;
        let appended = library.update(&request)?;
        assert_eq!(appended.rows.len(), 1);
        assert!(appended.collections[appended.collection].contains("v1"));
        assert_eq!(library.profile.collection_copies()?[0].count, 2);
        request.collection = 0;
        let token = library.atlas.token.clone();
        request.folder = None;
        request.op = "refresh".into();
        request.job = Arc::new(BeatmapRefresh::default());
        request.job.cancel();
        assert!(library.update(&request).is_err());
        assert_eq!(library.atlas.token, token);
        request.op = "filter".into();
        request.search = "absent title".into();
        assert!(library.update(&request)?.rows.is_empty());
        request.search = "lake".into();
        assert_eq!(library.update(&request)?.rows.len(), 1);
        assert_eq!(std::fs::read_to_string(file)?, data);
        Ok(())
    }
}
