//! Public catalog, offline history and explicit shared osu! progress refresh.
#![forbid(unsafe_code)]

mod history;
mod pictures;
mod progress;
use crate::{MedalBrowserState, Toolbox};
use history::History;
use osekai::Catalog;
use serde::Deserialize;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::{
    fs::{self, File},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

const DISK: &str = "Could not access the local medal catalog. Check storage and retry.";
type Reply<T> = Result<T, &'static str>;

#[derive(Deserialize)]
struct Snapshot {
    updated: i64,
    medals: Vec<Medal>,
}

#[derive(Deserialize)]
struct Medal {
    id: u32,
    name: String,
    description: String,
    category: String,
    mode: String,
}

fn home() -> Reply<PathBuf> {
    let base = crate::data_root().ok_or(DISK)?;
    Ok(toolbox_storage::shared_home(&base))
}

fn directory() -> Reply<PathBuf> {
    let root = home()?;
    fs::create_dir_all(&root).map_err(|_| DISK)?;
    osu_media::directory(&root).ok_or(DISK)
}

fn read(path: &Path) -> Reply<Option<Vec<u8>>> {
    match osu_media::read_file(path, osekai::LIMIT) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) if e.kind() == ErrorKind::FileTooLarge => {
            Err("Saved catalog is too large. Download it again.")
        }
        Err(_) => Err(DISK),
    }
}

fn save(root: &Path, path: &Path, bytes: &[u8]) -> Reply<()> {
    if !osu_media::pinned_directory(root) {
        return Err(DISK);
    }
    let mut file = tempfile::NamedTempFile::new_in(root).map_err(|_| DISK)?;
    file.write_all(bytes).map_err(|_| DISK)?;
    file.as_file().sync_all().map_err(|_| DISK)?;
    file.persist(path).map_err(|_| DISK)?;
    Ok(())
}

fn preference(root: &Path, standalone: bool) -> PathBuf {
    root.join(if standalone {
        "medal-browser-standalone-view-v1"
    } else {
        "medal-browser-toolbox-view-v1"
    })
}

fn load(refresh: bool) -> Reply<Option<(Snapshot, Catalog)>> {
    let root = directory()?;
    let path = root.join("medals-catalog-v1.json");
    let bytes = if refresh {
        let lock_path = root.join("medals-catalog.lock");
        match File::create_new(&lock_path) {
            Ok(_) => (),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
            Err(_) => return Err(DISK),
        }
        let lock = osu_media::open_file(&lock_path).map_err(|_| DISK)?;
        if lock.metadata().map_err(|_| DISK)?.len() != 0 {
            return Err(DISK);
        }
        lock.try_lock()
            .map_err(|_| "Another window is downloading medals. Retry shortly.")?;
        let old = match read(&path) {
            Err(DISK) => return Err(DISK),
            Ok(Some(bytes)) => Catalog::decode(&bytes).ok(),
            _ => None,
        };
        let response = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| "Could not start the catalog download.")?
            .block_on(osekai::download())?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| DISK)?
            .as_secs();
        let catalog = Catalog::replacement(&response, now, old.as_ref())?;
        let bytes = serde_json::to_vec(&catalog).map_err(|_| DISK)?;
        Catalog::decode(&bytes)?;
        save(&root, &path, &bytes)?;
        bytes
    } else {
        let Some(bytes) = read(&path)? else {
            return Ok(None);
        };
        bytes
    };
    let catalog = Catalog::decode(&bytes)?;
    let snapshot = serde_json::from_slice(&bytes).map_err(|_| DISK)?;
    Ok(Some((snapshot, catalog)))
}

fn matches(m: &Medal, query: &str, category: &str, mode: &str) -> bool {
    (category.is_empty() || m.category == category)
        && (mode.is_empty() || m.mode == "Any" || m.mode == mode)
        && (query.is_empty()
            || [&m.name, &m.description, &m.category, &m.mode]
                .iter()
                .any(|field| field.to_lowercase().contains(query)))
}

fn model(items: impl Iterator<Item = SharedString>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(items.collect::<Vec<_>>()))
}

#[derive(Default)]
struct Browser {
    medals: Vec<Medal>,
    catalog: Option<Arc<Catalog>>,
    history: Option<History>,
    baselines: std::collections::HashMap<u32, Arc<History>>,
}

