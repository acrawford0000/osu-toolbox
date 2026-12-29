//! Manually opened recordings and the registered replay inventory.
#![forbid(unsafe_code)]

mod catalog;
mod library;
mod lists;
mod preferences;
use crate::{ReplayManagerState as State, Toolbox};
use catalog::{Catalog, Location, Occurrence, Recording, Resume, Sources, timestamp};
use library::Library;
use lists::Lists;
use preferences::Preferences;
use sha2::{Digest, Sha256};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::{
    cell::RefCell,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

const LIMIT: usize = 1024;

fn read_recording(path: &Path) -> Option<Recording> {
    if !path.extension()?.eq_ignore_ascii_case("osr") || !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let file = File::open(path).ok()?;
    let max = osu_replay::MAX_REPLAY_BYTES as u64;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > max {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(max + 1).read_to_end(&mut bytes).ok()?;
    let parts = osu_replay::sections(&bytes).ok()?;
    let h = parts.header;
    if parts.frames.is_empty() || h.player.is_some_and(|p| p.len() > 1024) {
        return None;
    }
    let file = path.file_name()?.to_string_lossy().into_owned();
    let mode = i32::from(u8::from(h.mode)) + 1;
    let lazer = parts.lazer.is_some() || h.version >= 30_000_000;
    let accuracy = if lazer {
        None
    } else {
        h.hits.stable_accuracy(h.mode)
    };
    let percent = accuracy.map_or_else(|| "—".to_owned(), |v| format!("{v:.2}%"));
    let stats = format!("{percent}   {}×", h.combo);
    let player = format!(
        "{}   ·   {:?}   ·   {}",
        h.player.unwrap_or("Unknown player"),
        h.mode,
        timestamp(h.ticks)
    );
    let detail = format!(
        "{file}   ·   Score {}   ·   {} misses   ·   Legacy mods {}   ·   Build {}\nBeatmap {}   ·   {} bytes of frame data",
        h.score,
        h.hits.misses,
        h.mods,
        h.version,
        h.hash.unwrap_or("unknown"),
        parts.frames.len()
    );
    let search = format!(
        "{player} {} {stats}",
        detail.trim_start_matches(file.as_str())
    )
    .to_lowercase();
    Some(Recording {
        copies: vec![Occurrence::manual(path.to_owned(), lazer)],
        chosen: Some(0),
        key: format!("{:x}", Sha256::digest(&bytes)),
        revision: h.hash.unwrap_or_default().to_ascii_lowercase(),
        title: String::new(),
        artist: String::new(),
        difficulty: String::new(),
        mods: if lazer {
            "Unknown".into()
        } else {
            crate::play_filters::legacy_mods(h.mods)
        },
        stars: None,
        pp: None,
        misses: h.hits.misses,
        n100: h.hits.n100,
        n50: h.hits.n50,
        n_katu: h.hits.n_katu,
        name: h.player.unwrap_or_default().to_owned(),
        available: None,
        file,
        player,
        stats,
        detail,
        search,
        mode,
        accuracy,
        combo: u32::from(h.combo),
        ticks: h.ticks,
    })
}

fn model<T: Clone + 'static>(items: impl Iterator<Item = T>) -> ModelRc<T> {
    Rc::new(VecModel::from(items.collect::<Vec<_>>())).into()
}

fn checks(s: &State<'_>, c: &Catalog) {
    s.set_checked(model(c.page().iter().map(|id| c.selected.contains(id))));
    s.set_count(c.selected.len() as i32);
}

fn render(s: &State<'_>, c: &Catalog) {
    s.set_current(-1);
    let page = c.page();
    let column = |get: fn(&Recording) -> &str| {
        model(page.iter().map(|&i| SharedString::from(get(&c.rows[i]))))
    };
    s.set_metadata(model(page.iter().map(|&id| {
        let r = &c.rows[id];
        let badge = match r.available {
            Some(false) => "Missing beatmap".to_owned(),
            None => "Unchecked".to_owned(),
            Some(true) if r.copies.len() == 1 => "1 copy".to_owned(),
            Some(true) => format!("{} copies", r.copies.len()),
        };
        crate::bindings::RecordingCard {
            title: r.title.as_str().into(),
            artist: r.artist.as_str().into(),
            difficulty: r.difficulty.as_str().into(),
            mods: r.mods.as_str().into(),
            name: r.name.as_str().into(),
            played: timestamp(r.ticks).trim_end_matches(" UTC").into(),
            accuracy: r
                .accuracy
                .map_or_else(|| "—".into(), |v| format!("{v:.2}%").into()),
            combo: format!("{}×", r.combo).into(),
            favorite: c.lists.favorites.contains(&r.key),
            rating: crate::play_filters::rating(r.stars, r.pp).into(),
            badge: badge.into(),
        }
    })));
    s.set_players(column(|r| &r.player));
    s.set_stats(model(page.iter().map(|&i| {
        let r = &c.rows[i];
        let star = if c.lists.favorites.contains(&r.key) {
            "★  "
        } else {
            ""
        };
        let copies = if r.copies.len() > 1 {
            format!("{} copies   ", r.copies.len())
        } else {
            String::new()
        };
        format!("{star}{copies}{}", r.stats).into()
    })));
    s.set_can_undo(c.lists.undo.is_some());
    s.set_has_favorites(!c.lists.favorites.is_empty());
    checks(s, c);
    s.invoke_artwork(column(|r| &r.revision), false);
    s.set_files(column(|r| &r.file));
    let end = c.offset + page.len();
    s.set_page_size(c.size() as i32);
    s.set_page_index((c.offset / c.size()) as i32);
    s.set_total(c.matches.len() as i32);
    s.set_previous(c.offset > 0);
    s.set_next(end < c.matches.len());
    s.set_range(if page.is_empty() {
        "0 recordings".into()
    } else {
        format!("{}–{} of {}", c.offset + 1, end, c.matches.len()).into()
    });
}

fn filter(s: &State<'_>, c: &mut Catalog) {
    c.sources = Sources {
        client: match s.get_client() {
            1 => Some("stable"),
            2 => Some("lazer"),
            _ => None,
        },
        origin: match s.get_origin() {
            1 => Some("history"),
            2 => Some("exports"),
            3 => Some("manual"),
            _ => None,
        },
        installation: c
            .installations
            .get((s.get_installation() as usize).wrapping_sub(1))
            .cloned(),
    };
    c.advanced.filters =
        crate::play_filters::Filters::read(s.get_limits(), s.get_matching()).unwrap_or_default();
    c.advanced.result = s.get_result();
    c.filter(&s.get_query(), s.get_mode(), s.get_order());
}

fn update_lists(s: &State<'_>, c: &mut Catalog) {
    s.set_editor("".into());
    s.set_name("".into());
    s.set_list_names(model(
        [
            "All recordings".into(),
            "Favorites".into(),
            "Multiple copies".into(),
        ]
        .into_iter()
        .chain(
            c.lists
                .entries
                .iter()
                .map(|l| format!("{} ({})", l.name, l.keys.len()).into()),
        ),
    ));
    s.set_destinations(model(
        c.lists.entries.iter().map(|l| l.name.as_str().into()),
    ));
    s.set_destination(0);
    s.set_active(c.lists.active as i32);
    s.set_library(if c.lists.active == 0 {
        c.lists.section as i32
    } else {
        c.lists.active as i32 + 2
    });
    s.set_missing(c.missing().len() as i32);
    c.selected.clear();
    filter(s, c);
    render(s, c);
}

fn show_detail(s: &State<'_>, row: &Recording) {
    let detail = row.chosen_copy().map_or_else(
        || row.detail.clone(),
        |copy| match &copy.location {
            Location::File(_) if row.detail.starts_with(&row.file) => {
                row.detail.replacen(&row.file, &copy.file, 1)
            }
            Location::File(_) => format!("{}   ·   Opened file · {}", row.detail, copy.file),
            Location::Registered(_) => format!("{}   ·   {}", row.detail, copy.label()),
        },
    );
    s.set_detail(detail.into());
}

fn inspect(s: &State<'_>, c: &Catalog, index: i32) {
    let Some(&id) = c.page().get(index as usize) else {
        s.set_current(-1);
        return;
    };
    let row = &c.rows[id];
    s.set_manage(false);
    s.set_editor("".into());
    show_detail(s, row);
    s.set_starred(c.lists.favorites.contains(&row.key));
    s.set_copies(model(
        std::iter::once("Choose a copy…".into()).chain(
            row.copies
                .iter()
                .enumerate()
                .map(|(i, p)| format!("{} · {}", i + 1, p.label()).into()),
        ),
    ));
    s.set_copy_index(row.chosen.map_or(0, |i| i as i32 + 1));
    s.set_current(index);
}

fn bind(
    ui: &Toolbox,
    mut catalog: Catalog,
    paths: Vec<PathBuf>,
    resume: Resume,
    library: Option<Arc<Library>>,
) {
    let s = ui.global::<State>();
    catalog.installations = catalog
        .rows
        .iter()
        .flat_map(|row| &row.copies)
        .filter(|copy| !copy.installation.is_empty())
        .map(|copy| copy.installation.as_str())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .map(str::to_owned)
        .collect();
    let installation = catalog
        .installations
        .iter()
        .position(|name| Some(name) == resume.installation.as_ref());
    s.set_installations(model(
        std::iter::once("All installations".into()).chain(
            catalog
                .installations
                .iter()
                .map(|name| name.as_str().into()),
        ),
    ));
    s.set_installation(installation.map_or(0, |i| i as i32 + 1));
    s.invoke_artwork(ModelRc::default(), true);
    update_lists(&s, &mut catalog);
    let current = catalog.restore(&resume);
    render(&s, &catalog);
    if let Some(index) = current {
        inspect(&s, &catalog, index as i32);
    }
    let catalog = Rc::new(RefCell::new(catalog));
    let handle = Rc::clone(&catalog);
    let weak = ui.as_weak();
    let has_library = library.is_some();
    s.on_watch(move |index| {
        let Some(ui) = weak.upgrade() else { return };
        let c = handle.borrow();
        let Some(&id) = c.page().get(index as usize) else {
            return;
        };
        let recording = &c.rows[id];
        if let Some(copy) = recording.chosen_copy() {
            watch(
                &ui,
                copy.location.clone(),
                recording.key.clone(),
                library.clone(),
            );
        } else {
            ui.global::<State>()
                .set_status("Choose a copy first.".into());
        }
    });
    let handle = Rc::clone(&catalog);
    let weak = ui.as_weak();
    s.on_choose(move || {
        if let Some(ui) = weak.upgrade()
            && let Some(files) = rfd::FileDialog::new()
                .set_title("Choose replay files for this catalog")
                .add_filter("Replay", &["osr"])
                .pick_files()
        {
            scan(
                &ui,
                files,
                handle.borrow().lists.clone(),
                Default::default(),
                has_library,
            );
        }
    });
    let handle = Rc::clone(&catalog);
    let weak = ui.as_weak();
    s.on_refresh(move || {
        if let Some(ui) = weak.upgrade() {
            let catalog = handle.borrow();
            scan(
                &ui,
                paths.clone(),
                catalog.lists.clone(),
                catalog.resume(ui.global::<State>().get_current()),
                has_library || !ui.global::<State>().get_returning(),
            );
        }
    });
    let handle = Rc::clone(&catalog);
    let weak = ui.as_weak();
    s.on_transfer(move |save| {
        let Some(ui) = weak.upgrade() else { return };
        let s = ui.global::<State>();
        if s.get_busy() {
            return;
        }
        let dialog = rfd::FileDialog::new().add_filter("Recording lists", &["json"]);
        let path = if save {
            dialog.set_file_name("recording-lists.json").save_file()
        } else {
            dialog.pick_file()
        };
        let Some(path) = path else { return };
        let mut c = handle.borrow_mut();
        match transfer(&mut c.lists, &path, save) {
            Ok(()) if save => s.set_status("Lists saved.".into()),
            Ok(()) => {
                update_lists(&s, &mut c);
                s.set_status("Lists imported. Open the matching replay files.".into());
            }
            Err(msg) => s.set_status(msg.into()),
        }
    });
    let weak = ui.as_weak();
    let update = move |f: fn(&State<'_>, &mut Catalog, i32), arg: i32| {
        if let Some(ui) = weak.upgrade() {
            f(&ui.global::<State>(), &mut catalog.borrow_mut(), arg);
        }
    };
    let run = update.clone();
    s.on_open_list(move |index| {
        run(
            |s, c, i| {
                if i >= 0 && i as usize <= c.lists.entries.len() + 2 {
                    c.lists.active = (i as usize).saturating_sub(2);
                    c.lists.section = if i < 3 { i as usize } else { 0 };
                    update_lists(s, c);
                    s.set_status("Session lists · Save to keep changes.".into());
                }
            },
            index,
        )
    });
    let run = update.clone();
    s.on_choose_copy(move |index| {
        run(
            |s, c, i| {
                if let Some(&id) = c.page().get(s.get_current() as usize) {
                    let row = &mut c.rows[id];
                    row.chosen = (i > 0 && i as usize <= row.copies.len()).then(|| i as usize - 1);
                    show_detail(s, row);
                    s.set_copy_index(row.chosen.map_or(0, |n| n as i32 + 1));
                }
            },
            index,
        )
    });
    let run = update.clone();
    s.on_favorite(move |undo| {
        run(
            |s, c, u| {
                if s.get_busy() {
                    return;
                }
                let resume = c.resume(s.get_current());
                let key = if u == 1 {
                    c.lists.undo.clone()
                } else {
                    resume.inspected.clone()
                };
                let Some(key) = key else { return };
                if let Err(msg) = c.lists.toggle_favorite(key) {
                    s.set_status(msg.into());
                    return;
                }
                if u == 1 {
                    c.lists.undo = None;
                }
                filter(s, c);
                let current = c.restore(&resume);
                render(s, c);
                if let Some(index) = current {
                    inspect(s, c, index as i32);
                }
                s.set_status("Favorites updated · Save lists to keep changes.".into());
            },
            i32::from(undo),
        )
    });
    let run = update.clone();
    s.on_apply_edit(move || {
        run(
            |s, c, _| {
                if s.get_busy() {
                    return;
                }
                let action = s.get_editor();
                let (edit, keys) = if action.as_str() == "forget" {
                    ("remove", c.missing())
                } else {
                    (action.as_str(), c.selected_keys())
                };
                match c
                    .lists
                    .edit(edit, &s.get_name(), s.get_destination() as usize, keys)
                {
                    Ok(()) => {
                        update_lists(s, c);
                        s.set_status("List updated · Save to keep changes.".into());
                    }
                    Err(msg) => s.set_status(msg.into()),
                }
            },
            0,
        )
    });
    let run = update.clone();
    let standalone = ui.get_standalone();
    let weak = ui.as_weak();
    let previous = std::cell::Cell::new(Preferences::current(&s));
    s.on_filter(move |sorting| {
        let Some(ui) = weak.upgrade() else { return };
        let s = ui.global::<State>();
        let prefs = Preferences::current(&s);
        if previous.replace(prefs) != prefs
            && !crate::data_root().is_some_and(|dir| prefs.save(&dir, standalone, false).is_ok())
        {
            s.set_status("Could not save filter preferences.".into());
        }
        run(
            |s, c, keep| {
                filter(s, c);
                if keep == 0 {
                    c.selected.clear();
                }
                render(s, c);
            },
            i32::from(sorting),
        )
    });
    let run = update.clone();
    s.on_page(move |page| {
        run(
            |s, c, target| {
                if s.get_busy()
                    || target < 0
                    || target as usize >= c.matches.len().div_ceil(c.size())
                {
                    return;
                }
                c.offset = target as usize * c.size();
                c.selected.clear();
                render(s, c);
            },
            page,
        )
    });
    let run = update.clone();
    s.on_resize(move |index| {
        run(
            |s, c, i| {
                if s.get_busy() {
                    return;
                }
                let current = c.resize(i as usize, s.get_current());
                render(s, c);
                if let Some(row) = current {
                    inspect(s, c, row as i32);
                }
            },
            index,
        )
    });
    let run = update.clone();
    s.on_inspect(move |index| {
        run(
            |s, c, i| {
                inspect(s, c, i);
            },
            index,
        )
    });
    let run = update.clone();
    s.on_toggle(move |index| {
        run(
            |s, c, i| {
                if let Some(&id) = c.page().get(i as usize) {
                    if !c.selected.insert(id) {
                        c.selected.remove(&id);
                    }
                    checks(s, c);
                }
            },
            index,
        )
    });
    let run = update.clone();
    s.on_select_page(move || {
        run(
            |s, c, _| {
                c.select_page();
                checks(s, c);
            },
            0,
        )
    });
    s.on_clear(move || {
        update(
            |s, c, _| {
                c.selected.clear();
                checks(s, c);
            },
            0,
        )
    });
}

fn scan(ui: &Toolbox, paths: Vec<PathBuf>, lists: Lists, resume: Resume, registered: bool) {
    let s = ui.global::<State>();
    if s.get_busy() || (!registered && paths.is_empty()) {
        return;
    }
    if paths.len() > LIMIT {
        s.set_status("Choose up to 1,024 files at a time.".into());
        return;
    }
    s.set_busy(true);
    s.set_status("Reading replay headers…".into());
    let stop = Arc::new(AtomicBool::new(false));
    let signal = Arc::clone(&stop);
    s.on_cancel(move || signal.store(true, Ordering::Relaxed));
    let root = crate::data_root();
    let weak = ui.as_weak();
    if std::thread::Builder::new()
        .spawn(move || {
            let manual: Vec<_> = paths
                .iter()
                .take_while(|_| !stop.load(Ordering::Relaxed))
                .filter_map(|path| read_recording(path))
                .collect();
            let skipped = paths.len() - manual.len();
            let inventory = registered
                .then(|| root.as_deref().and_then(|dir| Library::scan(dir, &stop)))
                .flatten();
            let (library, mut rows, partial) = match inventory {
                Some((lib, rows, partial)) => (Some(Arc::new(lib)), rows, partial),
                None => (None, Vec::new(), false),
            };
            rows.extend(manual);
            let rows = Recording::group(rows, &resume);
            let _ = weak.upgrade_in_event_loop(move |ui| {
                let s = ui.global::<State>();
                s.set_busy(false);
                if stop.load(Ordering::Relaxed) {
                    s.set_status("Canceled. Catalog unchanged.".into());
                    return;
                }

                if registered && library.is_none() {
                    s.set_status("Library unavailable. Catalog unchanged. Retry Refresh.".into());
                    return;
                }
                s.set_status(if partial {
                    format!("{} loaded · Some sources unavailable", rows.len()).into()
                } else if skipped == 0 {
                    format!("{} recordings · Headers only", rows.len()).into()
                } else {
                    format!(
                        "{} loaded · {skipped} invalid, oversized or unreadable",
                        rows.len()
                    )
                    .into()
                });
                s.set_has_recordings(!rows.is_empty());
                s.set_loaded(true);

                bind(
                    &ui,
                    Catalog {
                        lists,
                        rows,
                        ..Default::default()
                    },
                    paths,
                    resume,
                    library,
                );
            });
        })
        .is_err()
    {
        s.set_busy(false);
        s.set_status("Could not start the reader. Try again.".into());
    }
}

fn transfer(lists: &mut Lists, path: &Path, save: bool) -> Result<(), &'static str> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        return Err("Choose a .json file.");
    }
    if save {
        let parent = path.parent().ok_or("Choose a destination folder.")?;
        let guard = crate::destination::Guard::new(parent)?;
        let mut file =
            tempfile::NamedTempFile::new_in(parent).map_err(|_| "Cannot create the list file.")?;
        serde_json::to_writer(file.as_file_mut(), lists).map_err(|_| "Could not save lists.")?;
        file.as_file()
            .sync_all()
            .map_err(|_| "Could not save lists.")?;
        guard.check(parent)?;
        file.persist_noclobber(path)
            .map_err(|_| "Choose a new filename. Existing files are never replaced.")?;
    } else {
        const MAX: u64 = 4 << 20;
        if !path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= MAX)
        {
            return Err("Choose a regular list file up to 4 MiB.");
        }
        let mut bytes = Vec::new();
        File::open(path)
            .and_then(|file| file.take(MAX + 1).read_to_end(&mut bytes))
            .map_err(|_| "Cannot read lists.")?;
        if bytes.len() as u64 > MAX {
            return Err("List file is too large.");
        }
        lists.merge(serde_json::from_slice(&bytes).map_err(|_| "Invalid recording list file.")?)?;
    }
    Ok(())
}

