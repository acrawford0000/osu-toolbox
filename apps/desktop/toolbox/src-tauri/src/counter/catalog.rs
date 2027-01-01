use super::{FAILED, Reply, main_only};
use pp_companion::catalog::{self, Recipe};
use std::{sync::Mutex, time::Duration};
use tauri::{Manager, Window};

#[derive(Default)]
pub(crate) struct Catalog(
    Mutex<Vec<Recipe>>,
    tokio::sync::OnceCell<Snapshot>,
    tokio::sync::OnceCell<Snapshot>,
);
impl Catalog {
    pub(super) fn installed(&self, root: &std::path::Path) -> Vec<String> {
        let mut ids = Vec::new();
        for id in [
            "orbit", "needle", "ribbon", "delta", "split", "mono", "retro", "sakura", "prism",
        ] {
            if pp_companion::installed(root, id, None).is_some() {
                ids.push(id.to_owned());
            }
        }
        if let Ok(items) = self.0.lock() {
            for row in items.iter().filter(|r| !r.theme()) {
                if !ids.iter().any(|id| id == row.id())
                    && pp_companion::installed(root, row.id(), Some(row)).is_some()
                {
                    ids.push(row.id().to_owned());
                }
            }
        }
        ids
    }
    pub(crate) fn find(&self, id: &str) -> Option<Recipe> {
        self.0.lock().ok()?.iter().find(|r| r.id() == id).cloned()
    }
}

#[derive(Clone, serde::Serialize)]
pub(crate) struct Snapshot {
    items: Vec<Recipe>,
    status: &'static str,
}

#[tauri::command]
pub(crate) async fn counter_catalog(window: Window, action: String) -> Reply<Snapshot> {
    main_only(&window)?;
    let state = window.state::<Catalog>();
    let slot = match action.as_str() {
        "local" => &state.1,
        "update" => &state.2,
        "open" => return load(window.clone(), action).await,
        _ => return Err(FAILED),
    };
    slot.get_or_try_init(|| load(window.clone(), action))
        .await
        .cloned()
}
async fn load(window: Window, action: String) -> Reply<Snapshot> {
    let root = window
        .path()
        .app_data_dir()
        .map_err(|_| FAILED)?
        .join("counters");
    let data = match action.as_str() {
        "open" | "local" => None,
        "update" => tokio::time::timeout(Duration::from_secs(6), catalog::download())
            .await
            .ok()
            .and_then(Result::ok),
        _ => return Err(FAILED),
    };
    tauri::async_runtime::spawn_blocking(move || {
        let (items, saved) = catalog::discover(&root, data.as_deref())?;
        if action == "open" {
            opener::open(root).map_err(|_| FAILED)?;
        } else {
            let state = window.state::<Catalog>();
            let mut records = state.0.lock().map_err(|_| FAILED)?;
            for row in items {
                if !records.iter().any(|r| r.id() == row.id()) {
                    records.push(row)
                }
            }
        }
        let status = if action != "update" {
            "Checking for new designs…"
        } else if data.is_none() {
            "Using saved designs. Online check unavailable."
        } else if !saved {
            "New designs available this session. Cache unavailable."
        } else {
            "Library up to date."
        };
        let items = window
            .state::<Catalog>()
            .0
            .lock()
            .map_err(|_| FAILED)?
            .clone();
        Ok(Snapshot { items, status })
    })
    .await
    .map_err(|_| FAILED)?
}
