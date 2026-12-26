//! Replay Manager commands. Only native inventory entries can become playback sources.
use super::{Managed, Reply, STORAGE, blocking, safe_error, viewer};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use tauri::{Manager, Window, ipc::Response};

#[derive(Default)]
pub(super) struct Scans {
    active: Mutex<Option<Arc<AtomicBool>>>,
    reader: Mutex<()>,
}
impl Scans {
    fn replace(&self, scan: Option<Arc<AtomicBool>>) -> Reply<()> {
        let mut slot = self.active.lock().map_err(|_| STORAGE)?;
        if let Some(old) = std::mem::replace(&mut *slot, scan) {
            old.store(true, Ordering::Relaxed);
        }
        Ok(())
    }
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

/// Read an immutable snapshot. Refresh never imports scores.
///
/// # Errors
/// Returns a safe message when cancelled, busy or unable to read the library.
#[tauri::command]
pub async fn replay_manager_inventory(window: Window, refresh: bool) -> Reply<Response> {
    let cancel = Arc::new(AtomicBool::new(false));
    window
        .state::<Managed>()
        .recordings
        .replace(Some(cancel.clone()))?;
    blocking(window, move |state, window| {
        let _guard = state.recordings.reader.lock().map_err(|_| STORAGE)?;
        if cancel.load(Ordering::Relaxed) {
            return Err("Replay scan cancelled.");
        }
        let home = window.path().app_local_data_dir().map_err(|_| STORAGE)?;
        let profile = viewer::search_profile(state, &home)?;
        if refresh {
            profile
                .refresh_replay_search()
                .map_err(safe_error(STORAGE))?;
        }
        let rows = profile
            .recording_inventory(&cancel)
            .map_err(safe_error(STORAGE))?;
        if cancel.load(Ordering::Relaxed) {
            return Err("Replay scan cancelled.");
        }
        viewer::json(&rows)
    })
    .await
}

/// Stop only the Manager scan, leaving Viewer and shared history intact.
///
/// # Errors
/// Fails if the cancellation state is unavailable.
#[tauri::command]
pub fn replay_manager_cancel(window: Window) -> Reply<()> {
    window.state::<Managed>().recordings.replace(None)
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