fn watch(ui: &Toolbox, location: Location, key: String, library: Option<Arc<Library>>) {
    let s = ui.global::<State>();
    if s.get_busy() {
        return;
    }
    s.set_busy(true);
    s.set_status("Checking recording…".into());
    let route = ui.get_route().to_string();
    let stop = Arc::new(AtomicBool::new(false));
    let signal = Arc::clone(&stop);
    s.on_cancel(move || signal.store(true, Ordering::Relaxed));
    let weak = ui.as_weak();
    if std::thread::Builder::new()
        .spawn(move || {
            let verified = match location {
                Location::File(path) => {
                    read_recording(&path).filter(|r| r.key == key).map(|_| path)
                }
                Location::Registered(id) => library
                    .as_ref()
                    .and_then(|lib| lib.verified_file(&key, &id)),
            };
            let _ = weak.upgrade_in_event_loop(move |ui| {
                let s = ui.global::<State>();
                s.set_busy(false);
                if stop.load(Ordering::Relaxed) || ui.get_route().as_str() != route.as_str() {
                    s.set_status("Watch canceled.".into());
                } else if let Some(path) = verified {
                    s.set_status("Recording verified.".into());
                    s.set_returning(true);
                    crate::viewer::watch(&ui, path, key);
                } else {
                    s.set_status(
                        "Recording changed or unavailable. Refresh and choose again.".into(),
                    );
                }
            });
        })
        .is_err()
    {
        s.set_busy(false);
        s.set_status("Could not start verification. Try again.".into());
    }
}

