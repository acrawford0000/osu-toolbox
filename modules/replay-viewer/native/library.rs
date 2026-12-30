use super::{Art, Buffer, Player, ReplayRenderer, Request, Session, Toolbox, background, skin};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc::{SyncSender, sync_channel},
};

#[path = "installed_maps.rs"]
mod maps;
#[path = "installed_replays.rs"]
mod replays;
#[path = "installed_skins.rs"]
mod skins;

type Result<T> = std::result::Result<T, &'static str>;
enum Key {
    Map(String),
    Replay(usize),
    Skin(usize),
}
pub(super) enum Selection {
    Play(Box<Session>),
    Skin(Box<skin::Skin>, usize),
    Track(Box<osu_replay::Replay>, usize),
}
impl Selection {
    pub(super) fn apply(self, session: &mut Option<Session>) -> Result<(String, f32)> {
        match self {
            Self::Play(mut next) => {
                if let Some(previous) = session
                    .as_mut()
                    .filter(|old| old.renderer.mode() == next.renderer.mode())
                {
                    next.art.skins = std::mem::take(&mut previous.art.skins);
                    next.art.skins.truncate(1);
                }
                *session = Some(*next)
            }
            Self::Track(mut r, slot) => {
                let s = session
                    .as_mut()
                    .ok_or("Open a beatmap before adding a track.")?;
                if !(1..=3).contains(&slot) || r.hash != s.hash || r.mode != s.renderer.mode() {
                    return Err("Choose a replay of the same difficulty and game mode.");
                }
                if let Some(saved) = s.art.saved_play.take() {
                    (s.art.players[0], s.frames) = *saved;
                    s.refresh_standard_input();
                    s.art.mix = None;
                }
                let mut details = super::Details::new(&mut r, &s.renderer);
                details.install(&mut s.renderer, slot, Some(&r));
                s.others.get_or_insert_with(Default::default)[slot - 1] = r.frames;
                s.art.players[slot] = details;
                s.offsets[slot] = 0;
            }
            Self::Skin(skin, slot) => {
                let s = session.as_mut().ok_or("Open a map first.")?;
                if slot > 3 || (slot > 0 && s.others.is_none()) {
                    return Err("Choose an active track.");
                }
                while s.art.skins.len() <= slot {
                    s.art.skins.push(skin::Skin::default());
                }
                s.art.skins[slot] = *skin;
            }
        }
        let s = session.as_ref().ok_or("No selection.")?;
        Ok((s.title.clone(), s.duration()))
    }
}

pub(super) fn local_track(bytes: &[u8], slot: usize) -> Result<Selection> {
    let replay = Library::decode(bytes, &AtomicBool::new(false))?;
    Ok(Selection::Track(Box::new(replay), slot))
}

pub(super) fn installed_chart(hash: &str) -> Result<Session> {
    chart(maps::Maps::open()?.load(hash)?, hash)
}
fn chart(media: maps::Media, hash: &str) -> Result<Session> {
    if format!("{:x}", md5::compute(&media.chart)) != hash {
        return Err("The installed difficulty changed. Refresh the library.");
    }
    let map = osu_replay::beatmap(&media.chart).map_err(|_| "Cannot decode this difficulty.")?;
    let title = format!("{} [{}]", map.title, map.version);
    let artist = map.artist.clone();
    let columns = map.cs.round_ties_even().clamp(1., 18.) as i32;
    let renderer = ReplayRenderer::new(map).ok_or("Cannot play this difficulty.")?;
    let background = media
        .background
        .as_deref()
        .and_then(background::from_bytes)
        .map(|i| Buffer::clone_from_slice(i.as_raw(), i.width(), i.height()));
    Ok(Session {
        columns,
        title,
        renderer,
        hash: hash.to_owned(),
        frames: vec![],
        others: None,
        offsets: [0; 4],
        art: Art {
            artist,
            background,
            song: media
                .audio
                .map(|b| crate::audio::Song::Library(Arc::new(b))),
            ..Default::default()
        },
    })
}

#[derive(Default)]
struct Choice {
    label: String,
    id: String,
    revision: String,
}

#[derive(Default)]
struct ResultDetail {
    hash: String,
    mode: i32,
    title: String,
    difficulty: String,
    byline: String,
    metrics: String,
    score: String,
    combo: String,
    accuracy: String,
    pp: String,
    supported: bool,
    auto: bool,
}

