//! The shared osu! connection is touched only by an explicit refresh.
use super::{Browser, History, MedalBrowserState, Toolbox, directory, filter};
use crate::bindings::Preferences;
use chrono::Utc;
use osu_api::{OsuApi, PlayerMedals};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use slint::ComponentHandle;
use std::{
    collections::HashMap,
    fs::File,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

const LIMIT: usize = 384 * 1024;
const INVALID: &str = "Invalid medal progress. Refresh progress to try again.";
const STORAGE: &str = "Could not access saved medal progress.";
const INCOMPLETE: &str = "The player or awards did not match. Saved progress was kept.";
type Result<T> = std::result::Result<T, String>;

#[derive(Serialize, Deserialize)]
struct Progress {
    updated: u64,
    #[serde(flatten)]
    player: PlayerMedals,
}

fn path(root: &Path, name: &str) -> PathBuf {
    let key = Sha256::digest(name.to_ascii_lowercase());
    root.join(format!("medal-progress-v1-{key:x}.json"))
}

fn cached(root: &Path, name: &str) -> Result<Option<History>> {
    let bytes = match osu_media::read_file(&path(root, name), LIMIT) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) if e.kind() == ErrorKind::FileTooLarge => return Err(INVALID.into()),
        Err(_) => return Err(STORAGE.into()),
    };
    let mut progress: Progress = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
    if !progress.player.username.eq_ignore_ascii_case(name) {
        return Err(INVALID.into());
    }
    name.clone_into(&mut progress.player.username);
    progress
        .player
        .validate(name, progress.updated)
        .map_err(|_| INVALID)?;
    Ok(Some(History::decode(&bytes, None).map_err(|_| INVALID)?))
}

// Hold the cross-host lease until the UI thread has confirmed the selection and
// committed the staged file. Dropping a stale result discards its temporary file.
struct Pending {
    _lock: File,
    root: PathBuf,
    file: tempfile::NamedTempFile,
    history: History,
}

impl Pending {
    fn commit(self, name: &str) -> Result<History> {
        if !osu_media::pinned_directory(&self.root) {
            return Err(STORAGE.into());
        }
        self.file
            .persist(path(&self.root, name))
            .map_err(|_| STORAGE)?;
        Ok(self.history)
    }
}

fn prepare(
    root: PathBuf,
    name: &str,
    previous: &HashMap<u32, Arc<History>>,
    fetch: impl FnOnce() -> Result<PlayerMedals>,
) -> Result<Pending> {
    let lock_path = root.join("medal-progress.lock");
    match File::create_new(&lock_path) {
        Ok(_) => (),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
        Err(_) => return Err(STORAGE.into()),
    }
    let lock = osu_media::open_file(&lock_path).map_err(|_| STORAGE)?;
    if lock.metadata().map_err(|_| STORAGE)?.len() != 0 {
        return Err(STORAGE.into());
    }
    lock.try_lock()
        .map_err(|_| "Progress is refreshing in another window. Retry shortly.")?;
    let old = match cached(&root, name) {
        Ok(value) => value,
        Err(message) if message == INVALID => None,
        Err(error) => return Err(error),
    };
    let player = fetch()?;
    let updated = u64::try_from(Utc::now().timestamp()).map_err(|_| INVALID)?;
    player.validate(name, updated).map_err(|_| INVALID)?;
    let account = player.id.get();
    if old
        .as_ref()
        .is_some_and(|history| history.account != account)
    {
        return Err(INCOMPLETE.into());
    }
    let bytes = serde_json::to_vec(&Progress { updated, player }).map_err(|_| STORAGE)?;
    if bytes.len() > LIMIT {
        return Err(STORAGE.into());
    }
    let mut history = History::decode(&bytes, old.as_ref()).map_err(|_| INCOMPLETE)?;
    if let Some(prior) = previous.get(&account) {
        let compared = History::decode(&bytes, Some(prior)).map_err(|_| INCOMPLETE)?;
        if old
            .as_ref()
            .is_none_or(|disk| disk.updated <= prior.updated)
        {
            history = compared;
        }
    }
    if !osu_media::pinned_directory(&root) {
        return Err(STORAGE.into());
    }
    let mut file = tempfile::NamedTempFile::new_in(&root).map_err(|_| STORAGE)?;
    file.write_all(&bytes).map_err(|_| STORAGE)?;
    file.as_file().sync_all().map_err(|_| STORAGE)?;
    Ok(Pending {
        _lock: lock,
        root,
        file,
        history,
    })
}

enum Update {
    Cached(Option<History>),
    Fresh(Pending),
}