pub(crate) fn connect(ui: &Toolbox) {
    ui.global::<State>()
        .on_validate_filters(crate::play_filters::validate);
    ui.global::<State>().on_artwork(crate::artwork::loader(
        ui,
        (512, 288),
        |ui| ui.global::<State>().get_covers(),
        |ui, model| ui.global::<State>().set_covers(model),
    ));
    let s = ui.global::<State>();
    let standalone = ui.get_standalone();
    let root = crate::data_root();
    if let Some(dir) = &root {
        Preferences::load(dir, standalone).apply(&s);
    }
    let weak = ui.as_weak();
    s.on_change_view(move |cards| {
        let Some(ui) = weak.upgrade() else { return };
        let s = ui.global::<State>();
        s.set_cards(cards);
        if !root
            .as_deref()
            .is_some_and(|dir| Preferences::current(&s).save(dir, standalone, true).is_ok())
        {
            s.set_status("Could not save view preference.".into());
        }
    });
    bind(ui, Catalog::default(), Vec::new(), Resume::default(), None);
    s.set_connected(true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_round_trip_never_overwrites_existing_files() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("recordings.json");
        let mut lists = Lists::default();
        lists.edit("create", "Examples", 0, Default::default())?;
        transfer(&mut lists, &path, true)?;
        assert!(transfer(&mut lists, &path, true).is_err());
        let mut restored = Lists::default();
        transfer(&mut restored, &path, false)?;
        assert_eq!(restored.entries[0].name, "Examples");
        Ok(())
    }

    #[test]
    fn changing_only_frame_bytes_invalidates_identity() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("example.osr");
        let mut bytes = vec![0];
        bytes.extend(20250107u32.to_le_bytes());
        bytes.extend([0; 35]); // three strings, judgements, score, combo, full combo, mods, health, ticks
        bytes.extend(1u32.to_le_bytes());
        bytes.push(1);
        bytes.extend(0u64.to_le_bytes());
        std::fs::write(&path, &bytes)?;
        let before = read_recording(&path).ok_or("Missing synthetic header")?;
        bytes[44] = 2;
        std::fs::write(&path, &bytes)?;
        let after = read_recording(&path).ok_or("Missing modified header")?;
        assert_ne!(before.key, after.key);
        std::fs::write(&path, &bytes[..10])?;
        assert!(read_recording(&path).is_none());
        Ok(())
    }
}