// A blended page can exhaust recordings before beatmaps or vice versa.
#[derive(Clone, Copy)]
struct Cursor(Option<usize>, Option<usize>);
impl Cursor {
    fn encode(self) -> [i32; 2] {
        [self.0, self.1].map(|n| n.and_then(|x| i32::try_from(x).ok()).unwrap_or(-1))
    }
    fn decode(pair: &[i32; 2]) -> Self {
        Self(usize::try_from(pair[0]).ok(), usize::try_from(pair[1]).ok())
    }
}

#[derive(Default)]
struct Library {
    maps: Option<maps::Maps>,
    skins: Option<skins::Skins>,
    replays: Option<replays::Replays>,
    indexing: bool,
    keys: Vec<Key>,
    pages: Vec<Cursor>,
    next: Option<Cursor>,
}
struct Page {
    players: Option<(Vec<String>, usize)>,
    labels: Vec<String>,
    choices: Option<Vec<Choice>>,
    details: Vec<ResultDetail>,
    offsets: Vec<i32>,
    status: String,
    prev: bool,
    next: bool,
}

impl Library {
    fn maps(&mut self) -> Result<&maps::Maps> {
        if self.maps.is_none() {
            self.maps = Some(maps::Maps::open()?);
        }
        self.maps.as_ref().ok_or("Map library unavailable.")
    }
    fn search(
        &mut self,
        kind: i32,
        q: &str,
        search: &crate::play_filters::ReplaySearch,
        op: i32,
        stop: &AtomicBool,
        refresh: &score_engine::BeatmapRefresh,
    ) -> Result<Page> {
        self.keys.clear();
        match op {
            -2 => {
                self.pages.clear();
                self.maps = None;
                self.skins = None;
            }
            -1 => {
                self.pages.pop();
            }
            1 => self.pages.push(self.next.ok_or("No further results.")?),
            4 => {} // Restored offset chain, already validated by the worker.
            _ => self.pages.clear(),
        }
        self.next = None;
        let cursor = self
            .pages
            .last()
            .copied()
            .unwrap_or(Cursor(Some(0), Some(0)));
        let offset = if kind == 1 { cursor.1 } else { cursor.0 }.unwrap_or_default();
        let mut details = Vec::new();
        let mut next_play = None;
        let mut next_map = None;
        let mut note = "";
        let mut players = None;
        let mut rows: Vec<(Key, String)> = match kind {
            0 if cursor.0.is_none() => Vec::new(),
            0 => 'recordings: {
                if search.comparison.as_deref() == Some("") {
                    return Err("This playback has no installed difficulty to compare.");
                }
                let fetched = (|| {
                    if self.replays.is_none() {
                        self.replays = Some(replays::Replays::scan(stop)?);
                    }
                    if op == -2
                        && !self.indexing
                        && let Some(lib) = &self.replays
                    {
                        lib.refresh()?;
                    }
                    self.replays
                        .as_ref()
                        .ok_or("Replay library unavailable.")?
                        .search(q, search, offset, stop)
                })();
                let page = match fetched {
                    Ok(page) => page,
                    Err(_)
                        if search.include_maps
                            && search.comparison.is_none()
                            && !stop.load(Ordering::Acquire) =>
                    {
                        note = " · Recordings unavailable. Refresh your folders.";
                        break 'recordings Vec::new();
                    }
                    Err(e) => return Err(e),
                };
                let mut names = vec!["All players".to_owned()];
                names.extend(page.players);
                let index = page.selected.map_or(0, |name| {
                    if let Some(i) = names.iter().skip(1).position(|s| s == &name) {
                        i + 1
                    } else {
                        names.push(name);
                        names.len() - 1
                    }
                });
                players = Some((names, index));
                self.indexing = page.indexing;
                next_play = page.next;
                details = page.details;
                if page.indexing {
                    note = " · Scanning exports, refresh for more.";
                } else if page.unavailable {
                    note = " · Some folders are offline.";
                }
                page.rows
                    .into_iter()
                    .map(|(id, label)| (Key::Replay(id), label))
                    .collect()
            }
            1 => Vec::new(),
            2 => {
                if self.skins.is_none() {
                    self.skins = Some(skins::Skins::scan(stop)?);
                }
                let mut rows = self
                    .skins
                    .as_ref()
                    .ok_or("Skin library unavailable.")?
                    .page(q, offset);
                if rows.len() > 100 {
                    rows.truncate(100);
                    next_play = Some(offset + 100);
                }
                rows.into_iter()
                    .map(|(id, label)| (Key::Skin(id), label))
                    .collect()
            }
            _ => return Err("Choose a library."),
        };
        if (kind == 1 || (kind == 0 && search.include_maps && search.comparison.is_none()))
            && let Some(start) = cursor.1
        {
            let maps = self.maps().and_then(|catalog| {
                if op == -2 {
                    catalog.refresh(refresh)?;
                }
                catalog.filtered(q, start, search)
            });
            match maps {
                Ok((maps, next)) => {
                    next_map = next;
                    for (i, (hash, label)) in maps.into_iter().enumerate() {
                        let at = (i * 4 + 3).min(rows.len());
                        details.insert(
                            at,
                            ResultDetail {
                                hash: hash.clone(),
                                title: label.clone(),
                                auto: true,
                                supported: true,
                                byline: "Auto · Installed beatmap".into(),
                                ..Default::default()
                            },
                        );
                        rows.insert(at, (Key::Map(hash), label));
                    }
                }
                Err(_) if kind == 0 => note = " · Beatmaps unavailable. Refresh your folders.",
                Err(error) => return Err(error),
            }
        }
        if next_map.is_some() || next_play.is_some() {
            self.next = Some(Cursor(next_play, next_map));
        }
        let status = if rows.is_empty() && self.next.is_some() {
            "No playable recordings on this page. Try Next.".to_owned()
        } else if kind == 0 && rows.is_empty() {
            format!("No matches. Try another search or reset filters.{note}")
        } else if kind == 0 {
            format!("{} on this page{note}", rows.len())
        } else if rows.is_empty() {
            format!("No matches. Check Game folders in Settings or try another search.{note}")
        } else {
            format!("Showing {}–{}{note}", offset + 1, offset + rows.len())
        };
        let (keys, labels) = rows.into_iter().unzip();
        self.keys = keys;
        let choices = if kind != 2 && (op == -2 || op == 0 || op == 4) {
            self.maps().and_then(maps::Maps::choices).ok()
        } else {
            None
        };
        Ok(Page {
            choices,
            players,
            labels,
            details,
            offsets: self.pages[self.pages.len().saturating_sub(64)..]
                .iter()
                .flat_map(|c| c.encode())
                .collect(),
            status,
            prev: !self.pages.is_empty(),
            next: self.next.is_some(),
        })
    }
    fn select(&mut self, index: usize, slot: usize, stop: &AtomicBool) -> Result<Selection> {
        let (hash, replay) = match self.keys.get(index).ok_or("Search again.")? {
            Key::Skin(id) => {
                return Ok(Selection::Skin(
                    Box::new(self.skins.as_ref().ok_or("Refresh skins.")?.load(*id)?),
                    slot,
                ));
            }
            Key::Map(_) if slot > 0 => return Err("Choose a recording to add a track."),
            Key::Map(hash) => (hash.clone(), None),
            Key::Replay(id) => {
                let bytes = self
                    .replays
                    .as_ref()
                    .ok_or("Refresh recordings.")?
                    .load(*id)?;
                let r = Self::decode(&bytes, stop)?;
                if slot > 0 {
                    return Ok(Selection::Track(Box::new(r), slot));
                }
                (r.hash.clone(), Some(r))
            }
        };
        self.play(&hash, replay)
    }
    fn decode(bytes: &[u8], stop: &AtomicBool) -> Result<osu_replay::Replay> {
        let r = osu_replay::decode_with_cancel(bytes, || stop.load(Ordering::Acquire))
            .map_err(|_| "Cannot decode this replay.")?;
        if r.mods != 0 || r.rate != 1. || r.frames.is_empty() {
            return Err("Choose a recording with frames and no mods for this preview.");
        }
        Ok(r)
    }
    fn link(&mut self, url: &str, slot: usize, stop: &AtomicBool) -> Result<Selection> {
        use score_engine::ReplayDownloadError as Error;
        if url.len() > 512 || stop.load(Ordering::Acquire) {
            return Err("Enter a short osu! score URL.");
        }
        let bytes = score_engine::replay_from_link(url).map_err(|e| match e {
            Error::InvalidLink | Error::NoId => "Paste an https://osu.ppy.sh/scores/ link.",
            Error::Missing => "This score has no public replay available.",
            Error::Mismatch => "The recording does not match the selected score.",
            Error::Api(_) => "Cannot load replay. Check your shared osu! connection.",
        })?;
        let r = Self::decode(&bytes, stop)?;
        if stop.load(Ordering::Acquire) {
            return Err("Cancelled.");
        }
        if slot > 0 {
            return Ok(Selection::Track(Box::new(r), slot));
        }
        let hash = r.hash.clone();
        self.play(&hash, Some(r))
    }
    fn play(&mut self, hash: &str, replay: Option<osu_replay::Replay>) -> Result<Selection> {
        let mut next = chart(self.maps()?.load(hash)?, hash)?;
        if let Some(mut r) = replay {
            if r.mode != next.renderer.mode() {
                return Err("This replay uses a converted difficulty.");
            }
            next.art.players[0] = super::Details::new(&mut r, &next.renderer);
            next.art.players[0].install(&mut next.renderer, 0, Some(&r));
            next.frames = r.frames;
        }
        Ok(Selection::Play(Box::new(next)))
    }
}

