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
    recovery: std::sync::Mutex<std::sync::Weak<score_engine::CollectionDownload>>,
    exchange: std::sync::Mutex<std::sync::Weak<AtomicBool>>,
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
    /// Save checked archives to a folder selected by the native picker.
    DownloadMaps {
        /// Missing MD5 revisions, including any pinned by imported collections.
        hashes: Vec<String>,
    },
    /// Read this window's current download state.
    DownloadProgress,
    /// Stop this window's missing-map request.
    CancelDownload,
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
    /// Create a fresh identity without a game source or existing head.
    CreateFromHashes {
        /// User-confirmed name.
        name: String,
        /// Exact ordered occurrences.
        hashes: Vec<String>,
    },
    /// Select and validate a local backup.
    PreviewOsdb,
    /// Export a checked snapshot to a new file.
    ExportOsdb {
        /// Opaque copy ID.
        id: String,
        /// Immutable version number.
        version: u32,
    },
    /// Stop the current file operation before publication.
    CancelOsdb,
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
    /// Exact download outcomes and path-free package names.
    Downloads(Vec<score_engine::DownloadEntry>),
    /// Validated imported collections.
    Preview(Vec<score_engine::collection_copies::exchange::Preview>),
    /// Published filename without the selected folder.
    Filename(String),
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
    if matches!(request, Request::DownloadProgress | Request::CancelDownload) {
        let job = window
            .state::<Managed>()
            .copies
            .recovery
            .lock()
            .map_err(|_| super::PICKER_BUSY)?
            .upgrade();
        if let Some(job) = job {
            if matches!(request, Request::CancelDownload) {
                job.cancel();
            }
            return Ok(Output::Downloads(job.progress()));
        }
        return Ok(Output::Guard);
    }
    if let Request::DownloadMaps { hashes } = request {
        let job = std::sync::Arc::new(score_engine::CollectionDownload::new(&hashes)?);
        {
            let state = window.state::<Managed>();
            let mut slot = state
                .copies
                .recovery
                .lock()
                .map_err(|_| super::PICKER_BUSY)?;
            if slot.upgrade().is_some() {
                return Err("A collection download is already in progress.");
            }
            *slot = std::sync::Arc::downgrade(&job);
        }
        return media_library(window, move |profile, state, window| {
            let selected = {
                let _picker = state.picker.try_lock().map_err(|_| super::PICKER_BUSY)?;
                super::folder(window, "Save verified .osz packages outside osu!")?
            };
            let Some(folder) = selected else {
                return Ok(Output::Guard);
            };
            let home = window
                .path()
                .app_local_data_dir()
                .map_err(|_| super::STORAGE)?;
            let registry = score_engine::FolderRegistry::open(&super::shared_home(&home))
                .map_err(|_| super::STORAGE)?;
            profile
                .download_collection(&job, &registry, &folder)
                .map(Output::Downloads)
        })
        .await;
    }
    let token = if matches!(
        request,
        Request::CancelOsdb | Request::PreviewOsdb | Request::ExportOsdb { .. }
    ) {
        let managed = window.state::<Managed>();
        let mut slot = managed
            .copies
            .exchange
            .lock()
            .map_err(|_| super::PICKER_BUSY)?;
        if matches!(request, Request::CancelOsdb) {
            if let Some(active) = slot.upgrade() {
                active.store(true, Ordering::Relaxed);
            }
            return Ok(Output::Guard);
        }
        if slot.upgrade().is_some() {
            return Err(super::PICKER_BUSY);
        }
        let active = std::sync::Arc::new(AtomicBool::new(false));
        *slot = std::sync::Arc::downgrade(&active);
        Some(active)
    } else {
        None
    };
    media_library(window, move |p, state, window| {
        match request {
            Request::Guard { .. }
            | Request::DownloadMaps { .. }
            | Request::DownloadProgress
            | Request::CancelDownload => Ok(Output::Guard),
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
            Request::CreateFromHashes { name, hashes } => p
                .create_collection_from_hashes(&name, &hashes)
                .map(Output::Saved),
            Request::CancelOsdb => Ok(Output::Guard),
            Request::PreviewOsdb | Request::ExportOsdb { .. } => {
                let _picker = state.picker.try_lock().map_err(|_| super::PICKER_BUSY)?;
                let stop = token.as_deref().ok_or(super::PICKER_BUSY)?;
                if stop.load(Ordering::Relaxed) {
                    return Ok(Output::Guard);
                }
                if let Request::ExportOsdb { id, version } = request {
                    let Some(folder) =
                        super::folder(window, "Choose a backup folder outside osu!")?
                    else {
                        return Ok(Output::Guard);
                    };
                    let home = window
                        .path()
                        .app_local_data_dir()
                        .map_err(|_| super::STORAGE)?;
                    let registry = score_engine::FolderRegistry::open(&super::shared_home(&home))
                        .map_err(|_| super::STORAGE)?;
                    return p
                        .export_osdb(&registry, &folder, &id, version, stop)
                        .map(Output::Filename);
                }
                let Some(file) = window
                    .dialog()
                    .file()
                    .set_parent(window)
                    .set_title("Preview a collection backup")
                    .add_filter("Collection backups", &["osdb", "db"])
                    .blocking_pick_file()
                else {
                    return Ok(Output::Guard);
                };
                let path = file.into_path().map_err(|_| super::LOCAL_ONLY)?;
                return score_engine::collection_copies::exchange::preview(&path, stop)
                    .map(Output::Preview);
            }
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
