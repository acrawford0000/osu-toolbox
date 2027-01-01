//! Local mapset access. Only native picker selections and shared installation
//! grants can supply paths. Editor URLs are reconstructed from the last report.
use super::{Managed, PICKER_BUSY, STORAGE, folder, media_library};
use score_engine::{mapsets, ratings};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{Manager, Window};
use verifier_core::{Asset, Report};

/// Application-scoped selection, worker and cancellation state.
#[derive(Default)]
pub struct Session {
    gate: Mutex<()>,
    cancelled: AtomicBool,
    current: Mutex<Option<Saved>>,
    // Back/Forward can revisit a native folder selection. Keep only opaque
    // grants and revalidate the path on every read, never cache entire reports.
    folders: Mutex<VecDeque<(String, PathBuf)>>,
    page: Mutex<Option<Arc<mapsets::Page>>>,
    artwork: Mutex<()>,
}
struct Saved {
    manual: Option<PathBuf>,
    selection: mapsets::Summary,
    run: u64,
    report: Report,
}
/// Selection operation. No user-provided path is permitted.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Request {
    /// Show a native folder picker.
    Folder,
    /// Read by opaque grant and set ID returned from discovery.
    Set {
        /// Installation grant.
        installation: String,
        /// Local set identifier.
        id: String,
    },
    /// Refresh exactly the selected set.
    Recheck {
        /// Version held by this window.
        run: u64,
    },
}

const STALE: &str = "The selection changed. Open the saved set again.";
const CANCELLED: &str = "Verification cancelled.";
const BUSY: &str = "Wait for the current mapset operation to finish.";
type Reply<T> = Result<T, String>;
async fn work<T: Send + 'static>(
    window: Window,
    task: impl FnOnce(&Session, &Managed, &Window) -> Reply<T> + Send + 'static,
) -> Reply<T> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = window.state::<Session>();
        let _lock = state.gate.try_lock().map_err(|_| BUSY)?;
        state.cancelled.store(false, Ordering::Release);
        let managed = window.state::<Managed>();
        let result = task(&state, &managed, &window);
        state.cancelled.store(false, Ordering::Release);
        result
    })
    .await
    .map_err(|_| "The verifier worker stopped. Try a smaller mapset.")?
}
/// Stop discovery or verification at the next safe boundary.
#[tauri::command]
pub fn verifier_cancel(state: tauri::State<'_, Session>) {
    state.cancelled.store(true, Ordering::Release)
}

/// Page through local saved sets in a shared installation.
///
/// # Errors
/// Reports missing grants, unsupported client data or cancellation.
#[tauri::command]
pub async fn verifier_search(
    window: Window,
    installation: String,
    query: String,
    offset: usize,
) -> Reply<tauri::ipc::Response> {
    work(window, move |session, managed, window| {
        let home = window.path().app_local_data_dir().map_err(|_| STORAGE)?;
        let profile = managed.open_media(&home)?;
        let page = mapsets::search(&profile, &installation, &query, offset, 40, || {
            session.cancelled.load(Ordering::Acquire)
        })
        .map_err(|e| e.to_string())?;
        let json =
            serde_json::to_string(&page).map_err(|_| "Could not encode the search results.")?;
        if session.cancelled.load(Ordering::Acquire) {
            return Err(CANCELLED.into());
        }
        *session.page.lock().map_err(|_| STALE)? = Some(Arc::new(page));
        Ok(tauri::ipc::Response::new(json))
    })
    .await
}

/// Serve one local image from the current results without blocking a new search or check.
///
/// # Errors
/// Rejects stale or ungranted selections and concurrent artwork reads.
#[tauri::command]
pub async fn verifier_artwork(
    window: Window,
    installation: String,
    id: String,
) -> super::Reply<tauri::ipc::Response> {
    media_library(window, move |profile, _, window| {
        let session = window.state::<Session>();
        let _guard = session.artwork.try_lock().map_err(|_| BUSY)?;
        let page = session
            .page
            .lock()
            .map_err(|_| STALE)?
            .clone()
            .ok_or(STALE)?;
        let bytes = page
            .artwork(profile, &installation, &id)
            .map_err(|_| STALE)?
            .filter(|data| image_type(data).is_some())
            .unwrap_or_default();
        Ok(tauri::ipc::Response::new(bytes))
    })
    .await
}

#[derive(Serialize)]
struct Payload<'a> {
    run: u64,
    selection: &'a mapsets::Summary,
    report: &'a Report,
    artwork: Option<&'a str>,
}

fn artwork(files: &[Asset]) -> Option<String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let name = files
        .iter()
        .filter(|f| f.name.to_ascii_lowercase().ends_with(".osu"))
        .filter_map(|f| std::str::from_utf8(f.bytes.as_deref()?).ok())
        .find_map(|map| {
            map.lines()
                .find_map(|s| s.trim().strip_prefix("0,0,")?.split('"').nth(1))
        })?;
    let data = files
        .iter()
        .find(|f| f.name.eq_ignore_ascii_case(name))?
        .bytes
        .as_deref()?;
    let mime = image_type(data)?;
    Some(format!(
        "data:image/{mime};base64,{}",
        STANDARD.encode(data)
    ))
}