// An HTTP request may outlive its dialog. Never queue local browsing behind it.
#[derive(Default, Clone)]
struct LinkWorker(Arc<AtomicBool>);
impl LinkWorker {
    fn start<T: 'static>(
        &self,
        stop: Arc<AtomicBool>,
        run: impl FnOnce() -> T + Send + 'static,
        publish: impl FnOnce(T) + Send + 'static,
    ) -> Result<()> {
        if self.0.swap(true, Ordering::AcqRel) {
            return Err("A previous request is finishing. Try again shortly.");
        }
        let busy = self.0.clone();
        std::thread::Builder::new()
            .name("viewer-score-link".into())
            .spawn(move || {
                let result = run();
                if !stop.load(Ordering::Acquire) {
                    publish(result);
                }
                busy.store(false, Ordering::Release);
            })
            .map_err(|_| {
                self.0.store(false, Ordering::Release);
                "Cannot start replay request."
            })?;
        Ok(())
    }
}
enum Job {
    Search(i32, String, i32, Box<crate::play_filters::ReplaySearch>),
    Revisit(
        i32,
        String,
        Vec<Cursor>,
        Box<crate::play_filters::ReplaySearch>,
    ),
    Link(Result<Selection>),
    Open(usize, usize, u64),
    Close,
}
struct Shutdown(Arc<AtomicBool>, Arc<score_engine::BeatmapRefresh>);
impl Drop for Shutdown {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
        self.1.cancel();
    }
}