fn filter(ui: &Toolbox, browser: &Browser) {
    let s = ui.global::<MedalBrowserState>();
    let query = s.get_query().trim().to_lowercase();
    let category = s.get_category();
    let mode = s.get_mode();
    let status = s.get_status();
    let history = browser.history.as_ref();
    let mut rows: Vec<_> = browser
        .medals
        .iter()
        .filter(|m| matches(m, &query, &category, &mode))
        .filter(|m| history.is_none_or(|h| h.includes(status, m.id)))
        .collect();
    let mut earned = 0;
    let mut outside = 0;
    let mut added = 0;
    if let Some(h) = history {
        earned = browser
            .medals
            .iter()
            .filter(|m| h.awards.contains_key(&m.id))
            .count();
        outside = h.awards.len() - earned;
        added = browser
            .medals
            .iter()
            .filter(|m| h.added.contains(&m.id))
            .count();
        match s.get_order() {
            2 => rows.sort_by_key(|m| std::cmp::Reverse(h.awards.get(&m.id))),
            3 => rows.sort_by_key(|m| (!h.awards.contains_key(&m.id), h.awards.get(&m.id))),
            _ => (),
        }
    }
    if s.get_order() == 1 {
        rows.sort_by_cached_key(|m| m.name.to_lowercase());
    }
    s.set_progress(history.map(History::saved).unwrap_or_default().into());
    s.set_earned(earned as i32);
    s.set_outside(outside as i32);
    s.set_added(added as i32);
    s.set_selected(-1);
    s.set_page(0);
    s.set_medal_ids(ModelRc::new(VecModel::from(
        rows.iter().map(|m| m.id as i32).collect::<Vec<_>>(),
    )));
    s.set_symbols(model(rows.iter().map(|m| {
        match m.category.as_str() {
            "Dedication" => "★",
            "Hush-Hush" => "○",
            "Beatmap Packs" => "◇",
            "Mod Introduction" => "◆",
            _ => "☆",
        }
        .into()
    })));
    s.set_tags(model(
        rows.iter()
            .map(|m| format!("{}  ·  {}", m.category, m.mode).into()),
    ));
    // Count every filtered match before Slint pages the results. Reuse the
    // same lookup that drives the earned badge and the inspector date.
    let mut matched_earned = 0;
    s.set_awards(model(rows.iter().map(|m| {
        let award = history.and_then(|h| h.awards.get(&m.id));
        matched_earned += i32::from(award.is_some());
        award
            .map(|time| time.format("%b %-d, %Y, %H:%M UTC").to_string())
            .unwrap_or_default()
            .into()
    })));
    s.set_matched_earned(matched_earned);
    s.set_hints(model(rows.iter().map(|m| m.description.as_str().into())));
    s.set_names(model(rows.iter().map(|m| m.name.as_str().into())));
}

fn nearby(
    browser: &Browser,
    id: u32,
    player: &str,
    current: &str,
    imported: bool,
) -> Option<(String, String, String)> {
    if imported || player.is_empty() || player != current {
        return None;
    }
    let history = browser.history.as_ref()?;
    let earned = history.awards.get(&id)?;
    let medal = browser.medals.iter().find(|m| m.id == id)?;
    Some((
        medal.name.clone(),
        history.account.to_string(),
        earned.to_rfc3339(),
    ))
}