pub(super) fn image_type(data: &[u8]) -> Option<&'static str> {
    if data.len() > 3 * 1024 * 1024 {
        return None;
    }
    let mime = if data.starts_with(b"\xff\xd8\xff") {
        "jpeg"
    } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else {
        return None;
    };
    let size = imagesize::blob_size(data).ok()?;
    if size.width.saturating_mul(size.height) > 16_000_000 {
        return None;
    }
    Some(mime)
}
/// Read, verify and commit a new saved selection only after a complete worker response.
///
/// # Errors
/// Rejects expired grants, inaccessible files and over-budget reports.
#[tauri::command]
pub async fn verifier_run(
    window: Window,
    request: Request,
    overrides: BTreeMap<String, u8>,
) -> Reply<tauri::ipc::Response> {
    work(window, move |state, managed, window| {
        if overrides.len() > 96
            || overrides
                .iter()
                .any(|(s, v)| s.len() > 2048 || !(1..=6).contains(v))
        {
            return Err("Invalid difficulty override.".into());
        }
        let stop = || state.cancelled.load(Ordering::Acquire);
        let (manual, grant) = match request {
            Request::Folder => {
                let _picker = managed.picker.try_lock().map_err(|_| PICKER_BUSY)?;
                let Some(path) =
                    folder(window, "Choose a saved mapset folder containing .osu files")?
                else {
                    return Ok(tauri::ipc::Response::new("null".to_owned()));
                };
                (
                    Some(
                        osu_media::selected_directory(&path)
                            .map_err(|_| "Choose a readable local mapset folder.")?,
                    ),
                    None,
                )
            }
            Request::Set { installation, id } if installation == "folder" => {
                let folders = state.folders.lock().map_err(|_| STALE)?;
                let (_, path) = folders.iter().find(|(key, _)| key == &id).ok_or(STALE)?;
                (Some(path.clone()), None)
            }
            Request::Set { installation, id } => (None, Some((installation, id))),
            Request::Recheck { run } => {
                let slot = state.current.lock().map_err(|_| STALE)?;
                let saved = slot.as_ref().filter(|r| r.run == run).ok_or(STALE)?;
                (
                    saved.manual.clone(),
                    Some((
                        saved.selection.installation.clone(),
                        saved.selection.id.clone(),
                    )),
                )
            }
        };
        let open_profile = || {
            let home = window.path().app_local_data_dir().map_err(|_| STORAGE)?;
            managed.open_media(&home)
        };
        let (set, profile) = if let Some(p) = &manual {
            let set = mapsets::folder(p, stop).map_err(|e| e.to_string())?;
            // A manually selected folder remains usable without profile storage.
            (set, open_profile().ok())
        } else {
            let (installation, id) = grant.as_ref().ok_or(STALE)?;
            let profile = open_profile()?;
            let set = mapsets::load(&profile, installation, id, stop).map_err(|e| e.to_string())?;
            (set, Some(profile))
        };
        if stop() {
            return Err(CANCELLED.into());
        }
        let files: Vec<_> = set
            .files
            .into_iter()
            .map(|a| Asset {
                name: a.name,
                bytes: a.bytes,
                size: a.size,
                hash: a.hash,
            })
            .collect();
        let mut cache = profile
            .as_deref()
            .map(ratings::Cache::open)
            .unwrap_or_default();
        let mut report = verifier_core::verify_with_ratings(
            &files,
            set.warnings,
            &overrides,
            stop,
            |bytes, mode, calculate| cache.resolve(bytes, mode, calculate),
        )?;
        let mut slot = state.current.lock().map_err(|_| STALE)?;
        let run = slot.as_ref().map_or(1, |r| r.run.saturating_add(1));
        let image = artwork(&files);
        let encode = |report: &Report| {
            serde_json::to_string(&Payload {
                selection: &set.summary,
                run,
                report,
                artwork: image.as_deref(),
            })
            .map_err(|_| "Unable to encode the verification report.")
        };
        let mut json = encode(&report)?;
        if json.len() > 16 * 1024 * 1024 {
            drop(json);
            report.omit_inspection();
            json = encode(&report)?;
        }
        if json.len() > 16 * 1024 * 1024 {
            drop(json);
            report.omit_records();
            json = encode(&report)?;
        }
        if json.len() > 16 * 1024 * 1024 {
            return Err("This verification report exceeds the 16 MiB limit.".into());
        }
        if stop() {
            return Err(CANCELLED.into());
        }
        if let Some(folder) = &manual {
            let mut folders = state.folders.lock().map_err(|_| STALE)?;
            folders.retain(|(id, _)| id != &set.summary.id);
            folders.push_front((set.summary.id.clone(), folder.clone()));
            folders.truncate(32);
        }
        *slot = Some(Saved {
            selection: set.summary,
            manual,
            report,
            run,
        });
        Ok(tauri::ipc::Response::new(json))
    })
    .await
}