// Explicit writes are separate from the cancellable, latest-search-only queue.
fn connect_copies(ui: &Toolbox) {
    let weak = ui.as_weak();
    ui.global::<Player>().on_choose_copy(move |index| {
        let Some(ui) = weak.upgrade() else { return };
        let p = ui.global::<Player>();
        if p.get_copy_busy() || p.get_library_busy() || p.get_copy_notice() {
            return;
        }
        let Some(row) = p.get_library_summaries().row_data(index as usize) else {
            return;
        };
        if !row.copyable {
            return;
        }
        p.set_copy_revision(row.revision);
        p.set_copy_title(if row.difficulty.is_empty() {
            row.title
        } else {
            format!("{} [{}]", row.title, row.difficulty).into()
        });
        p.set_copy_busy(true);
        p.set_copy_done(false);
        p.set_copy_index(0);
        p.set_copy_name(Default::default());
        p.set_copy_status("Loading Toolbox copies…".into());
        p.set_copy_visible(true);
        p.set_copy_targets(Default::default());
        p.set_copy_labels(Default::default());
        let weak = ui.as_weak();
        std::thread::spawn(move || {
            let choices = maps::Maps::open().and_then(|maps| maps.choices());
            let _ = weak.upgrade_in_event_loop(move |ui| {
                let p = ui.global::<Player>();
                p.set_copy_busy(false);
                let Ok(rows) = choices else {
                    p.set_copy_status("Could not load Toolbox copies.".into());
                    return;
                };
                let mut ids = vec![SharedString::default()];
                let mut names = vec![SharedString::from("New Toolbox copy")];
                for row in rows.into_iter().filter(|row| row.id.starts_with("copy:")) {
                    ids.push(row.id.into());
                    names.push(row.label.into());
                }
                p.set_copy_targets(ModelRc::new(VecModel::from(ids)));
                p.set_copy_labels(ModelRc::new(VecModel::from(names)));
                p.set_copy_status(
                    "Only the Toolbox copy changes. Existing entries stay in order.".into(),
                );
            });
        });
    });
    let weak = ui.as_weak();
    ui.global::<Player>().on_save_copy(move || {
        let Some(ui) = weak.upgrade() else { return };
        let p = ui.global::<Player>();
        if !p.get_copy_visible() || p.get_copy_busy() || p.get_copy_done() {
            return;
        }
        let Some(target) = p.get_copy_targets().row_data(p.get_copy_index() as usize) else {
            return;
        };
        let target = target.to_string();
        let hash = p.get_copy_revision().to_string();
        let name = p.get_copy_name().to_string();
        p.set_copy_busy(true);
        p.set_copy_notice(false);
        p.set_copy_status("Saving…".into());
        let weak = ui.as_weak();
        std::thread::spawn(move || {
            let result =
                maps::Maps::open().and_then(|maps| maps.add_to_copy(&hash, &target, &name));
            let _ = weak.upgrade_in_event_loop(move |ui| {
                let p = ui.global::<Player>();
                p.set_copy_busy(false);
                p.set_copy_notice(true);
                p.set_copy_done(result.is_ok());
                p.set_copy_status(match result {
                    Ok(msg) => msg.into(),
                    Err(msg) => msg.into(),
                });
            });
        });
    });
}

