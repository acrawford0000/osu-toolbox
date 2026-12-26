//! The collection editor never accepts a filesystem path or a game write target.
use super::{Managed, Reply, media_library, safe_error};
use score_engine::{
    Error,
    collection_copies::{Copy, Map, Page, Version},
};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{Manager, Window, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

#[derive(Default)]
pub(super) struct Guard {
    lease: std::sync::Mutex<Option<tokio::sync::RwLockReadGuard<'static, ()>>>,
    asking: AtomicBool,
}

impl Guard {
    fn set(&self, dirty: bool) -> Reply<()> {
        let mut lease = self
            .lease
            .lock()
            .map_err(|_| "Could not protect the collection draft.")?;
        if dirty {
            if lease.is_none() {
                *lease = Some(toolbox_storage::work()?);
            }
        } else {
            *lease = None;
        }
        Ok(())
    }

    fn active(&self) -> bool {
        self.lease.lock().is_ok_and(|lease| lease.is_some())
    }
}

/// An explicit operation on the main window's local copies.
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
pub enum Request {
    /// Manage the window’s draft protection.
    Guard {
        /// Whether any draft has unsaved changes.
        dirty: bool,
    },
    /// List current local versions.
    List,
    /// Read one ordered game page.
    Page {
        /// Opaque identity of the selected collection or local copy.
        id: String,
        /// Pinned game collection revision.
        revision: String,
        /// Zero-based occurrence offset.
        offset: u32,
    },
    /// Resolve exact installed revisions.
    Maps {
        /// Prefer the installation from the original collection.
        source: String,
        /// Exact difficulty revisions in requested order.
        hashes: Vec<String>,
    },
    /// List local versions for one copy.
    History {
        /// Opaque identity of the selected collection or local copy.
        id: String,
    },
    /// Verify and read an immutable snapshot.
    Read {
        /// Opaque identity of the selected collection or local copy.
        id: String,
        /// Immutable snapshot number.
        version: u32,
    },
    /// Copy the pinned source to local storage.
    Create {
        /// Opaque identity of the selected collection or local copy.
        id: String,
        /// Pinned game collection revision.
        revision: String,
        /// Local copy name.
        name: String,
    },
    /// Back up and replace a verified head.
    Save {
        /// Opaque identity of the selected collection or local copy.
        id: String,
        /// Saved head number used for the preview.
        expected: u32,
        /// Local copy name.
        name: String,
        /// Exact difficulty revisions in requested order.
        hashes: Vec<String>,
    },
    /// Reinstate a snapshot as a new version.
    Restore {
        /// Opaque identity of the selected collection or local copy.
        id: String,
        /// Saved head number used for the preview.
        expected: u32,
        /// Immutable snapshot number.
        version: u32,
    },
}

/// Only display metadata and ordered revisions cross the bridge.
#[derive(Serialize)]
#[serde(untagged)]
pub enum Output {
    /// Manage the window’s draft protection.
    Guard,
    /// Local version descriptors.
    Versions(Vec<Version>),
    /// Ordered game memberships.
    Entries(Page),
    /// Resolve exact installed revisions.
    Maps(Vec<Map>),
    /// Verified local snapshot.
    Saved(Copy),
}

fn failure(error: Error) -> &'static str {
    if let Error::Operation(detail) = &error {
        for message in [
            "Collection changed. Reload before saving.",
            "Collection backup verification failed.",
            "Collection source changed. Refresh and preview again.",
        ] {
            if detail == message {
                return message;
            }
        }
    }
    safe_error("Could not complete the collection operation. Check local storage and retry.")(error)
}

/// Read a pinned source or inspect and advance an app-owned version.
/// # Errors
/// Refuses secondary windows, stale data and failed backup checks.
#[tauri::command]
pub async fn collection_manager(window: Window, request: Request) -> Reply<Output> {
    if window.label() != "main" {
        return Err("Open Collection Manager in the main window.");
    }
    if let Request::Guard { dirty } = request {
        window.state::<Managed>().copies.set(dirty)?;
        return Ok(Output::Guard);
    }
    media_library(window, move |p, _, _| {
        match request {
            Request::Guard { .. } => Ok(Output::Guard),
            Request::List => p.collection_copies().map(Output::Versions),
            Request::Page {
                id,
                revision,
                offset,
            } => p
                .collection_page(&id, &revision, offset, 500)
                .map(Output::Entries),
            Request::Maps { hashes, source } => {
                p.collection_maps(&hashes, &source).map(Output::Maps)
            }
            Request::History { id } => p.collection_history(&id).map(Output::Versions),
            Request::Read { id, version } => p.collection_copy(&id, version).map(Output::Saved),
            Request::Create { id, revision, name } => p
                .create_collection_copy(&id, &revision, &name)
                .map(Output::Saved),
            Request::Save {
                id,
                expected,
                name,
                hashes,
            } => p
                .save_collection_copy(&id, expected, &name, &hashes)
                .map(Output::Saved),
            Request::Restore {
                id,
                expected,
                version,
            } => p
                .restore_collection_copy(&id, expected, version)
                .map(Output::Saved),
        }
        .map_err(failure)
    })
    .await
}

/// Protect drafts even when the player has returned to the launcher.
pub fn guard_close(window: &Window, event: &WindowEvent) {
    let WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    let Some(state) = window.try_state::<Managed>() else {
        return;
    };
    if window.label() != "main" || !state.copies.active() {
        return;
    }
    api.prevent_close();
    if state.copies.asking.swap(true, Ordering::AcqRel) {
        return;
    }
    let target = window.clone();
    window
        .dialog()
        .message("Discard unsaved Collection Manager edits and close this window?")
        .title("Unsaved collection edits")
        .buttons(MessageDialogButtons::YesNo)
        .parent(window)
        .show(move |discard| {
            let state = target.state::<Managed>();
            state.copies.asking.store(false, Ordering::Release);
            if discard {
                let _ = state.copies.set(false);
                let _ = target.close();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::Guard;
    use toolbox_storage::ACTIVITY;

    #[test]
    fn hidden_dirty_copy_blocks_exclusive_install_until_release() {
        let guard = Guard::default();
        guard.set(true).expect("protect draft");
        guard.set(true).expect("protect draft");
        assert!(guard.active());
        assert!(ACTIVITY.try_write().is_err());
        guard.set(false).expect("release draft");
        let exclusive = ACTIVITY.try_write().expect("exclusive install access");
        assert!(guard.set(true).is_err());
        drop(exclusive);
        assert!(!guard.active());
    }
}
