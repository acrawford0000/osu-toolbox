//! Main-window operations for private, offline mapping copies.
use super::{STORAGE, blocking, shared_home};
use score_engine::mapping::{Request, Response};
use std::sync::atomic::{AtomicUsize, Ordering};
use tauri::{Manager, Window};

static ACTIVE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
static CANCEL: AtomicUsize = AtomicUsize::new(0);

/// Perform one bounded mapping task on the native library worker.
///
/// # Errors
/// Rejects concurrent work, non-main windows, invalid input and stale versions.
#[tauri::command]
pub async fn mapping_tools(window: Window, request: Request) -> Result<Response, String> {
    if window.label() != "main" {
        return Err("Use Mapping tools in the main window.".into());
    }
    let permit = ACTIVE
        .try_acquire()
        .map_err(|_| "A mapping operation is still running. Try again.")?;
    let generation = CANCEL.load(Ordering::Acquire);
    let interruptible = matches!(request, Request::Preview { .. } | Request::Validate { .. });
    blocking(window, move |_, window| {
        let home = shared_home(&window.path().app_local_data_dir().map_err(|_| STORAGE)?);
        let _permit = permit;
        Ok(score_engine::mapping::execute(&home, request, || {
            interruptible && CANCEL.load(Ordering::Acquire) != generation
        }))
    })
    .await
    .map_err(str::to_owned)?
    .map_err(|e| e.to_string())
}

/// Stop the active read-only preview or validation, never an apply.
#[tauri::command]
pub fn mapping_cancel(window: Window) {
    if window.label() == "main" {
        CANCEL.fetch_add(1, Ordering::AcqRel);
    }
}