pub(super) fn connect(ui: &Toolbox, data: Arc<Mutex<Browser>>) {
    let state = ui.global::<MedalBrowserState>();
    let weak = ui.as_weak();
    state.on_settings(move || {
        if let Some(ui) = weak.upgrade() {
            ui.set_settings_open(true);
        }
    });
    let weak = ui.as_weak();
    let generation = Arc::new(AtomicU64::new(0));
    state.on_player_progress(move |refresh| {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        let s = ui.global::<MedalBrowserState>();
        let name = ui.global::<Preferences>().get_username().to_string();
        let changed = s.get_player().as_str() != name.as_str();
        if !changed && (s.get_updating() || !refresh) {
            return;
        }
        let ticket = generation.fetch_add(1, Ordering::Relaxed) + 1;
        s.set_progress_error("".into());
        if changed {
            s.set_player(name.as_str().into());
            s.set_imported(false);
            s.set_status(0);
            s.set_order(0);
            let mut browser = data.lock().unwrap_or_else(|e| e.into_inner());
            browser.history = None;
            filter(&ui, &browser);
        }
        s.set_updating(!name.is_empty());
        if name.is_empty() {
            return;
        }
        let generation = generation.clone();
        let weak = ui.as_weak();
        let data = data.clone();
        let previous = data
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .baselines
            .clone();
        std::thread::spawn(move || {
            let result = (|| -> Result<Update> {
                let root = directory().map_err(|_| STORAGE)?;
                if !refresh || changed {
                    return cached(&root, &name).map(Update::Cached);
                }
                prepare(root, &name, &previous, || {
                    OsuApi::default()
                        .user_medals(&name, || generation.load(Ordering::Relaxed) != ticket)
                        .map_err(|error| error.to_string())
                })
                .map(Update::Fresh)
            })();
            let _ = weak.upgrade_in_event_loop(move |ui| {
                if generation.load(Ordering::Relaxed) != ticket {
                    return;
                }
                let s = ui.global::<MedalBrowserState>();
                s.set_updating(false);
                if ui.global::<Preferences>().get_username().as_str() != name.as_str() {
                    s.invoke_player_progress(false);
                    return;
                }
                let result = result.and_then(|update| match update {
                    Update::Fresh(pending) => pending.commit(&name).map(Some),
                    Update::Cached(history) => Ok(history),
                });
                match result {
                    Err(error) => s.set_progress_error(error.into()),
                    Ok(history) => {
                        let mut browser = data.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(h) = &history
                            && browser.baselines.get(&h.account).is_none_or(|old| {
                                old.updated <= h.updated
                                    && old.awards.keys().all(|id| h.awards.contains_key(id))
                            })
                        {
                            browser.baselines.insert(h.account, Arc::new(h.clone()));
                        }
                        if s.get_imported() {
                            s.set_status(0);
                            s.set_order(0);
                        }
                        s.set_imported(false);
                        browser.history = history;
                        filter(&ui, &browser);
                    }
                }
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(name: &str, id: u32, awards: &[u32]) -> Result<PlayerMedals> {
        serde_json::from_value(serde_json::json!({
            "id":id, "username":name,
            "awards": awards.iter().map(|id| serde_json::json!({
                "id":id,"earned":"2020-06-03T18:30:00Z"
            })).collect::<Vec<_>>()
        }))
        .map_err(|e| e.to_string())
    }

    #[test]
    fn failed_refresh_and_abandoned_commit_keep_last_good_snapshot()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?;
        let prior = HashMap::new();
        let name = "Example";
        assert!(cached(&root, name)?.is_none());
        prepare(root.clone(), name, &prior, || player(name, 8, &[3]))?.commit(name)?;
        let before = std::fs::read(path(&root, name))?;
        assert!(prepare(root.clone(), name, &prior, || player(name, 8, &[])).is_err());
        assert!(prepare(root.clone(), name, &prior, || player(name, 9, &[3])).is_err());
        assert!(prepare(root.clone(), name, &prior, || player("Other", 8, &[3])).is_err());
        assert!(prepare(root.clone(), name, &prior, || Err("offline".into())).is_err());
        let staged = prepare(root.clone(), name, &prior, || player(name, 8, &[3, 4]))?;
        assert!(prepare(root.clone(), name, &prior, || player(name, 8, &[3, 4])).is_err());
        drop(staged);
        assert_eq!(before, std::fs::read(path(&root, name))?);
        let saved = cached(&root, "EXAMPLE")?.ok_or("missing progress")?;
        assert!(saved.includes(1, 3));
        assert!(saved.includes(2, 4));
        assert!(cached(&root, "Other")?.is_none());
        Ok(())
    }

    #[test]
    fn same_account_rename_compares_against_zero_and_preserves_known_ids()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().canonicalize()?;
        let mut prior = HashMap::new();
        let initial = prepare(root.clone(), "Example", &prior, || {
            player("Example", 8, &[])
        })?
        .commit("Example")?;
        assert!(initial.awards.is_empty());
        prior.insert(initial.account, Arc::new(initial));
        let renamed = prepare(root.clone(), "Another", &prior, || {
            player("Another", 8, &[1])
        })?
        .commit("Another")?;
        assert!(renamed.includes(3, 1));
        prior.insert(renamed.account, Arc::new(renamed));
        assert!(
            prepare(root.clone(), "Renamed", &prior, || player(
                "Renamed",
                8,
                &[]
            ))
            .is_err()
        );
        let other = prepare(root, "Other", &prior, || player("Other", 9, &[1]))?.commit("Other")?;
        assert!(other.added.is_empty());
        Ok(())
    }
}