pub(super) fn connect(ui: &Toolbox, render: SyncSender<Request>) {
    connect_copies(ui);
    let weak = ui.as_weak();
    let (tx, rx) = sync_channel::<()>(1);
    let pending = Arc::new(Mutex::new(
        None::<(u64, Job, Arc<AtomicBool>, Arc<score_engine::BeatmapRefresh>)>,
    ));
    let work = pending.clone();
    let epoch = Arc::new(AtomicU64::default());
    let generation = epoch.clone();
    let guard = std::cell::RefCell::new(Shutdown(Arc::new(AtomicBool::new(false)), Arc::default()));
    let shown = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let published = shown.clone();
    std::thread::spawn(move || {
        let mut lib = Library::default();
        let mut generation_of_rows = 0;
        while rx.recv().is_ok() {
            let Some((id, job, stop, refresh)) = work.lock().ok().and_then(|mut p| p.take()) else {
                continue;
            };
            if id != generation.load(Ordering::Acquire) {
                continue;
            }
            if !matches!(job, Job::Open(..) | Job::Link(_)) {
                generation_of_rows = id;
            }
            let result = match job {
                Job::Close => {
                    lib = Library::default();
                    continue;
                }
                Job::Search(kind, q, op, search) => lib
                    .search(kind, q.trim(), &search, op, &stop, &refresh)
                    .map(Ok),
                Job::Revisit(kind, q, offsets, search) => {
                    // Opening a closed recording library must establish its current
                    // revision before revalidating an offset. Do not replay a selection.
                    lib.search(kind, q.trim(), &search, 0, &stop, &refresh)
                        .and_then(|first| {
                            if offsets.is_empty() {
                                return Ok(first);
                            }
                            lib.pages = offsets;
                            lib.search(kind, q.trim(), &search, 4, &stop, &refresh)
                        })
                        .map(Ok)
                }
                Job::Link(result) => result.map(Err),
                Job::Open(index, slot, shown) if shown == generation_of_rows => {
                    lib.select(index, slot, &stop).map(Err)
                }
                Job::Open(..) => Err("Results changed. Search again."),
            };
            let mut revisions = std::collections::BTreeMap::<String, Vec<usize>>::new();
            if let Ok(Ok(page)) = &result {
                for (index, d) in page.details.iter().enumerate() {
                    if d.hash.len() == 32 && d.hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                        revisions.entry(d.hash.clone()).or_default().push(index);
                    }
                }
            }
            let current = generation.clone();
            let published = published.clone();
            let commands = render.clone();
            if weak
                .upgrade_in_event_loop(move |ui| {
                    if id != current.load(Ordering::Acquire) {
                        return;
                    }
                    let p = ui.global::<Player>();
                    p.set_library_busy(false);
                    match result {
                        Err(e) => {
                            p.set_library_warning(true);
                            p.set_library_status(e.into());
                        }
                        Ok(Ok(page)) => {
                            published.store(id, Ordering::Release);
                            if let Some(mut rows) = page.choices {
                                let key = p.get_collection_id();
                                let revision = p.get_collection_revision();
                                let index = rows
                                    .iter()
                                    .position(|row| {
                                        row.id == key.as_str() && row.revision == revision.as_str()
                                    })
                                    .unwrap_or_else(|| {
                                        rows.push(Choice {
                                            label: "Collection changed · select again".into(),
                                            id: key.to_string(),
                                            revision: revision.to_string(),
                                        });
                                        rows.len() - 1
                                    });
                                let names: Vec<SharedString> =
                                    rows.iter().map(|row| row.label.as_str().into()).collect();
                                let ids: Vec<SharedString> =
                                    rows.iter().map(|row| row.id.as_str().into()).collect();
                                let versions: Vec<SharedString> = rows
                                    .iter()
                                    .map(|row| row.revision.as_str().into())
                                    .collect();
                                p.set_collection_names(ModelRc::new(VecModel::from(names)));
                                p.set_collection_ids(ModelRc::new(VecModel::from(ids)));
                                p.set_collection_versions(ModelRc::new(VecModel::from(versions)));
                                p.set_collection_index(index as i32);
                            }
                            if let Some((names, index)) = page.players {
                                p.set_library_players(ModelRc::new(VecModel::from(
                                    names
                                        .into_iter()
                                        .map(SharedString::from)
                                        .collect::<Vec<_>>(),
                                )));
                                p.set_library_player(index as i32);
                            }
                            p.set_library_offsets(ModelRc::new(VecModel::from(page.offsets)));
                            p.set_library_prev(page.prev);
                            p.set_library_next(page.next);
                            p.set_library_warning(page.status.contains(" · "));
                            p.set_library_status(page.status.into());
                            let hashes: Vec<SharedString> = page
                                .details
                                .iter()
                                .map(|d| d.hash.as_str().into())
                                .collect();
                            p.invoke_library_artwork(ModelRc::new(VecModel::from(hashes)), false);
                            let summaries: Vec<_> = page
                                .details
                                .into_iter()
                                .map(|d| crate::bindings::ReplaySummary {
                                    revision: d.hash.as_str().into(),
                                    copyable: d.hash.len() == 32
                                        && d.hash.bytes().all(|b| b.is_ascii_hexdigit()),
                                    title: d.title.into(),
                                    difficulty: d.difficulty.into(),
                                    byline: d.byline.into(),
                                    metrics: d.metrics.into(),
                                    score: d.score.into(),
                                    combo: d.combo.into(),
                                    accuracy: d.accuracy.into(),
                                    pp: d.pp.into(),
                                    stats: Default::default(),
                                    compatible: !d.auto
                                        && d.supported
                                        && !d.hash.is_empty()
                                        && d.hash.eq_ignore_ascii_case(&p.get_library_hash())
                                        && d.mode
                                            == ui
                                                .global::<crate::bindings::ViewerOptions>()
                                                .get_mode(),
                                    supported: d.supported,
                                    automatic: d.auto,
                                })
                                .collect();
                            p.set_library_summaries(ModelRc::new(VecModel::from(summaries)));
                            p.set_library_rows(ModelRc::new(VecModel::from(
                                page.labels
                                    .into_iter()
                                    .map(SharedString::from)
                                    .collect::<Vec<_>>(),
                            )));
                        }
                        Ok(Err(item)) => {
                            let keep = !matches!(item, Selection::Play(..));
                            if p.get_loading()
                                || commands.try_send(Request::Library(Box::new(item))).is_err()
                            {
                                p.set_library_status("Viewer busy. Select again.".into());
                                return;
                            }
                            if !keep {
                                p.set_playing(false);
                            }
                            p.set_loading(true);
                            p.set_library_visible(false);
                            p.set_status("Opening…".into());
                        }
                    }
                })
                .is_err()
            {
                break;
            }
            // Publish fast text results first. Resolve each revision only once per page,
            // dropping late results if a search, close or library selection supersedes it.
            let hashes: Vec<_> = revisions.keys().cloned().collect();
            for batch in hashes.chunks(4) {
                if stop.load(Ordering::Acquire) {
                    break;
                }
                let Ok(stats) = lib.maps().and_then(|maps| maps.stats(batch)) else {
                    break;
                };
                let changes: Vec<_> = batch
                    .iter()
                    .zip(stats)
                    .filter_map(|(hash, value)| {
                        let stats = value?;
                        let seconds = stats.length_ms.map(|v| (v / 1000.).round() as u32);
                        let length = seconds
                            .map_or_else(String::new, |s| format!("{}:{:02} · ", s / 60, s % 60));
                        let bpm = match (stats.bpm_min, stats.bpm_max) {
                            (Some(a), Some(b)) if a.round() != b.round() => {
                                format!("{a:.0}–{b:.0} BPM · ")
                            }
                            (Some(a), _) => format!("{a:.0} BPM · "),
                            _ => String::new(),
                        };
                        let stars = stats
                            .stars
                            .map_or_else(String::new, |value| format!("{value:.2}★ · "));
                        let caption = format!(
                            "Base · {stars}{length}{bpm}CS {:.1}   AR {:.1}   OD {:.1}   HP {:.1}",
                            stats.cs, stats.ar, stats.od, stats.hp
                        );
                        Some((revisions[hash].clone(), caption))
                    })
                    .collect();
                if changes.is_empty() {
                    continue;
                }
                let current = generation.clone();
                if weak
                    .upgrade_in_event_loop(move |ui| {
                        if id != current.load(Ordering::Acquire) {
                            return;
                        }
                        let model = ui.global::<Player>().get_library_summaries();
                        for (indices, caption) in changes {
                            for index in indices {
                                if let Some(mut row) = model.row_data(index) {
                                    row.stats = caption.as_str().into();
                                    model.set_row_data(index, row);
                                }
                            }
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        }
    });
    let weak = ui.as_weak();
    ui.global::<Player>()
        .on_library_artwork(crate::artwork::loader(
            ui,
            (320, 180),
            |ui| ui.global::<Player>().get_library_covers(),
            |ui, images| ui.global::<Player>().set_library_covers(images),
        ));
    ui.global::<Player>()
        .on_matching_players(crate::play_filters::matching_players);
    ui.global::<Player>()
        .on_validate_filters(crate::play_filters::validate);
    let links = LinkWorker::default();
    ui.global::<Player>().on_library(move |op, index| {
        let stop = Arc::new(AtomicBool::new(false));
        let refresh = Arc::new(score_engine::BeatmapRefresh::default());
        guard.replace(Shutdown(stop.clone(), refresh.clone()));
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let p = ui.global::<Player>();
        let id = epoch.fetch_add(1, Ordering::AcqRel) + 1;
        p.set_library_warning(false);
        let job = match op {
            3 => {
                p.set_library_visible(false);
                p.set_copy_visible(false);
                p.invoke_library_artwork(Default::default(), false);
                Job::Close
            }
            6 if (0..=3).contains(&p.get_library_slot()) && p.get_library_kind() == 0 => {
                let slot = p.get_library_slot() as usize;
                p.set_library_status("Requesting replay…".into());
                let url = p.get_score_url();
                p.set_score_url(Default::default());
                let url = url.to_string();
                let (pending, tx, epoch) = (pending.clone(), tx.clone(), epoch.clone());
                p.set_library_busy(true);
                let check = stop.clone();
                if let Err(message) = links.start(
                    stop.clone(),
                    move || Library::default().link(&url, slot, &check),
                    move |result| {
                        if let Ok(mut next) = pending.lock()
                            && id == epoch.load(Ordering::Acquire)
                            && !stop.load(Ordering::Acquire)
                        {
                            *next = Some((id, Job::Link(result), stop, refresh));
                            let _ = tx.try_send(());
                        }
                    },
                ) {
                    p.set_library_busy(false);
                    p.set_library_warning(true);
                    p.set_library_status(message.into());
                }
                return;
            }
            7 => {
                // Cancel just the link. Keep the current page, results and scroll offset.
                p.set_library_busy(false);
                return;
            }
            2 | 5 => {
                p.set_library_status("Opening selection…".into());
                let slot = if op == 5 {
                    p.get_next_track()
                } else {
                    p.get_library_slot()
                };
                Job::Open(index as usize, slot as usize, shown.load(Ordering::Acquire))
            }
            _ => {
                p.set_library_rows(Default::default());
                p.set_library_summaries(Default::default());
                if op == -2 {
                    p.invoke_library_artwork(Default::default(), true);
                }
                p.set_library_prev(false);
                p.set_library_next(false);
                p.set_library_status("Searching installed libraries…".into());
                let query = p.get_library_query();
                if query.len() > 1024 {
                    p.set_library_busy(false);
                    p.set_library_status("Use a shorter search.".into());
                    return;
                }
                let comparing = p.get_library_kind() == 0 && p.get_library_slot() > 0;
                let search = Box::new(crate::play_filters::ReplaySearch {
                    comparison: comparing.then(|| p.get_library_hash().to_string()),
                    reverse: p.get_reverse_sort(),
                    origin: p.get_library_origin(),
                    collection: (!p.get_collection_id().is_empty()).then(|| {
                        (
                            p.get_collection_id().to_string(),
                            p.get_collection_revision().to_string(),
                        )
                    }),
                    include_maps: p.get_include_maps()
                        && p.get_library_origin() == 0
                        && p.get_library_player() == 0,
                    client: p.get_library_client(),
                    player: if p.get_library_player() > 0 {
                        p.get_library_players()
                            .row_data(p.get_library_player() as usize)
                            .unwrap_or_default()
                            .to_string()
                    } else {
                        String::new()
                    },
                    filters: crate::play_filters::Filters::read(p.get_limits(), p.get_matching())
                        .unwrap_or_default(),
                    mode: if comparing {
                        ui.global::<crate::bindings::ViewerOptions>().get_mode() + 1
                    } else {
                        p.get_mode()
                    },
                    order: p.get_order(),
                    result: p.get_result(),
                });
                if op == 4 {
                    Job::Revisit(
                        p.get_library_kind(),
                        query.to_string(),
                        p.get_library_offsets()
                            .iter()
                            .take(128)
                            .collect::<Vec<_>>()
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .map(Cursor::decode)
                            .collect(),
                        search,
                    )
                } else {
                    Job::Search(p.get_library_kind(), query.to_string(), op, search)
                }
            }
        };
        p.set_library_busy(op != 3);
        if let Ok(mut next) = pending.lock() {
            *next = Some((id, job, stop, refresh));
        }
        if matches!(
            tx.try_send(()),
            Err(std::sync::mpsc::TrySendError::Disconnected(_))
        ) {
            p.set_library_busy(false);
            p.set_library_status("Library unavailable.".into());
        }
    });
}

#[cfg(test)]
mod paging_tests {
    use super::*;
    #[test]
    fn slow_link_does_not_occupy_local_selection_or_allow_another_download() {
        let links = LinkWorker::default();
        let (release, wait) = std::sync::mpsc::channel::<()>();
        let stop = Arc::new(AtomicBool::new(false));

        let (sent, result) = std::sync::mpsc::channel();
        links
            .start(
                stop.clone(),
                move || {
                    let _ = wait.recv();
                },
                move |()| {
                    let _ = sent.send(());
                },
            )
            .expect("start held score request");
        stop.store(true, Ordering::Release);
        assert!(links.start(Arc::default(), || {}, |()| {}).is_err());
        let mut lib = Library {
            keys: vec![Key::Map("local".into())],
            ..Default::default()
        };
        assert!(matches!(
            lib.select(0, 1, &AtomicBool::new(false)),
            Err("Choose a recording to add a track.")
        ));
        release.send(()).expect("release held score request");
        assert!(matches!(
            result.recv_timeout(std::time::Duration::from_secs(3)),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
        ));
    }
    #[test]
    fn invalid_score_link_is_rejected_without_changing_results() {
        let mut lib = Library {
            keys: vec![Key::Map("saved".into())],
            ..Default::default()
        };
        assert!(matches!(
            lib.link("https://example.org/scores/42", 0, &AtomicBool::new(false)),
            Err("Paste an https://osu.ppy.sh/scores/ link.")
        ));
        assert!(matches!(&lib.keys[..], [Key::Map(hash)] if hash == "saved"));
    }
    #[test]
    fn blended_history_keeps_exhaustion_distinct_from_page_zero() {
        for cursor in [
            Cursor(Some(0), Some(0)),
            Cursor(None, Some(100)),
            Cursor(Some(32), None),
        ] {
            let restored = Cursor::decode(&cursor.encode());
            assert_eq!((restored.0, restored.1), (cursor.0, cursor.1));
        }
    }
    #[test]
    fn a_beatmap_can_never_replace_a_comparison_session() {
        let mut library = Library {
            keys: vec![Key::Map("example".into())],
            ..Default::default()
        };
        assert!(matches!(
            library.select(0, 1, &AtomicBool::new(false)),
            Err("Choose a recording to add a track.")
        ));
    }
}
