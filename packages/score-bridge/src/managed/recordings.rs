//! Replay Manager commands. Only native inventory entries can become playback sources.
use super::{Managed, Reply, STORAGE, blocking, safe_error, viewer};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use tauri::{Manager, Window, ipc::Response};

use score_engine::{Profile, RecordingInventory, RecordingScan};

struct Pending {
    token: String,
    owner: Arc<Profile>,
    scan: RecordingScan,
}

#[derive(Default)]
struct Active {
    cancel: Arc<AtomicBool>,
    pending: Option<Pending>,
}

#[derive(Default)]
pub(super) struct Scans {
    active: Mutex<Active>,
    reader: Mutex<()>,
    sequence: AtomicU64,
}

impl Scans {
    fn start(&self, cursor: Option<String>) -> Reply<(Arc<AtomicBool>, Option<Pending>)> {
        let mut active = self.active.lock().map_err(|_| STORAGE)?;
        if let Some(token) = cursor {
            if active.pending.as_ref().is_none_or(|p| p.token != token) {
                return Err("Recording search expired. Refresh and try again.");
            }
        } else {
            active.cancel.store(true, Ordering::Relaxed);
            let previous = std::mem::take(&mut *active);
            let next = active.cancel.clone();
            drop(active);
            if previous.pending.is_some() {
                tauri::async_runtime::spawn_blocking(move || drop(previous));
            }
            return Ok((next, None));
        }
        Ok((active.cancel.clone(), active.pending.take()))
    }
}

#[derive(serde::Serialize)]
struct Batch {
    #[serde(flatten)]
    page: RecordingInventory,
    next: Option<String>,
}

fn check_id(value: &str) -> Reply<()> {
    if value.len() == 64
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    {
        Ok(())
    } else {
        Err("Invalid recording selection.")
    }
}

/// Continue one native scan. The single-use cursor never contains a filesystem path.
///
/// # Errors
/// Returns a safe message when cancelled, busy or unable to read the library.
#[tauri::command]
pub async fn replay_manager_inventory(
    window: Window,
    refresh: bool,
    cursor: Option<String>,
) -> Reply<Response> {
    let (cancel, pending) = window.state::<Managed>().recordings.start(cursor)?;
    blocking(window, move |state, window| {
        let scans = &state.recordings;
        let _guard = scans.reader.lock().map_err(|_| STORAGE)?;
        if cancel.load(Ordering::Relaxed) {
            return Err("Replay scan cancelled.");
        }
        let home = window.path().app_local_data_dir().map_err(|_| STORAGE)?;
        let profile = viewer::search_profile(state, &home)?;
        let mut scan = if let Some(pending) = pending {
            if !Arc::ptr_eq(&pending.owner, &profile) {
                return Err("Replay library changed. Refresh and try again.");
            }
            pending.scan
        } else {
            if refresh {
                profile
                    .refresh_replay_search()
                    .map_err(safe_error(STORAGE))?;
            }
            profile
                .recording_inventory(&cancel)
                .map_err(safe_error(STORAGE))?
        };
        let page = scan.batch(&profile, &cancel).map_err(safe_error(STORAGE))?;
        let next = page
            .indexing
            .then(|| scans.sequence.fetch_add(1, Ordering::Relaxed).to_string());
        let response = viewer::json(&Batch {
            page,
            next: next.clone(),
        })?;
        let mut active = scans.active.lock().map_err(|_| STORAGE)?;
        if !Arc::ptr_eq(&active.cancel, &cancel) || cancel.load(Ordering::Relaxed) {
            return Err("Replay scan cancelled.");
        }
        if let Some(token) = next {
            active.pending = Some(Pending {
                token,
                owner: profile,
                scan,
            });
        } else {
            // The reader lock serializes publishers. Core checks cancellation
            // under the grants lock after the last filesystem and SQL checks.
            drop(active);
            scan.publish(&profile, &cancel)
                .map_err(safe_error(STORAGE))?;
        }
        Ok(response)
    })
    .await
}

/// Stop only the Manager scan, leaving Viewer and shared history intact.
///
/// # Errors
/// Fails if the cancellation state is unavailable.
#[tauri::command]
pub fn replay_manager_cancel(window: Window) -> Reply<()> {
    window.state::<Managed>().recordings.start(None).map(|_| ())
}

/// Change a shared favorite against the last observed revision.
///
/// # Errors
/// Rejects stale edits and unknown or invalid selections.
#[tauri::command]
pub async fn replay_manager_favorite(
    window: Window,
    key: String,
    value: bool,
    revision: String,
) -> Reply<String> {
    check_id(&key)?;
    if revision.len() > 20 || revision.parse::<u64>().is_err() {
        return Err("Refresh recordings and try again.");
    }
    blocking(window, move |state, window| {
        let home = window.path().app_local_data_dir().map_err(|_| STORAGE)?;
        viewer::search_profile(state, &home)?
            .set_recording_favorite(&key, value, &revision)
            .map_err(|e| match e {
                score_engine::Error::Busy => {
                    "Favorites changed or are busy. Refresh recordings and try again."
                }
                other => safe_error(
                    "Could not save the favorite. Refresh recordings and try again.",
                )(other),
            })
    })
    .await
}

/// Read shared recording lists or apply one revision-checked batch.
///
/// # Errors
/// Rejects unknown selections, conflicting revisions and unavailable storage.
#[tauri::command]
pub async fn replay_manager_lists(
    window: Window,
    revision: Option<String>,
    edit: Option<score_engine::RecordingListEdit>,
) -> Reply<Response> {
    if revision.is_some() != edit.is_some() || revision.as_ref().is_some_and(|r| r.len() > 19) {
        return Err("Invalid list request.");
    }
    blocking(window, move |state, window| {
        let home = window.path().app_local_data_dir().map_err(|_| STORAGE)?;
        let lists = viewer::search_profile(state, &home)?
            .recording_lists(revision.as_deref().zip(edit))
            .map_err(|err| match err {
                score_engine::Error::Busy => "Lists changed. Reload lists.",
                _ => "Could not access recording lists.",
            })?;
        viewer::json(&lists)
    })
    .await
}

/// Revalidate the chosen copy before entering the normal Viewer pipeline.
///
/// # Errors
/// Rejects stale or changed files without attempting a different source.
#[tauri::command]
pub async fn replay_manager_open(window: Window, key: String, copy: String) -> Reply<Response> {
    check_id(&key)?;
    check_id(&copy)?;
    viewer::open(window, viewer::Source::ManagedCopy(key, copy), Some(false)).await
}