fn uri(slot: Option<&Saved>, run: u64, issue: usize) -> Reply<String> {
    let time = slot
        .filter(|s| s.run == run)
        .and_then(|s| s.report.time(issue))
        .ok_or(STALE)?;
    Ok(format!("osu://edit/{time}"))
}
/// Dispatch a known location to the OS's registered osu! editor handler.
///
/// # Errors
/// Rejects stale, untimed or negative locations and handler launch errors.
#[tauri::command]
pub async fn verifier_jump(window: Window, run: u64, issue: usize) -> Reply<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = window.state::<Session>();
        let url = uri(
            state.current.lock().map_err(|_| STALE)?.as_ref(),
            run,
            issue,
        )?;
        opener::open(url)
            .map_err(|_| "Could not open the osu! handler. Copy time instead.".to_owned())
    })
    .await
    .map_err(|_| "Could not dispatch the editor link.")?
}

// Only dispatch a pinned source from the bundled index. A map and the webview
// can supply neither a destination URL nor arguments to the system handler.
const CRITERIA: &str = include_str!("../../../../docs/mapset-verifier-criteria.csv");
fn criterion_url(id: &str) -> Option<&'static str> {
    if id.len() > 256 {
        return None;
    }
    let line = CRITERIA
        .lines()
        .skip(1)
        .find(|row| row.split_once(',').is_some_and(|(key, _)| key == id))?;
    let url = line.split(',').nth(7)?;
    url.starts_with("https://github.com/ppy/osu-wiki/blob/d70f1fe4fa2443a114d7e17be144d8900247fca4/wiki/Ranking_criteria/").then_some(url)
}

/// Open the exact published wiki line for a criterion in the local reference.
///
/// # Errors
/// Returns an error for unknown criteria or when the OS cannot open the browser.
#[tauri::command]
pub async fn verifier_criterion(id: String) -> Reply<()> {
    let url = criterion_url(&id).ok_or("This criterion has no linked source.")?;
    tauri::async_runtime::spawn_blocking(move || {
        opener::open(url).map_err(|_| "Could not open the wiki source.".to_owned())
    })
    .await
    .map_err(|_| "Could not dispatch the wiki link.")?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn criterion_links_are_fixed_and_resolve_for_the_whole_catalogue()
    -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(criterion_url("https://example.org"), None);
        assert_eq!(
            criterion_url("general/timing/no-two-uninherited-two-inherited#extra"),
            None
        );
        let index: Vec<Vec<String>> = serde_json::from_str(include_str!(
            "../../../../modules/mapset-verifier/src/catalog.json"
        ))?;
        assert_eq!(index.len(), 116);
        for check in index {
            for criterion in check[4].split('|').filter(|s| !s.is_empty()) {
                assert!(
                    criterion_url(criterion).is_some_and(|url| url.contains("?plain=1#L")),
                    "{criterion}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn only_dispatch_times_from_current_saved_report() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        std::fs::write(
            dir.path().join("Insane.osu"),
            "osu file format v14\n[General]\nMode:0\n[Metadata]\nVersion:Insane\n[TimingPoints]\n-100,500,4,2,0,70,1,0\n-100,500,4,2,0,70,1,0\n84375,-100,4,2,0,70,0,0\n84375,-80,4,2,0,60,0,0\n[HitObjects]\n256,192,85000,1,0\n",
        )?;
        let set = mapsets::folder(dir.path(), || false)?;
        let files: Vec<_> = set
            .files
            .into_iter()
            .map(|a| Asset {
                name: a.name,
                bytes: a.bytes,
                size: a.size,
                hash: a.hash,
            })
            .collect();
        let report = verifier_core::verify(&files, set.warnings, &BTreeMap::new(), || false)?;
        let saved = Saved {
            manual: None,
            selection: set.summary,
            run: 3,
            report,
        };
        let json = serde_json::to_value(&saved.report)?;
        let issues = json["issues"].as_array().ok_or("missing findings")?;
        let index = issues
            .iter()
            .position(|i| i["check"] == "CheckConcurrentLines" && i["time"] == 84375.0)
            .ok_or("missing time")?;
        assert_eq!(uri(Some(&saved), 3, index)?, "osu://edit/01:24:375");
        assert!(uri(None, 3, index).is_err());
        assert!(uri(Some(&saved), 2, index).is_err());
        assert!(uri(Some(&saved), 3, usize::MAX).is_err());
        for t in [None, Some(-100.)] {
            let invalid = issues
                .iter()
                .position(|i| i["time"].as_f64() == t)
                .ok_or("missing invalid time")?;
            assert!(uri(Some(&saved), 3, invalid).is_err());
        }
        Ok(())
    }
}
