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
struct Library {
    maps: Option<maps::Maps>,
    skins: Option<skins::Skins>,
    replays: Option<replays::Replays>,
    indexing: bool,
    keys: Vec<Key>,
    pages: Vec<usize>,
    next: Option<usize>,
}
struct Page {
    players: Option<(Vec<String>, usize)>,
    labels: Vec<String>,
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
        let offset = self.pages.last().copied().unwrap_or_default();
        let mut note = "";
        let mut players = None;
        let rows: Vec<(Key, String)> = match kind {
            0 => {
                if self.replays.is_none() {
                    self.replays = Some(replays::Replays::scan(stop)?);
                }
                if op == -2
                    && !self.indexing
                    && let Some(lib) = &self.replays
                {
                    lib.refresh()?;
                }
                let page = self
                    .replays
                    .as_ref()
                    .ok_or("Replay library unavailable.")?
                    .search(q, search, offset, stop)?;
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
                self.next = page.next;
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
            1 => {
                if op == -2 {
                    self.maps()?.refresh(refresh)?;
                }
                let (rows, next) = self.maps()?.search(q, offset)?;
                self.next = next;
                rows.into_iter()
                    .map(|(hash, label)| (Key::Map(hash), label))
                    .collect()
            }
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
                    self.next = Some(offset + 100);
                }
                rows.into_iter()
                    .map(|(id, label)| (Key::Skin(id), label))
                    .collect()
            }
            _ => return Err("Choose a library."),
        };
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
        Ok(Page {
            players,
            labels,
            offsets: self.pages[self.pages.len().saturating_sub(64)..]
                .iter()
                .map(|&n| n as i32)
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
            Key::Map(hash) => (hash.clone(), None),
            Key::Replay(id) => {
                let bytes = self
                    .replays
                    .as_ref()
                    .ok_or("Refresh recordings.")?
                    .load(*id)?;
                let r = osu_replay::decode_with_cancel(&bytes, || stop.load(Ordering::Acquire))
                    .map_err(|_| "Cannot decode this replay.")?;
                if r.mods != 0 || r.rate != 1. || r.frames.is_empty() {
                    return Err("Choose a recording with frames and no mods for this preview.");
                }
                if slot > 0 {
                    return Ok(Selection::Track(Box::new(r), slot));
                }
                (r.hash.clone(), Some(r))
            }
        };
        let mut next = chart(self.maps()?.load(&hash)?, &hash)?;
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

enum Job {
    Search(i32, String, i32, Box<crate::play_filters::ReplaySearch>),
    Revisit(
        i32,
        String,
        Vec<usize>,
        Box<crate::play_filters::ReplaySearch>,
    ),
    Open(usize, usize),
    Close,
}
struct Shutdown(Arc<AtomicBool>, Arc<score_engine::BeatmapRefresh>);
impl Drop for Shutdown {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
        self.1.cancel();
    }
}

pub(super) fn connect(ui: &Toolbox, render: SyncSender<Request>) {
    let weak = ui.as_weak();
    let (tx, rx) = sync_channel::<()>(1);
    let pending = Arc::new(Mutex::new(
        None::<(u64, Job, Arc<AtomicBool>, Arc<score_engine::BeatmapRefresh>)>,
    ));
    let work = pending.clone();
    let epoch = Arc::new(AtomicU64::default());
    let generation = epoch.clone();
    let guard = std::cell::RefCell::new(Shutdown(Arc::new(AtomicBool::new(false)), Arc::default()));
    std::thread::spawn(move || {
        let mut lib = Library::default();
        while rx.recv().is_ok() {
            let Some((id, job, stop, refresh)) = work.lock().ok().and_then(|mut p| p.take()) else {
                continue;
            };
            if id != generation.load(Ordering::Acquire) {
                continue;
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
                Job::Open(index, slot) => lib.select(index, slot, &stop).map(Err),
            };
            let current = generation.clone();
            let commands = render.clone();
            if weak
                .upgrade_in_event_loop(move |ui| {
                    if id != current.load(Ordering::Acquire) {
                        return;
                    }
                    let p = ui.global::<Player>();
                    p.set_library_busy(false);
                    match result {
                        Err(e) => p.set_library_status(e.into()),
                        Ok(Ok(page)) => {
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
                            p.set_library_status(page.status.into());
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
        }
    });
    let weak = ui.as_weak();
    ui.global::<Player>()
        .on_matching_players(crate::play_filters::matching_players);
    ui.global::<Player>()
        .on_validate_filters(crate::play_filters::validate);
    ui.global::<Player>().on_library(move |op, index| {
        let stop = Arc::new(AtomicBool::new(false));
        let refresh = Arc::new(score_engine::BeatmapRefresh::default());
        guard.replace(Shutdown(stop.clone(), refresh.clone()));
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let p = ui.global::<Player>();
        let id = epoch.fetch_add(1, Ordering::AcqRel) + 1;
        let job = match op {
            3 => {
                p.set_library_visible(false);
                Job::Close
            }
            2 => {
                p.set_library_status("Opening selection…".into());
                Job::Open(index as usize, p.get_library_slot() as usize)
            }
            _ => {
                p.set_library_rows(Default::default());
                p.set_library_prev(false);
                p.set_library_next(false);
                p.set_library_status("Searching installed libraries…".into());
                let query = p.get_library_query();
                if query.len() > 1024 {
                    p.set_library_busy(false);
                    p.set_library_status("Use a shorter search.".into());
                    return;
                }
                let search = Box::new(crate::play_filters::ReplaySearch {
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
                    mode: p.get_mode(),
                    order: p.get_order(),
                    result: p.get_result(),
                });
                if op == 4 {
                    Job::Revisit(
                        p.get_library_kind(),
                        query.to_string(),
                        p.get_library_offsets()
                            .iter()
                            .take(64)
                            .filter_map(|i| usize::try_from(i).ok())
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
