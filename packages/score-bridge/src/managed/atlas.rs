//! Catalog-only commands. Dynamic errors and paths stay inside Rust.
use super::{Managed, Reply, media_library, safe_error, verifier};
use score_engine::{
    BeatmapRefresh, MusicReport,
    catalog::{AtlasFilter, Beatmap, BeatmapDetails, DifficultySet},
};
use std::{
    sync::{Arc, LazyLock, atomic::Ordering},
    time::{Duration, Instant},
};
use tauri::{
    Manager, Window,
    async_runtime::Mutex,
    ipc::{Channel, Response},
};

const READ: &str =
    "The beatmap catalog changed or could not be read. Reopen Beatmap Explorer to reload it.";
const JOB: &str = "Could not update beatmaps. Check your game folders and try again.";
static DETAIL_WORKER: LazyLock<Arc<Mutex<()>>> = LazyLock::new(|| Arc::new(Mutex::new(())));

/// Read the current atlas with no score history or file scan.
/// # Errors
/// Returns a safe catalog error.
#[tauri::command]
pub async fn beatmap_atlas(window: Window) -> Reply<Response> {
    media_library(window, |p, _, _| {
        p.beatmap_atlas()
            .map(Response::new)
            .map_err(safe_error(READ))
    })
    .await
}

/// Get search masks for a single atlas generation.
/// # Errors
/// Rejects stale snapshots and malformed scopes.
#[tauri::command]
pub async fn beatmap_matches(window: Window, token: String, query: AtlasFilter) -> Reply<Response> {
    media_library(window, move |p, _, _| {
        p.beatmap_matches(&token, &query)
            .map(Response::new)
            .map_err(safe_error(READ))
    })
    .await
}

/// Read a bounded page of display records.
/// # Errors
/// Rejects invalid revisions and stale snapshots.
#[tauri::command]
pub async fn beatmap_rows(window: Window, token: String, ids: Vec<String>) -> Reply<Vec<Beatmap>> {
    media_library(window, move |p, _, _| {
        p.beatmap_rows(&token, &ids).map_err(safe_error(READ))
    })
    .await
}

/// Inspect siblings from a single authorized local set.
/// # Errors
/// Rejects invalid revisions and stale snapshots.
#[tauri::command]
pub async fn beatmap_set(
    window: Window,
    token: String,
    id: String,
    installation: String,
    offset: usize,
) -> Reply<DifficultySet> {
    media_library(window, move |p, _, _| {
        p.difficulty_set(&token, &id, &installation, offset)
            .map_err(safe_error(READ))
    })
    .await
}

/// Read a single bounded and validated JPEG or PNG.
/// # Errors
/// Rejects changed grants or unexpected media.
#[tauri::command]
pub async fn beatmap_cover(window: Window, id: String) -> Reply<Response> {
    media_library(window, move |p, state, _| {
        let _read = state.media.lock().map_err(|_| READ)?;
        let cover = p
            .beatmap_cover(&id)
            .map_err(safe_error(READ))?
            .filter(|b| verifier::image_type(b).is_some());
        Ok(Response::new(cover.unwrap_or_default()))
    })
    .await
}

/// Read up to one batch of visible difficulty previews.
/// # Errors
/// Rejects invalid revisions and unavailable library access.
#[tauri::command]
pub async fn beatmap_card_details(
    window: Window,
    revisions: Vec<String>,
) -> Reply<Vec<Option<BeatmapDetails>>> {
    if revisions.len() > 16 {
        return Err(READ);
    }
    let slot = DETAIL_WORKER.clone().lock_owned().await;
    media_library(window, move |profile, _, _| {
        let _slot = slot;
        profile
            .beatmap_card_details(&revisions)
            .map_err(safe_error(READ))
    })
    .await
}

/// Inspect a verified local difficulty and estimate its no-mod SS PP.
/// # Errors
/// Reports invalid revisions and unavailable storage.
#[tauri::command]
pub async fn beatmap_details(window: Window, revision: String) -> Reply<Option<BeatmapDetails>> {
    // Wait on the async runtime instead of parking a blocking thread while
    // someone moves between difficulties faster than we can calculate.
    let slot = DETAIL_WORKER.clone().lock_owned().await;
    media_library(window, move |profile, _, _| {
        let _slot = slot;
        profile.beatmap_details(&revision).map_err(safe_error(
            "Could not read this difficulty. Try again in a moment.",
        ))
    })
    .await
}

/// Explicit, cancellable indexing of native difficulty or gameplay tags.
/// # Errors
/// Rejects an unavailable catalog or conflicting writer.
#[tauri::command]
pub async fn beatmap_analyze(
    window: Window,
    events: Channel<(usize, usize)>,
    difficulty: Option<bool>,
) -> Reply<bool> {
    let generation = window
        .state::<Managed>()
        .atlas_cancel
        .load(Ordering::Relaxed);
    media_library(window, move |p, state, _| {
        let mut last = None::<Instant>;
        let progress = |done, total| {
            if generation != state.atlas_cancel.load(Ordering::Relaxed) {
                return true;
            }
            if done == total || last.is_none_or(|s| s.elapsed() >= Duration::from_millis(150)) {
                last = Some(Instant::now());
                return events.send((done, total)).is_err();
            }
            false
        };
        if difficulty == Some(true) {
            p.index_beatmap_details(progress)
        } else {
            p.analyze_beatmaps(progress)
        }
        .map_err(safe_error(JOB))
    })
    .await
}

/// Explicitly refresh installed maps, collections and songs without a score scan.
/// # Errors
/// Reports unavailable storage and writer conflicts.
#[tauri::command]
pub async fn beatmap_refresh(window: Window) -> Reply<MusicReport> {
    let generation = window
        .state::<Managed>()
        .atlas_cancel
        .load(Ordering::Relaxed);
    const FAILURE: &str = "Refresh failed. Check that your game folders and client.realm are readable. Your last published library is unchanged.";
    media_library(window, move |p, state, _| {
        let job = Arc::new(BeatmapRefresh::default());
        {
            let mut active = state.atlas_refresh.lock().map_err(|_| JOB)?;
            if active.is_some() {
                return Err("A beatmap refresh is already in progress.");
            }
            *active = Some(job.clone());
        }
        if generation != state.atlas_cancel.load(Ordering::Relaxed) {
            job.cancel();
        }
        let result = p.refresh_beatmaps_with(&job);
        *state.atlas_refresh.lock().map_err(|_| JOB)? = None;
        if result.is_err() && job.is_cancelled() {
            return Err("Refresh stopped. The last published library is unchanged.");
        }
        result.map_err(safe_error(FAILURE))
    })
    .await
}

/// Read indexing progress without waiting for the worker thread.
#[tauri::command]
pub fn beatmap_progress(state: tauri::State<'_, Managed>) -> Option<(String, usize, usize)> {
    state
        .atlas_refresh
        .lock()
        .ok()?
        .as_ref()
        .map(|job| job.progress())
}

/// Cancel this window's atlas operation, independent of Score Explorer.
#[tauri::command]
pub fn beatmap_cancel(state: tauri::State<'_, Managed>) {
    state.atlas_cancel.fetch_add(1, Ordering::Relaxed);
    if let Ok(active) = state.atlas_refresh.lock()
        && let Some(job) = active.as_ref()
    {
        job.cancel();
    }
}
