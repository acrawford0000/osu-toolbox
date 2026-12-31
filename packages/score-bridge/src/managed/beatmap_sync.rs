//! Window session for read-only beatmap comparison. Only opaque IDs cross IPC.
use super::{Managed, Reply, media_library};
use score_engine::catalog::sync::{Inventory, Page, Query, Report, Summary};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use tauri::{Manager, Window};

const STALE: &str = "The comparison is out of date. Check both installations and compare again.";
const STOPPED: &str = "Canceled. Previous results are unchanged.";

#[derive(Default)]
pub(super) struct Session {
    worker: Mutex<()>,
    cancel: AtomicUsize,
    done: AtomicUsize,
    total: AtomicUsize,
    report: Mutex<(usize, Option<Arc<Report>>)>,
}

impl Session {
    fn get(&self, run: usize) -> Reply<Arc<Report>> {
        let slot = self.report.lock().map_err(|_| STALE)?;
        if slot.0 != run {
            return Err(STALE);
        }
        slot.1.clone().ok_or(STALE)
    }
}

/// Revalidate installation grants without starting a scan.
/// # Errors
/// Returns a path-free error on storage failure.
#[tauri::command]
pub async fn sync_state(window: Window) -> Reply<Inventory> {
    media_library(window, |p, _, _| {
        p.sync_inventory()
            .map_err(|_| "Could not read the library. Check Global Settings and try again.")
    })
    .await
}

enum Job {
    Compare(String, String, String),
    Check(usize, bool),
}
async fn run_job(window: Window, job: Job) -> Reply<Summary> {
    let generation = window
        .state::<Managed>()
        .beatmap_sync
        .cancel
        .load(Ordering::Relaxed);
    media_library(window, move |p, state, _| {
        let s = &state.beatmap_sync;
        let _guard = s
            .worker
            .try_lock()
            .map_err(|_| "Another comparison is still running.")?;
        let canceled = || s.cancel.load(Ordering::Relaxed) != generation;
        let progress = |done, total| {
            s.done.store(done, Ordering::Relaxed);
            s.total.store(total, Ordering::Relaxed);
            !canceled()
        };
        if !progress(0, 0) {
            return Err(STOPPED);
        }
        let result = match job {
            Job::Compare(token, stable, lazer) => {
                p.compare_beatmaps(&token, &stable, &lazer, progress)
            }
            Job::Check(run, retry) => p.check_sync_files(s.get(run)?.as_ref(), retry, progress),
        };
        if canceled() {
            return Err(STOPPED);
        }
        let report = result.map_err(
            |_| "Could not finish the comparison. Check library coverage and limits, then retry.",
        )?;
        let mut slot = s.report.lock().map_err(|_| STALE)?;
        let next = slot.0.wrapping_add(1);
        let summary = report.summary(next);
        p.validate_sync(&report).map_err(|_| STALE)?;
        if canceled() {
            return Err(STOPPED);
        }
        *slot = (next, Some(Arc::new(report)));
        Ok(summary)
    })
    .await
}

/// Compare two installed libraries using a single published generation.
/// # Errors
/// Returns a safe failure for invalid requests, cancellation or unavailable sources.
#[tauri::command]
pub async fn sync_compare(
    window: Window,
    token: String,
    stable: String,
    lazer: String,
) -> Reply<Summary> {
    if token.len() > 128 || stable.len() > 128 || lazer.len() > 128 {
        return Err(STALE);
    }
    run_job(window, Job::Compare(token, stable, lazer)).await
}

/// Check file estimates or retry failed estimates only.
/// # Errors
/// Rejects stale reports and concurrent or canceled jobs.
#[tauri::command]
pub async fn sync_check(window: Window, run: usize, retry: bool) -> Reply<Summary> {
    run_job(window, Job::Check(run, retry)).await
}

/// Return a bounded, filtered comparison page.
/// # Errors
/// Rejects stale reports and invalid filters.
#[tauri::command]
pub async fn sync_page(window: Window, query: Query) -> Reply<Page> {
    media_library(window, move |p, state, _| {
        let s = &state.beatmap_sync;
        let report = s.get(query.run)?;
        let page = report
            .page(&query)
            .map_err(|_| "Narrow the search or reduce the page size.")?;
        p.validate_sync(&report).map_err(|_| STALE)?;
        s.get(query.run)?;
        Ok(page)
    })
    .await
}

/// Counts for the active operation.
#[tauri::command]
pub fn sync_progress(state: tauri::State<'_, Managed>) -> (usize, usize) {
    let s = &state.beatmap_sync;
    (
        s.done.load(Ordering::Relaxed),
        s.total.load(Ordering::Relaxed),
    )
}

/// Cancel the comparison without interrupting other apps.
#[tauri::command]
pub fn sync_cancel(state: tauri::State<'_, Managed>) {
    state.beatmap_sync.cancel.fetch_add(1, Ordering::Relaxed);
}
