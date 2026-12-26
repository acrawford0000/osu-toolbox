//! Session-local audit reports. Never send file references or OS errors.
use super::{Managed, Reply, media_library, safe_error};
use score_engine::catalog::audit::{Inventory, Page, Query, Report, Summary};
use serde::Serialize;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use tauri::{Manager, Window};

const STALE: &str = "The library changed or is unavailable. Reload to check the current folders.";
const FAILED: &str = "Could not check these files. Check folder access and try again.";
const STOPPED: &str = "Check canceled. Previous results are unchanged.";

#[derive(Default)]
pub(super) struct Session {
    worker: Mutex<()>,
    cancel: AtomicUsize,
    done: AtomicUsize,
    total: AtomicUsize,
    report: Mutex<(usize, Option<Arc<Report>>)>,
}
/// Current folder aliases and valid report, if any.
#[derive(Serialize)]
pub struct State {
    #[serde(flatten)]
    inventory: Inventory,
    report: Option<Summary>,
}

/// Revalidate the last result when entering or returning to the app.
/// # Errors
/// Returns a safe storage error.
#[tauri::command]
pub async fn auditor_state(window: Window) -> Reply<State> {
    media_library(window, |p, state, _| {
        let inventory = p.audit_inventory().map_err(safe_error(STALE))?;
        let mut slot = state.auditor.report.lock().map_err(|_| STALE)?;
        if let Some(r) = &slot.1 {
            match p.validate_audit(r) {
                Ok(()) => {}
                Err(score_engine::Error::Unmanaged) => slot.1 = None,
                Err(error) => return Err(safe_error(STALE)(error)),
            }
        }
        let report = slot.1.as_ref().map(|r| r.summary(slot.0));
        Ok(State { inventory, report })
    })
    .await
}

/// Check a snapshot or retry observations in the previous report.
/// # Errors
/// Rejects concurrent jobs, stale reports, failures or cancellation.
#[tauri::command]
pub async fn auditor_check(
    window: Window,
    token: String,
    scope: String,
    target: String,
    run: usize,
) -> Reply<Summary> {
    let generation = window
        .state::<Managed>()
        .auditor
        .cancel
        .load(Ordering::Relaxed);
    media_library(window, move |p, state, _| {
        let s = &state.auditor;
        let _guard = s
            .worker
            .try_lock()
            .map_err(|_| "Another file check is running.")?;
        let prior = if target.is_empty() {
            None
        } else {
            let slot = s.report.lock().map_err(|_| STALE)?;
            if slot.0 != run {
                return Err(STALE);
            }
            Some(slot.1.clone().ok_or(STALE)?)
        };
        let canceled = || s.cancel.load(Ordering::Relaxed) != generation;
        let result = p.audit_beatmaps(
            &token,
            &scope,
            prior.as_deref().map(|r| (r, target.as_str())),
            |done, total| {
                s.done.store(done, Ordering::Relaxed);
                s.total.store(total, Ordering::Relaxed);
                !canceled()
            },
        );
        if canceled() {
            return Err(STOPPED);
        }
        let report = result.map_err(safe_error(FAILED))?;
        let mut slot = s.report.lock().map_err(|_| FAILED)?;
        p.validate_audit(&report).map_err(safe_error(STALE))?;
        if canceled() {
            return Err(STOPPED);
        }
        slot.0 = slot.0.wrapping_add(1);
        let summary = report.summary(slot.0);
        slot.1 = Some(Arc::new(report));
        Ok(summary)
    })
    .await
}

/// Get filtered findings from one still-authorized check.
/// # Errors
/// Rejects stale or invalid queries.
#[tauri::command]
pub async fn auditor_page(window: Window, query: Query) -> Reply<Page> {
    media_library(window, move |p, state, _| {
        let slot = state.auditor.report.lock().map_err(|_| STALE)?;
        if slot.0 != query.run {
            return Err(STALE);
        }
        let report = slot.1.as_ref().ok_or(STALE)?;
        let page = report.page(&query).map_err(safe_error(FAILED))?;
        p.validate_audit(report).map_err(safe_error(STALE))?;
        Ok(page)
    })
    .await
}

/// Observe the check without blocking on the worker.
#[tauri::command]
pub fn auditor_progress(state: tauri::State<'_, Managed>) -> (usize, usize) {
    let s = &state.auditor;
    (
        s.done.load(Ordering::Relaxed),
        s.total.load(Ordering::Relaxed),
    )
}

/// Stop the auditor without interrupting another app.
#[tauri::command]
pub fn auditor_cancel(state: tauri::State<'_, Managed>) {
    state.auditor.cancel.fetch_add(1, Ordering::Relaxed);
}