pub(crate) fn connect(ui: &Toolbox) {
    let s = ui.global::<MedalBrowserState>();
    let medals = Arc::new(Mutex::new(Browser::default()));
    progress::connect(ui, medals.clone());
    pictures::connect(ui, medals.clone());
    let weak = ui.as_weak();
    let data = medals.clone();
    s.on_nearby(move || {
        let Some(ui) = weak.upgrade() else { return };
        let s = ui.global::<MedalBrowserState>();
        if ui.get_standalone()
            || !s.get_nearby_available()
            || s.get_updating()
            || ui.get_route() != "medal-browser"
        {
            return;
        }
        let Some(id) = s.get_medal_ids().row_data(s.get_selected() as usize) else {
            return;
        };
        let player = s.get_player();
        let current = ui.global::<crate::bindings::Preferences>().get_username();
        let award = nearby(
            &data.lock().unwrap_or_else(|e| e.into_inner()),
            id as u32,
            &player,
            &current,
            s.get_imported(),
        );
        if let Some((name, account, earned)) = award {
            s.invoke_open_nearby(name.into(), player, account.into(), earned.into());
        } else if player != current {
            s.invoke_player_progress(false);
        }
    });
    let weak = ui.as_weak();
    let data = medals.clone();
    s.on_filter(move || {
        if let Some(ui) = weak.upgrade() {
            filter(&ui, &data.lock().unwrap_or_else(|e| e.into_inner()));
        }
    });
    let weak = ui.as_weak();
    let data = medals.clone();
    s.on_history(move |clear| {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let s = ui.global::<MedalBrowserState>();
        if s.get_updating() {
            return;
        }
        let path = if clear {
            None
        } else {
            let Some(path) = rfd::FileDialog::new()
                .set_title("Open saved Medal Browser progress")
                .add_filter("Medal progress", &["json"])
                .pick_file()
            else {
                return;
            };
            Some(path)
        };
        let mut data = data.lock().unwrap_or_else(|e| e.into_inner());
        let next = path
            .as_deref()
            .map(|path| History::open(path, data.history.as_ref().filter(|_| s.get_imported())))
            .transpose();
        match next {
            Ok(history) => {
                s.set_imported(history.is_some());
                s.set_progress_error("".into());
                data.history = history;
                s.set_error("".into());
                s.set_status(0);
                s.set_order(0);
                filter(&ui, &data);
                drop(data);
                if clear && !s.get_player().is_empty() {
                    s.set_player("".into());
                    s.invoke_player_progress(false);
                }
            }
            Err(message) => s.set_error(message.into()),
        }
    });
    let weak = ui.as_weak();
    s.on_reference(move || {
        if opener::open_browser("https://inex.osekai.net/medals").is_err()
            && let Some(ui) = weak.upgrade()
        {
            ui.global::<MedalBrowserState>()
                .set_error("Could not open https://inex.osekai.net/medals".into());
        }
    });
    let weak = ui.as_weak();
    let standalone = ui.get_standalone();
    s.on_remember(move |gallery| {
        let result = directory()
            .and_then(|root| save(&root, &preference(&root, standalone), &[u8::from(gallery)]));
        if result.is_err()
            && let Some(ui) = weak.upgrade()
        {
            ui.global::<MedalBrowserState>()
                .set_error("Could not save this view preference.".into());
        }
    });
    let weak = ui.as_weak();
    s.on_load(move |refresh| {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let s = ui.global::<MedalBrowserState>();
        if s.get_busy() {
            return;
        }
        s.set_busy(true);
        s.set_error("".into());
        let weak = ui.as_weak();
        let data = medals.clone();
        std::thread::spawn(move || {
            let gallery = !refresh
                && directory().is_ok_and(|root| {
                    osu_media::read_file(&preference(&root, standalone), 1)
                        .is_ok_and(|bytes| bytes == [1])
                });
            let result = load(refresh);
            let _ = weak.upgrade_in_event_loop(move |ui| {
                let s = ui.global::<MedalBrowserState>();
                s.set_busy(false);
                if !refresh {
                    s.set_gallery(gallery);
                }
                match result {
                    Err(message) => s.set_error(message.into()),
                    Ok(None) => (),
                    Ok(Some((snapshot, catalog))) => {
                        s.set_saved(history::saved(snapshot.updated).into());
                        let rows = snapshot.medals;
                        let mut categories: Vec<_> =
                            rows.iter().map(|m| m.category.as_str()).collect();
                        categories.sort_unstable();
                        categories.dedup();
                        if !categories.contains(&s.get_category().as_str()) {
                            s.set_category("".into());
                        }
                        s.set_categories(model(
                            std::iter::once("All categories")
                                .chain(categories)
                                .map(Into::into),
                        ));
                        s.set_total(rows.len() as i32);
                        let mut data = data.lock().unwrap_or_else(|e| e.into_inner());
                        data.medals = rows;
                        data.catalog = Some(Arc::new(catalog));
                        pictures::reset(&ui);
                        filter(&ui, &data);
                        drop(data);
                        s.invoke_picture_pass(
                            ui.get_route() == "medal-browser" && !ui.get_settings_open(),
                        );
                    }
                }
            });
        });
    });
    if ui.get_route() == "medal-browser" {
        s.invoke_load(false);
        s.invoke_player_progress(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_mode_and_hint_search_compose_with_category() {
        let mut medal = Medal {
            id: 1,
            name: "Example".into(),
            category: "Skill".into(),
            mode: "Any".into(),
            description: "Finish a Map".into(),
        };
        assert!(matches(&medal, "map", "Skill", "osu!mania"));
        assert!(!matches(&medal, "map", "Dedication", "osu!mania"));
        medal.mode = "osu!catch".into();
        assert!(!matches(&medal, "", "", "osu!mania"));
        assert!(matches(&medal, "catch", "", ""));
    }

    #[test]
    fn nearby_requires_a_current_shared_award_and_preserves_the_instant() -> Reply<()> {
        let history = History::decode(
            br#"{"id":4294967295,"updated":1700000000,"awards":[
            {"id":317,"earned":"2023-01-02T00:01:02.345+01:00"},
            {"id":500,"earned":"2023-01-02T00:01:02Z"}
        ]}"#,
            None,
        )?;
        let browser = Browser {
            history: Some(history),
            medals: [2, 317]
                .into_iter()
                .map(|id| Medal {
                    id,
                    name: format!("Badge {id}"),
                    category: "Skill".into(),
                    mode: "Any".into(),
                    description: "Hint".into(),
                })
                .collect(),
            ..Browser::default()
        };
        assert_eq!(
            nearby(&browser, 317, "Demo", "Demo", false),
            Some((
                "Badge 317".into(),
                "4294967295".into(),
                "2023-01-01T23:01:02.345+00:00".into()
            ))
        );
        assert!(nearby(&browser, 317, "Demo", "Other", false).is_none());
        assert!(nearby(&browser, 317, "Demo", "Demo", true).is_none());
        assert!(nearby(&browser, 2, "Demo", "Demo", false).is_none());
        assert!(nearby(&browser, 500, "Demo", "Demo", false).is_none());
        Ok(())
    }

    #[test]
    fn views_are_saved_separately() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?;
        save(&root, &preference(&root, false), &[1])?;
        assert_eq!(read(&preference(&root, false))?, Some(vec![1]));
        assert_eq!(read(&preference(&root, true))?, None);
        Ok(())
    }
}
