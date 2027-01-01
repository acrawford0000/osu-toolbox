//! Picker grants and native confirmations for community overlays.
use super::{BUSY, FAILED, Reply, confirm, local, main_only};
use futures_util::future::{AbortHandle, Abortable};
use pp_companion::community::{Destination, Entry, Provider, Status, lookup};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tauri::{Manager, Window};
use tauri_plugin_dialog::DialogExt;

#[derive(Default)]
pub(crate) struct Library {
    folders: Mutex<HashMap<Provider, Arc<Destination>>>,
    operation: tokio::sync::Mutex<()>,
    preview: Mutex<Option<AbortHandle>>,
    cancel: Mutex<Option<AbortHandle>>,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Action {
    Choose,
    Refresh,
    Download,
    Cancel,
    Reveal,
    Archive,
}

#[derive(Serialize)]
pub(crate) struct Report {
    chosen: bool,
    statuses: HashMap<String, Status>,
}

#[tauri::command]
pub(crate) async fn pp_preview(window: Window, provider: Provider, id: String) -> Reply<String> {
    main_only(&window)?;
    let entry = lookup(provider, &id)?;
    let state = window.state::<Library>();
    let (handle, registration) = AbortHandle::new_pair();
    if let Some(previous) = state.preview.lock().map_err(|_| FAILED)?.replace(handle) {
        previous.abort();
    }
    Abortable::new(entry.preview(), registration)
        .await
        .unwrap_or_else(|_| Ok(String::new()))
}

fn pick(window: &Window, title: &str) -> Reply<Option<Arc<Destination>>> {
    let Some(file) = window
        .dialog()
        .file()
        .set_parent(window)
        .set_title(title)
        .blocking_pick_folder()
    else {
        return Ok(None);
    };
    let path = local(file)?;
    score_bridge::managed::check_companion_folder(window, &path)?;
    Ok(Some(Arc::new(Destination::new(path)?)))
}

enum Plan {
    Done(Option<Report>),
    Download(Arc<Destination>, Entry),
}
fn report(root: &Destination, provider: Provider) -> Reply<Option<Report>> {
    Ok(Some(Report {
        chosen: true,
        statuses: root.scan(provider)?,
    }))
}

fn prepare(window: &Window, provider: Provider, action: Action, id: &str) -> Reply<Plan> {
    let library = window.state::<Library>();
    let entry = match action {
        Action::Download | Action::Reveal | Action::Archive => Some(lookup(provider, id)?),
        _ => None,
    };
    let existing = if provider == Provider::Tosu {
        let state = window.state::<Mutex<pp_companion::Session>>();
        let mut session = state.try_lock().map_err(|_| BUSY)?;
        super::restore(window, &mut session)?;
        if action == Action::Choose {
            let Some(folder) = pick(window, provider.prompt())? else {
                return Ok(Plan::Done(None));
            };
            session.set_static(Some(folder.path()?.to_owned()))?;
            return report(&folder, provider).map(Plan::Done);
        }
        match super::destination(window, &session, false) {
            Ok(root) => Some(Arc::new(root)),
            Err(_) if action == Action::Refresh => None,
            Err(message) if session.custom_static() || action != Action::Download => {
                return Err(message);
            }
            Err(_) => {
                let path = session.static_root()?;
                if !matches!(path.try_exists(), Ok(false)) {
                    return Err("Check the static folder on the tosu page.");
                }
                let parent = Destination::new(path.parent().ok_or(FAILED)?.to_owned())?;
                score_bridge::managed::check_companion_folder(window, parent.path()?)?;
                if !confirm(
                    window,
                    format!("Create tosu’s static folder?\n{}", path.display()),
                ) {
                    return Ok(Plan::Done(None));
                }
                parent.path()?;
                Some(Arc::new(super::destination(window, &session, true)?))
            }
        }
    } else {
        library
            .folders
            .lock()
            .map_err(|_| FAILED)?
            .get(&provider)
            .cloned()
    };
    let root = match existing {
        Some(root) if action != Action::Choose => root,
        _ if matches!(action, Action::Choose | Action::Download) => {
            let Some(root) = pick(window, provider.prompt())? else {
                return Ok(Plan::Done(None));
            };
            library
                .folders
                .lock()
                .map_err(|_| FAILED)?
                .insert(provider, Arc::clone(&root));
            root
        }
        _ => {
            return Ok(Plan::Done(Some(Report {
                chosen: false,
                statuses: HashMap::new(),
            })));
        }
    };
    let Some(entry) = entry else {
        return report(&root, provider).map(Plan::Done);
    };
    score_bridge::managed::check_companion_folder(window, root.path()?)?;
    match action {
        Action::Download => {
            root.available(&entry)?;
            let name = match provider {
                Provider::Tosu => "tosu",
                Provider::Stream => "StreamCompanion",
            };
            let msg = format!(
                "Download this community overlay from the {name} GitHub library?\n\n{}\n\nThe overlay can run third-party JavaScript and contact external services when opened in {name}. Download only if you trust its creator. Existing folders will be left alone.",
                root.path()?.join(entry.folder()).display()
            );
            if !confirm(window, msg) {
                return Ok(Plan::Done(None));
            }
            return Ok(Plan::Download(root, entry));
        }
        Action::Reveal => opener::open(root.inspect(&entry)?)
            .map_err(|_| "Could not open this overlay folder.")?,
        Action::Archive => {
            let confirmed = Destination::new(root.inspect(&entry)?)?;
            score_bridge::managed::check_companion_folder(window, confirmed.path()?)?;
            let Some(archive) = pick(
                window,
                "Choose an archive folder outside the companion library",
            )?
            else {
                return Ok(Plan::Done(None));
            };
            if !confirm(
                window,
                format!(
                    "Move this entire overlay, including any edits, out of the companion library?\n\n{}\n\nA new archive folder will be created in\n{}",
                    confirmed.path()?.display(),
                    archive.path()?.display()
                ),
            ) {
                return Ok(Plan::Done(None));
            }
            score_bridge::managed::check_companion_folder(window, root.path()?)?;
            score_bridge::managed::check_companion_folder(window, archive.path()?)?;
            score_bridge::managed::check_companion_folder(window, confirmed.path()?)?;
            root.archive(&entry, &confirmed, &archive)?;
        }
        _ => return Err(FAILED),
    }
    report(&root, provider).map(Plan::Done)
}

#[tauri::command]
pub(crate) async fn pp_library(
    window: Window,
    provider: Provider,
    action: Action,
    id: String,
) -> Reply<Option<Report>> {
    main_only(&window)?;
    let state = window.state::<Library>();
    if action == Action::Cancel {
        let guard = state.cancel.lock().map_err(|_| FAILED)?;
        let handle = guard
            .as_ref()
            .ok_or("The download has finished. Check the folder before trying again.")?;
        handle.abort();
        return Ok(None);
    }
    let _operation = state.operation.try_lock().map_err(|_| BUSY)?;
    let (handle, registration) = AbortHandle::new_pair();
    if action == Action::Download {
        *state.cancel.lock().map_err(|_| FAILED)? = Some(handle.clone());
    }
    let owner = window.clone();
    let prepared =
        tauri::async_runtime::spawn_blocking(move || prepare(&owner, provider, action, &id))
            .await
            .map_err(|_| FAILED)
            .and_then(|result| result);
    let (root, entry) = match prepared {
        Ok(Plan::Download(root, entry)) => (root, entry),
        other => {
            state.cancel.lock().map_err(|_| FAILED)?.take();
            return match other {
                Ok(Plan::Done(report)) => Ok(report),
                Err(reason) => Err(reason),
                _ => Err(FAILED),
            };
        }
    };
    let result = tokio::time::timeout(
        Duration::from_secs(180),
        Abortable::new(entry.download(), registration),
    )
    .await;
    // The mutex is the handoff between cancellable preparation and publication.
    // If Cancel won that race, never publish even a fully buffered package.
    state.cancel.lock().map_err(|_| FAILED)?.take();
    if handle.is_aborted() {
        return Ok(None);
    }
    let package = match result.map_err(|_| "Download timed out. No overlay files were written.")? {
        Ok(data) => data?,
        Err(_) => return Ok(None),
    };
    let owner = window.clone();
    tauri::async_runtime::spawn_blocking(move || {
        score_bridge::managed::check_companion_folder(&owner, root.path()?)?;
        package.publish(&root)?;
        report(&root, provider)
    })
    .await
    .map_err(|_| FAILED)?
}

// Explicit source check only. No game, companion, installation or webview.
// Download into memory and discard without interpreting or running the files.
#[test]
#[ignore = "contacts both public provider repositories"]
fn public_overlay_sources() -> Reply<()> {
    tauri::async_runtime::block_on(async {
        for (provider, id) in [
            (Provider::Tosu, "tosu-89989d00-063e-4432-981e-eff00a84097f"),
            (Provider::Stream, "stream-pp-counter"),
        ] {
            let entry = lookup(provider, id)?;
            if provider == Provider::Tosu {
                assert!(entry.preview().await?.starts_with("data:image/"));
            }
            entry.download().await?;
        }
        Ok(())
    })
}
