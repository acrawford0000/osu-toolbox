//! Shared native operations for the managed Score Explorer library.
//! Each Tauri application owns one lazy profile. Paths come from native selections and platform probes.
mod archive;
/// Shared score-independent atlas commands.
pub mod atlas;
pub mod auditor;
pub mod beatmap_sync;
pub mod copies;
mod discovery;
/// Public player scores and native replay exports.
pub mod downloader;
mod export;
pub mod mapping;
/// Local, read-only tournament browser source.
pub mod obs;
pub mod playstyle;
/// Tournament pool checks, packaging and operator setup.
pub mod pool;
/// Native presentation windows and user-initiated color sampling.
pub mod preview;
pub mod recommendations;
pub mod recordings;
/// User-selected skin assets for replay playback.
pub mod skins;
/// Main-window gameplay pointer sampling for the tournament client.
pub mod spectator;
/// Native lyric project and storyboard Save As.
pub mod storyboard;
/// Score-independent verification of a selected stable or lazer mapset.
pub mod verifier;
/// Local and explicitly requested online replay playback.
pub mod viewer;
use score_engine::{
    Calculator, Client, Control, Error, FolderRegistry, Installation, LocalReplays, Profile,
    Report, Scan, Service,
};
use serde::{Deserialize, Serialize};
use std::{
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::{Manager, Window, ipc::Response};
use tauri_plugin_dialog::DialogExt;

type Reply<T> = Result<T, &'static str>;
const STORAGE: &str = "Could not open the local score library. Check your app data folder.";
const PICKER_BUSY: &str = "Finish the open folder or file selection first.";
const LOCAL_ONLY: &str = "Choose a local file or folder.";

/// Per-application profile and limits on concurrent native dialogs and media reads.
#[derive(Default)]
pub struct Managed {
    image_previews: skins::Previews,
    obs: obs::Source,
    copies: copies::Guard,
    recordings: recordings::Scans,
    auditor: auditor::Session,
    beatmap_sync: beatmap_sync::Session,
    profile: Mutex<Option<Arc<Profile>>>,
    pp_cancel: AtomicUsize,
    pp_reader: Mutex<()>,
    pattern_cancel: AtomicUsize,
    aim_cancel: AtomicUsize,
    aim_reader: Mutex<()>,
    atlas_cancel: AtomicUsize,
    atlas_refresh: Mutex<Option<Arc<score_engine::BeatmapRefresh>>>,
    calculator_started: Mutex<bool>,
    media_session: Mutex<Option<(Arc<Profile>, tempfile::TempDir)>>,
    picker: Mutex<()>,
    media: Mutex<()>,
    replay_reader: Mutex<()>,
    viewer: viewer::Session,
    downloader: downloader::Session,
}

use toolbox_storage::{prior_homes, shared_home};

/// Read or save the shared anonymous beatmap download order without opening a history.
///
/// # Errors
/// Rejects preview windows, malformed preferences, stale edits and unavailable storage.
#[tauri::command]
pub async fn beatmap_mirrors(
    window: Window,
    change: Option<score_engine::MirrorChange>,
) -> Reply<score_engine::MirrorState> {
    if window.label() != "main" {
        return Err("Change beatmap mirrors from the main window.");
    }
    blocking(window, move |_, window| {
        let home = shared_home(&window.path().app_local_data_dir().map_err(|_| STORAGE)?);
        score_engine::beatmap_mirrors(&home, change)
    })
    .await
}

/// Check one supported mirror on explicit request from Toolbox settings.
///
/// # Errors
/// Rejects preview windows, unsupported providers and failed health checks.
#[tauri::command]
pub async fn test_beatmap_mirror(window: Window, probe: score_engine::MirrorProbe) -> Reply<()> {
    if window.label() != "main" {
        return Err("Test beatmap mirrors from the main window.");
    }
    probe.check().await
}

/// Read a saved flag, edit its display choice or explicitly refresh by account ID.
///
/// # Errors
/// Rejects preview-window requests, invalid identities and storage or network failures.
#[tauri::command]
pub async fn viewer_player_flag(
    window: Window,
    target: score_engine::FlagTarget,
    action: score_engine::FlagAction,
) -> Reply<score_engine::PlayerFlag> {
    if window.label() != "main" {
        return Err("Set player flags from the main window.");
    }
    blocking(window, move |_, window| {
        let home = shared_home(&window.path().app_local_data_dir().map_err(|_| STORAGE)?);
        score_engine::player_flag(&home, target, action)
    })
    .await
}

impl Managed {
    fn open(&self, home: &Path) -> Reply<Arc<Profile>> {
        self.history(home).map_err(safe_error(STORAGE))
    }

    fn history(&self, home: &Path) -> Result<Arc<Profile>, Error> {
        let mut slot = self.profile.lock().map_err(|_| Error::Busy)?;
        if let Some(profile) = slot.as_ref() {
            return Ok(Arc::clone(profile));
        }
        let shared = shared_home(home);
        let profile = Arc::new(Profile::open_suite(&shared, &prior_homes(&shared))?);
        *slot = Some(Arc::clone(&profile));
        Ok(profile)
    }

    fn background_update(
        &self,
        home: &Path,
        history: Result<Arc<Profile>, Error>,
        maintenance: bool,
    ) -> Reply<Option<Report>> {
        match history {
            Ok(profile) => {
                let mode = if maintenance {
                    Scan::Maintenance
                } else {
                    Scan::Automatic
                };
                profile
                    .scan(mode)
                    .map(public_report)
                    .map(Some)
                    .map_err(safe_error(STORAGE))
            }
            // Until the user chooses a history, only the delayed inventory may
            // use disposable staging. A live writer or checkpoint never falls back.
            Err(Error::Choice) => {
                if maintenance {
                    let media = self.media_stage(home)?;
                    if !media.sources().map_err(safe_error(STORAGE))?.is_empty() {
                        media.refresh_music().map_err(safe_error(STORAGE))?;
                    }
                }
                Ok(None)
            }
            Err(error) => Err(safe_error(STORAGE)(error)),
        }
    }

    // Retry a deferred start only on snapshot/progress, never for each thumbnail
    // or replay in a page. The other owner may have exited before finishing PP.
    fn ensure_calculator(&self, profile: &Profile) -> Reply<()> {
        let mut started = self.calculator_started.lock().map_err(|_| STORAGE)?;
        if !*started {
            match profile.calculate() {
                Ok(()) => *started = true,
                Err(Error::Busy) => return Ok(()),
                Err(e) => return Err(safe_error(STORAGE)(e)),
            }
        }
        Ok(())
    }

    // Map-only tools read the published catalog. Keep any indexing scratch space
    // disposable so they can never claim an empty history before adoption.
    fn open_media(&self, home: &Path) -> Reply<Arc<Profile>> {
        if let Some(profile) = self.profile.lock().map_err(|_| STORAGE)?.as_ref() {
            return Ok(profile.clone());
        }
        self.media_stage(home)
    }

    fn media_stage(&self, home: &Path) -> Reply<Arc<Profile>> {
        let mut slot = self.media_session.lock().map_err(|_| STORAGE)?;
        if let Some((profile, _)) = slot.as_ref() {
            return Ok(profile.clone());
        }
        let scratch = tempfile::tempdir().map_err(|_| STORAGE)?;
        let profile = Arc::new(
            Profile::open_shared(scratch.path(), &shared_home(home))
                .map_err(safe_error(STORAGE))?,
        );
        *slot = Some((profile.clone(), scratch));
        Ok(profile)
    }
}

// Internal errors can contain paths, SQL, or server diagnostics. Only static
// messages and explicitly selected response fields may cross this boundary.
fn safe_error(fallback: &'static str) -> impl FnOnce(Error) -> &'static str {
    move |error| match error {
        Error::Folder(error) => error.message(),
        Error::Busy => {
            "A Toolbox app is updating the library. You can keep browsing and try again shortly."
        }
        Error::Choice => "Select a saved score history before importing.",
        Error::Version => {
            "This library needs a different version. Update this app before opening it."
        }
        Error::Locked => "Close the other window using this profile and try again.",
        Error::Unmanaged => "This local profile is unrecognized or contains linked files.",
        Error::Storage(_) | Error::Operation(_) => fallback,
    }
}

async fn blocking<T: Send + 'static>(
    window: Window,
    task: impl FnOnce(&Managed, &Window) -> Reply<T> + Send + 'static,
) -> Reply<T> {
    tauri::async_runtime::spawn_blocking(move || {
        let _work = toolbox_storage::work()?;
        let state = window.try_state::<Managed>().ok_or(STORAGE)?;
        task(&state, &window)
    })
    .await
    .map_err(|_| "The score worker stopped. Try again.")?
}

async fn library<T: Send + 'static>(
    window: Window,
    task: impl FnOnce(&Profile, &Managed, &Window) -> Reply<T> + Send + 'static,
) -> Reply<T> {
    blocking(window, move |state, window| {
        let home = window.path().app_local_data_dir().map_err(|_| STORAGE)?;
        let profile = state.open(&home)?;
        task(&profile, state, window)
    })
    .await
}

async fn media_library<T: Send + 'static>(
    window: Window,
    task: impl FnOnce(&Profile, &Managed, &Window) -> Reply<T> + Send + 'static,
) -> Reply<T> {
    blocking(window, move |state, window| {
        let home = window.path().app_local_data_dir().map_err(|_| STORAGE)?;
        let profile = state.open_media(&home)?;
        task(&profile, state, window)
    })
    .await
}

fn folder(window: &Window, title: &str) -> Reply<Option<PathBuf>> {
    window
        .dialog()
        .file()
        .set_parent(window)
        .set_title(title)
        .blocking_pick_folder()
        .map(|selection| selection.into_path().map_err(|_| LOCAL_ONLY))
        .transpose()
}

/// Public description in the same order as the profile's installation list.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    id: String,
    path: String,
    songs_path: Option<String>,
    kind: Client,
    custom_songs: bool,
    score_destination: bool,
    available: bool,
}

/// Return only native host labels, counts and choice tokens, never data paths.
/// # Errors
/// Rejects incompatible or unsafe storage.
#[tauri::command]
pub async fn score_storage(window: Window) -> Reply<score_engine::HistoryStatus> {
    blocking(window, |_, window| {
        let shared = shared_home(&window.path().app_local_data_dir().map_err(|_| STORAGE)?);
        Profile::history_status(&shared, &prior_homes(&shared)).map_err(safe_error(STORAGE))
    })
    .await
}

/// Confirm a single existing history after preview.
/// # Errors
/// Rejects stale choices, verification errors or an already initialized store.
#[tauri::command]
pub async fn score_adopt(window: Window, token: String) -> Reply<()> {
    blocking(window, move |_, window| {
        let shared = shared_home(&window.path().app_local_data_dir().map_err(|_| STORAGE)?);
        Profile::adopt(&shared, &prior_homes(&shared), &token).map_err(safe_error(
            "Could not copy and verify your library. Your originals are unchanged.",
        ))
    })
    .await
}

/// Check a natively chosen companion working or output folder before writing.
/// Call on a blocking thread, after user confirmation and before each operation.
///
/// # Errors
/// Rejects game installations, registered song libraries and Toolbox data folders.
pub fn check_companion_folder(window: &Window, path: &Path) -> Reply<()> {
    let home = window.path().app_local_data_dir().map_err(|_| STORAGE)?;
    let registry = FolderRegistry::open(&shared_home(&home)).map_err(safe_error(STORAGE))?;
    let protected = export::protected(&registry, window)?;
    if !osu_media::pinned_directory(path) || export::restricted(path, &protected) {
        return Err("Choose a separate, regular folder outside game libraries and Toolbox data.");
    }
    Ok(())
}

async fn folders<T: Send + 'static>(
    window: Window,
    task: impl FnOnce(&FolderRegistry, &Managed, &Window) -> Reply<T> + Send + 'static,
) -> Reply<T> {
    blocking(window, move |state, window| {
        let home = window.path().app_local_data_dir().map_err(|_| STORAGE)?;
        let registry = FolderRegistry::open(&shared_home(&home)).map_err(safe_error(STORAGE))?;
        task(&registry, state, window)
    })
    .await
}

fn sources(list: Vec<score_engine::GameSource>) -> Reply<Vec<Source>> {
    list.into_iter()
        .map(|source| {
            let kind = match source.kind.as_str() {
                "stable" => Client::Stable,
                "lazer" => Client::Lazer,
                _ => return Err("An installed client is not supported."),
            };
            Ok(Source {
                id: source.id(),
                kind,
                custom_songs: source.songs.is_some(),
                score_destination: source.score_destination(),
                available: source.is_readable(),
                path: source.root,
                songs_path: source.songs,
            })
        })
        .collect()
}

/// List configured installations, including offline drives.
///
/// # Errors
/// Returns a path-free message if the profile cannot be read.
#[tauri::command]
pub async fn score_sources(window: Window) -> Reply<Vec<Source>> {
    folders(window, |profile, _, _| {
        sources(profile.sources().map_err(safe_error(STORAGE))?)
    })
    .await
}

/// One preview for the native settings panel. Only the ID can be submitted.
#[derive(Serialize)]
pub struct Candidate {
    id: String,
    kind: String,
    path: String,
    added: bool,
}

/// Probe known game locations on request without saving any suggested path.
///
/// # Errors
/// Rejects inaccessible settings.
#[tauri::command]
pub async fn score_detect_sources(window: Window) -> Reply<Vec<Candidate>> {
    folders(window, |profile, _, window| {
        let saved = profile.sources().map_err(safe_error(STORAGE))?;
        let ids: std::collections::HashSet<_> =
            saved.iter().map(score_engine::GameSource::id).collect();
        Ok(discovery::candidates(window)
            .into_iter()
            .map(|candidate| {
                let id = candidate.id();
                Candidate {
                    added: ids.contains(&id),
                    id,
                    kind: candidate.kind,
                    path: candidate.root,
                }
            })
            .collect())
    })
    .await
}

/// Confirm a detection. Resolve again in native code so a changed shortcut
/// cannot grant access to a destination the user never saw.
///
/// # Errors
/// Rejects stale IDs, inaccessible storage and conflicting edits.
#[tauri::command]
pub async fn score_add_detected(window: Window, id: String) -> Reply<bool> {
    folders(window, move |profile, state, window| {
        let _edit = state.picker.try_lock().map_err(|_| PICKER_BUSY)?;
        let source = discovery::candidates(window)
            .into_iter()
            .find(|source| source.id() == id)
            .ok_or("That installation has changed. Detect installations again.")?;
        profile.add_detected(source).map_err(safe_error(STORAGE))?;
        Ok(true)
    })
    .await
}

/// Add or update one installation. Cancelling either dialog leaves it unchanged.
///
/// # Errors
/// Rejects unavailable storage, conflicting edits and invalid installations.
#[tauri::command]
pub async fn score_add_source(
    window: Window,
    kind: Client,
    custom_songs: bool,
    preserve_existing: Option<bool>,
) -> Reply<bool> {
    folders(window, move |profile, state, window| {
        let _dialog = state.picker.try_lock().map_err(|_| PICKER_BUSY)?;
        let title = match kind {
            Client::Stable => "Choose the osu!stable installation containing Songs or scores.db",
            Client::Lazer if custom_songs => {
                return Err("Custom Songs folders are for stable only.");
            }
            Client::Lazer => "Choose the osu!lazer folder containing client.realm",
        };
        let Some(root) = folder(window, title)? else {
            return Ok(false);
        };
        let songs = if custom_songs {
            let Some(songs) = folder(window, "Choose the custom Songs folder")? else {
                return Ok(false);
            };
            Some(songs)
        } else {
            None
        };
        let source = match kind {
            Client::Stable => Installation::Stable(&root, songs.as_deref()),
            Client::Lazer => Installation::Lazer(&root),
        };
        profile
            .add(source, preserve_existing != Some(true))
            .map_err(safe_error(STORAGE))?;
        Ok(true)
    })
    .await
}

/// Stop scanning a configured installation while preserving imported plays.
///
/// # Errors
/// Rejects stale IDs, active edits and storage failures.
#[tauri::command]
pub async fn score_remove_source(window: Window, id: String) -> Reply<()> {
    folders(window, move |profile, state, _| {
        let _edit = state.picker.try_lock().map_err(|_| PICKER_BUSY)?;
        profile.remove_source(&id).map_err(safe_error(
            "Could not remove that folder. Refresh the source list.",
        ))
    })
    .await
}

/// Transfer a complete UTF-8 history as binary data directly to the query worker.
///
/// # Errors
/// Rejects active writes, unreadable profiles and snapshots above 64 MiB.
#[tauri::command]
pub async fn score_snapshot(window: Window) -> Reply<Response> {
    library(window, |profile, state, _| {
        state.ensure_calculator(profile)?;
        profile
            .worker_snapshot()
            .map(Response::new)
            .map_err(|error| match error {
                Error::Storage(e) if e.kind() == ErrorKind::FileTooLarge => {
                    "This history exceeds the 64 MiB display limit. Your local data is preserved."
                }
                other => safe_error("Could not read the local score history.")(other),
            })
    })
    .await
}

fn public_report(mut report: Report) -> Report {
    for error in &mut report.errors {
        // The engine prefixes each folder failure with client and position.
        // Preserve those fields only when they parse as the expected values.
        let Some((prefix, cause)) = error.split_once(" — ") else {
            *error =
                "Some lazer media or collections could not be indexed. Close osu!lazer and rescan."
                    .into();
            continue;
        };
        let Some((client @ ("stable" | "lazer"), index)) = prefix.split_once(" folder ") else {
            *error = "Could not scan a configured folder.".into();
            continue;
        };
        let Ok(index) = index.parse::<usize>() else {
            *error = "Could not scan a configured folder.".into();
            continue;
        };
        let hint = if cause.contains("refresh collections") {
            "The collection file is unavailable or invalid. Any previous collections were kept."
        } else if cause.contains("Installation moved or unavailable") {
            "This folder moved or is offline. Reconnect the drive or select the folder again."
        } else if cause.contains("schema is unsupported") {
            "This version of the osu!lazer database is unsupported. Your previous scores were kept."
        } else if cause.contains("exceeds") {
            "The source or combined library exceeds the supported size limits."
        } else if client == "lazer" {
            "Close osu!lazer and check that client.realm is accessible and supported."
        } else {
            "Close osu!stable and check that scores.db is accessible and supported."
        };
        *error = format!("{client} folder {index} — {hint}");
    }
    report
}

/// Fetch cached tags, or explicitly analyze missing played revisions. The UI
/// cannot supply paths, hashes, model parameters or a community source.
///
/// # Errors
/// Reports a busy writer or a path-free history or tag storage error.
#[tauri::command]
pub async fn score_patterns(
    window: Window,
    analyze: bool,
    events: tauri::ipc::Channel<(usize, usize)>,
) -> Reply<score_engine::catalog::PatternTags> {
    let generation = window
        .state::<Managed>()
        .pattern_cancel
        .load(Ordering::Relaxed);
    library(window, move |profile, state, _| {
        let outcome = if analyze {
            let mut last = None::<Instant>;
            profile.pattern_tags(|done, total| {
                if state.pattern_cancel.load(Ordering::Relaxed) != generation {
                    return true;
                }
                if done == total || last.is_none_or(|t| t.elapsed() >= Duration::from_millis(125)) {
                    last = Some(Instant::now());
                    return events.send((done, total)).is_err();
                }
                false
            })
        } else {
            profile.cached_pattern_tags()
        };
        outcome.map_err(safe_error(
            "Could not read gameplay tags. Check the imported library and retry.",
        ))
    })
    .await
}

/// Stop this host's analysis at the next bounded batch. Other apps have
/// distinct cancellation generations and cached results remain available.
#[tauri::command]
pub fn score_cancel_patterns(state: tauri::State<'_, Managed>) {
    state.pattern_cancel.fetch_add(1, Ordering::Relaxed);
}

/// Run a scan through completion on a blocking worker.
///
/// # Errors
/// Rejects an empty source list, invalid checkpoint or competing operation.
#[tauri::command]
pub async fn score_scan(window: Window, mode: Scan) -> Reply<Report> {
    library(window, move |profile, _, _| {
        profile.scan(mode).map(public_report).map_err(safe_error(
            "Could not start the import. Check your sources and start a new scan.",
        ))
    })
    .await
}

/// Check saved plays without replacing an interrupted import. Maintenance is
/// scheduled separately so a score update never waits for the directory walk.
/// Returns no score report while a history choice is pending.
///
/// # Errors
/// Refuses an unconfigured profile, competing job or unavailable store.
#[tauri::command]
pub async fn score_update(window: Window, maintenance: bool) -> Reply<Option<Report>> {
    blocking(window, move |state, window| {
        let home = window.path().app_local_data_dir().map_err(|_| STORAGE)?;
        state.background_update(&home, state.history(&home), maintenance)
    })
    .await
}

/// Observe shared music publications without starting a profile, import or calculation.
///
/// # Errors
/// Returns a path-free error for an inaccessible catalog.
#[tauri::command]
pub async fn music_revision(window: Window) -> Reply<Option<String>> {
    blocking(window, |_, window| {
        let home = window.path().app_local_data_dir().map_err(|_| STORAGE)?;
        Profile::published_music_revision(&shared_home(&home)).map_err(safe_error(STORAGE))
    })
    .await
}

/// Import a native-selected stable score database without granting access to its folder.
///
/// # Errors
/// Rejects linked, unreadable, changing or unsupported databases and concurrent imports.
#[tauri::command]
pub async fn score_import_file(window: Window) -> Reply<Option<Report>> {
    library(window, |profile, state, window| {
        let _dialog = state.picker.try_lock().map_err(|_| PICKER_BUSY)?;
        let Some(selected) = window
            .dialog()
            .file()
            .set_parent(window)
            .set_title("Choose an osu!stable score database, including renamed copies")
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let file = selected.into_path().map_err(|_| LOCAL_ONLY)?;
        profile
            .import_score_file(&file)
            .map(public_report)
            .map(Some)
            .map_err(safe_error(
                "Choose a valid osu!stable score database. Renamed copies are supported.",
            ))
    })
    .await
}

/// Commands for an active scan or a saved interruption.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScanAction {
    /// Wait at the next checkpoint.
    Pause,
    /// Continue an active paused job.
    Resume,
    /// Keep completed folders and stop this job.
    Cancel,
    /// Clear an interrupted batch after restarting the application.
    Discard,
}

/// Pause, resume, cancel or discard a scan.
///
/// # Errors
/// Returns a path-free message if the operation is no longer available.
#[tauri::command]
pub async fn score_scan_control(window: Window, action: ScanAction) -> Reply<()> {
    library(window, move |profile, _, _| {
        match action {
            ScanAction::Pause => profile.control(Control::Pause),
            ScanAction::Resume => profile.control(Control::Resume),
            ScanAction::Cancel => profile.control(Control::Cancel),
            ScanAction::Discard => profile.discard_interrupted(),
        }
        .map_err(safe_error("This import no longer supports that action."))
    })
    .await
}

/// Poll scan and calculator status, including up to 1,000 committed updates.
///
/// # Errors
/// Returns a path-free message when progress cannot be read or encoded.
#[tauri::command]
pub async fn score_progress(window: Window) -> Reply<Response> {
    library(window, |profile, state, _| {
        state.ensure_calculator(profile)?;
        const FAILED: &str = "Could not read progress. Refresh the score history.";
        let bytes = profile.worker_progress().map_err(safe_error(FAILED))?;
        String::from_utf8(bytes)
            .map(Response::new)
            .map_err(|_| FAILED)
    })
    .await
}

/// Select the active local calculator and keep previous results.
///
/// # Errors
/// Rejects conflicting operations or failed settings changes.
#[tauri::command]
pub async fn score_calculator(window: Window, calculator: Calculator) -> Reply<()> {
    library(window, move |profile, _, _| {
        profile
            .select(calculator)
            .map_err(safe_error("Could not switch calculators."))
    })
    .await
}

/// Persist a hold on the lazer calculator or start pending work again.
///
/// # Errors
/// Rejects unavailable actions, conflicting jobs and storage failures.
#[tauri::command]
pub async fn score_calculator_control(window: Window, action: Control) -> Reply<()> {
    library(window, move |profile, _, _| {
        profile.control_calculator(action).map_err(safe_error(
            "Could not change the lazer calculation. Check the selected calculator.",
        ))
    })
    .await
}

/// A stable fingerprint or lazer record ID from the worker history.
#[derive(Deserialize)]
#[serde(try_from = "String")]
pub struct ScoreId(String);

impl TryFrom<String> for ScoreId {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        let valid = match value.split_once(':') {
            Some(("stable", key)) => key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit()),
            Some(("lazer", key)) => {
                (1..=128).contains(&key.len())
                    && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            }
            _ => false,
        };
        valid.then_some(Self(value)).ok_or("Invalid score ID.")
    }
}

/// Give the selected score and current page calculation priority.
///
/// # Errors
/// Rejects unavailable storage or an oversized page.
#[tauri::command]
pub async fn score_prioritize(window: Window, ids: Vec<ScoreId>) -> Reply<()> {
    if ids.len() > 128 {
        return Err("Prioritize at most 128 scores.");
    }
    library(window, move |profile, _, _| {
        profile.prioritize(ids.into_iter().map(|id| id.0).collect());
        Ok(())
    })
    .await
}

/// Read a confined image by score ID. Empty bytes indicate missing artwork.
///
/// # Errors
/// Rejects storage and media index failures.
#[tauri::command]
pub async fn score_artwork(window: Window, id: ScoreId) -> Reply<Response> {
    library(window, move |profile, state, _| {
        let _read = state.media.lock().map_err(|_| STORAGE)?;
        let image = profile
            .artwork(&id.0)
            .map_err(safe_error("Could not read the artwork."))?;
        Ok(Response::new(image.unwrap_or_default()))
    })
    .await
}

/// Read a confined audio track by score ID. Empty bytes indicate missing audio.
///
/// # Errors
/// Rejects unknown scores, unsupported formats and tracks above 32 MiB.
#[tauri::command]
pub async fn score_track(window: Window, id: ScoreId) -> Reply<Response> {
    library(window, move |profile, state, _| {
        let _read = state.media.lock().map_err(|_| STORAGE)?;
        let audio = profile.track_bytes(&id.0).map_err(safe_error(
            "Could not play this audio. Check the local track, its format and the 32 MiB limit.",
        ))?;
        Ok(Response::new(audio.unwrap_or_default()))
    })
    .await
}

/// Check local recordings only. Missing recordings leave their plays available.
///
/// # Errors
/// Rejects oversized batches and unreadable score libraries.
#[tauri::command]
pub async fn score_replays(window: Window, ids: Vec<ScoreId>) -> Reply<LocalReplays> {
    if ids.len() > 100 {
        return Err("Check at most 100 scores at a time.");
    }
    library(window, move |profile, state, _| {
        let _read = state.replay_reader.lock().map_err(|_| STORAGE)?;
        let ids: Vec<_> = ids.into_iter().map(|id| id.0).collect();
        profile
            .local_replays(&ids)
            .map_err(safe_error("Could not check local replay files."))
    })
    .await
}

/// Result of one explicit online replay check, without server diagnostics.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnlineReplay {
    state: OnlineState,
    retry_after: Option<u64>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum OnlineState {
    Available,
    Unavailable,
    NoId,
    Mismatch,
    RateLimited,
}

/// Resolve an official score link locally. Only an explicit Open action
/// hands the native resolver's URL to the system browser.
///
/// # Errors
/// Rejects unavailable libraries, missing online IDs and browser launch failures.
#[tauri::command]
pub async fn score_link(window: Window, id: ScoreId, open: Option<bool>) -> Reply<String> {
    library(window, move |profile, _, _| {
        const FAILED: &str = "No score link available. Check that the play has an online score ID.";
        let bytes = profile
            .request(Service::ScoreUrl(&id.0))
            .map_err(safe_error(FAILED))?;
        let url: String = serde_json::from_slice(&bytes).map_err(|_| FAILED)?;
        if open == Some(true) {
            opener::open_browser(url.as_str())
                .map_err(|_| "Could not open your browser. Try again or use Copy score link.")?;
        }
        Ok(url)
    })
    .await
}

/// Check online availability for one selected play using the shared connection.
///
/// # Errors
/// Rejects competing requests, unavailable credentials and API failures.
#[tauri::command]
pub async fn score_online_replay(window: Window, id: ScoreId) -> Reply<OnlineReplay> {
    library(window, move |profile, _, _| {
        const FAILED: &str =
            "Could not check this replay. Check your osu! API connection and retry.";
        let bytes = profile
            .request(Service::CheckOnline(&id.0))
            .map_err(safe_error(FAILED))?;
        serde_json::from_slice(&bytes).map_err(|_| FAILED)
    })
    .await
}

fn export_folder(profile: &Profile, selected: &Path) -> Reply<PathBuf> {
    let folder = selected.canonicalize().map_err(|_| LOCAL_ONLY)?;
    let inside = |root: &Path| {
        root.canonicalize()
            .is_ok_and(|root| folder.starts_with(root))
    };
    if profile.database().parent().is_some_and(inside)
        || profile
            .sources()
            .map_err(safe_error(STORAGE))?
            .iter()
            .any(|s| {
                inside(Path::new(&s.root))
                    || s.songs
                        .as_deref()
                        .is_some_and(|path| inside(Path::new(path)))
            })
    {
        return Err("Choose an export folder outside your game and profile folders.");
    }
    Ok(folder)
}

/// Export one validated recording to a chosen folder. Only online mode may download it.
///
/// # Errors
/// Rejects unsafe destinations, missing or mismatched recordings and I/O failures.
#[tauri::command]
pub async fn score_export_replay(window: Window, id: ScoreId, online: bool) -> Reply<bool> {
    library(window, move |profile, state, window| {
        let _dialog = state.picker.try_lock().map_err(|_| PICKER_BUSY)?;
        let Some(selected) = folder(window, "Choose a folder for the replay copy")? else {
            return Ok(false);
        };
        let folder = export_folder(profile, &selected)?;
        let action = if online {
            Service::ExportOnline(&id.0, &folder)
        } else {
            Service::Export(&id.0, &folder)
        };
        // The successful native response contains a private path.
        profile.request(action).map_err(safe_error(if online {
            "Replay export failed. Check your osu! API connection and destination."
        } else {
            "Local replay export failed. Check its availability and destination."
        }))?;
        Ok(true)
    })
    .await
}

const MAX_CSV_BYTES: usize = 32 << 20;
const CSV_FAILED: &str = "Could not save the CSV. Choose a writable folder and try again.";

fn save_csv(mut path: PathBuf, csv: &str) -> Reply<()> {
    if path.extension().is_none() {
        path.set_extension("csv");
    }
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("csv"))
        || path
            .file_name()
            .is_none_or(|name| name.as_encoded_bytes().contains(&b':'))
    {
        return Err("Choose a filename ending in .csv.");
    }
    let parent = path.parent().ok_or(LOCAL_ONLY)?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|_| CSV_FAILED)?;
    file.write_all(csv.as_bytes())
        .and_then(|()| file.as_file().sync_all())
        .map_err(|_| CSV_FAILED)?;
    file.persist_noclobber(path).map_err(|e| {
        if e.error.kind() == ErrorKind::AlreadyExists {
            "That file already exists. Choose a new CSV filename."
        } else {
            CSV_FAILED
        }
    })?;
    Ok(())
}

/// Save the query worker's CSV to a new local file via the native dialog.
///
/// # Errors
/// Rejects empty or oversized exports, other file types and existing files.
#[tauri::command]
pub async fn score_save_csv(window: Window, csv: String) -> Reply<bool> {
    if csv.is_empty() || csv.len() > MAX_CSV_BYTES || csv.contains('\0') {
        return Err("Choose a nonempty selection up to 32 MiB and retry the CSV export.");
    }
    blocking(window, move |state, window| {
        let _dialog = state.picker.try_lock().map_err(|_| PICKER_BUSY)?;
        let Some(file) = window
            .dialog()
            .file()
            .set_parent(window)
            .set_title("Save scores to a new CSV file")
            .add_filter("CSV", &["csv"])
            .set_file_name("scores.csv")
            .blocking_save_file()
        else {
            return Ok(false);
        };
        let path = file.into_path().map_err(|_| LOCAL_ONLY)?;
        // Closed-library and sample exports need no managed library. If one
        // is open, keep output out of its known game and profile directories.
        let profile = state.profile.lock().map_err(|_| STORAGE)?.clone();
        if let Some(profile) = profile {
            export_folder(&profile, path.parent().ok_or(LOCAL_ONLY)?)?;
        }
        save_csv(path, &csv)?;
        Ok(true)
    })
    .await
}

/// List lightweight, source-scoped collection labels.
///
/// # Errors
/// Returns a redacted error for unreadable index data.
#[tauri::command]
pub async fn music_collections(window: Window) -> Reply<Vec<score_engine::CollectionInfo>> {
    media_library(window, |profile, _, _| {
        profile
            .collections()
            .map_err(safe_error("Could not read the collection list."))
    })
    .await
}

/// Transfer one revision’s distinct member keys, never a full catalogue.
///
/// # Errors
/// A revision mismatch requires reselecting the collection.
#[tauri::command]
pub async fn music_members(window: Window, id: String, revision: String) -> Reply<Response> {
    media_library(window, move |profile, state, _| {
        let _read = state.media.lock().map_err(|_| STORAGE)?;
        profile
            .collection_members(&id, &revision)
            .map(Response::new)
            .map_err(safe_error(
                "The collection changed or was removed. Select it again.",
            ))
    })
    .await
}

/// Read a bounded music page, optionally filtered by collection.
///
/// # Errors
/// Rejects oversized, invalid or outdated selections.
#[tauri::command]
pub async fn music_songs(
    window: Window,
    query: score_engine::SongQuery,
) -> Reply<score_engine::SongPage> {
    media_library(window, move |profile, _, _| {
        profile.songs(&query).map_err(safe_error(
            "Could not load these songs. Check your search or refresh the library.",
        ))
    })
    .await
}

/// Search the shared beatmap catalog without opening score history.
///
/// # Errors
/// Requires an up-to-date folder grant and a valid, bounded page.
#[tauri::command]
pub async fn beatmap_search(
    window: Window,
    query: score_engine::catalog::Query,
) -> Reply<score_engine::catalog::Page> {
    media_library(window, move |profile, _, _| {
        profile.beatmaps(&query).map_err(safe_error(
            "Could not find these beatmaps. Check your folders and refresh the library.",
        ))
    })
    .await
}

/// Resolve an authorized local revision independent of scores.
///
/// # Errors
/// Returns only a safe media failure message.
#[tauri::command]
pub async fn music_track(window: Window, id: String) -> Reply<Response> {
    media_library(window, move |profile, state, _| {
        let _read = state.media.lock().map_err(|_| STORAGE)?;
        let data = profile.song_bytes(&id).map_err(safe_error(
            "Could not play this song. Check the local file and 32 MiB limit.",
        ))?;
        Ok(Response::new(data.unwrap_or_default()))
    })
    .await
}

/// Refresh only the collection snapshots, without visiting songs or scores.
///
/// # Errors
/// Rejects competing edits or an inaccessible profile without leaking paths.
#[tauri::command]
pub async fn music_refresh_collections(window: Window) -> Reply<score_engine::MusicReport> {
    media_library(window, |profile, _, _| {
        profile
            .refresh_collections()
            .map_err(safe_error("Could not refresh collections."))
    })
    .await
}

/// Refresh songs and collections using registered installations.
///
/// # Errors
/// Returns a path-free failure on storage or scan errors.
#[tauri::command]
pub async fn music_refresh(window: Window) -> Reply<score_engine::MusicReport> {
    media_library(window, |profile, _, _| {
        profile.refresh_music().map_err(safe_error(
            "Could not update the music library. Check your installations and try again.",
        ))
    })
    .await
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::fs;

    type Test = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn pending_history_allows_media_maintenance_but_busy_profiles_never_fall_back() -> Test {
        let sandbox = tempfile::tempdir()?;
        let home = sandbox.path().join("dev.acrawford.osu-toolbox");
        let shared = shared_home(&home);
        let game = sandbox.path().join("stable");
        let songs = game.join("Songs");
        fs::create_dir_all(&songs)?;
        fs::write(
            songs.join("map.osu"),
            b"osu file format v14\n[General]\nAudioFilename: a.ogg\n[Metadata]\nTitle:Unplayed\n",
        )?;
        fs::write(songs.join("a.ogg"), b"OggSfixture")?;
        FolderRegistry::open(&shared)?.add(Installation::Stable(&game, None), false)?;
        let state = Managed::default();
        assert!(
            state
                .background_update(&home, Err(Error::Busy), true)
                .is_err()
        );
        assert!(
            state
                .background_update(&home, Err(Error::Choice), false)?
                .is_none()
        );
        assert_eq!(Profile::published_music_revision(&shared)?, None);
        assert!(
            state
                .background_update(&home, Err(Error::Choice), true)?
                .is_none()
        );
        let other = Managed::default();
        let peer = other.open_media(&home)?;
        let page = peer.songs(&score_engine::SongQuery {
            limit: 1,
            ..Default::default()
        })?;
        assert_eq!(page.tracks[0].title, "Unplayed");
        assert!(!shared.join("score-explorer-v1").exists());
        assert_eq!(peer.play_count()?, 0);
        Ok(())
    }

    #[test]
    fn hosts_share_game_folders_and_score_history() -> Test {
        let sandbox = tempfile::tempdir()?;
        let game = sandbox.path().join("private-stable");
        let songs = sandbox.path().join("custom-songs");
        fs::create_dir(&game)?;
        fs::create_dir(&songs)?;
        let scores = game.join("scores.db");
        let mut empty = 20171101_u32.to_le_bytes().to_vec();
        empty.extend(0_u32.to_le_bytes());
        fs::write(&scores, &empty)?;
        let home = sandbox.path().join("dev.acrawford.osu-toolbox");
        let host = Managed::default();
        let profile = host.open(&home)?;
        assert!(Arc::ptr_eq(&profile, &host.open(&home)?));
        let standalone = Managed::default().open(
            &sandbox
                .path()
                .join("dev.acrawford.osu-toolbox.score-explorer"),
        )?;
        profile.wait_for_calculator()?;
        standalone.wait_for_calculator()?;
        profile.add(Installation::Stable(&game, Some(&songs)))?;
        assert_eq!(profile.database(), standalone.database());
        profile.wait_for_calculator()?;
        standalone.wait_for_calculator()?;
        assert_eq!(profile.sources()?, standalone.sources()?);
        let saved = &standalone.sources()?[0];
        assert_eq!(
            serde_json::to_value(sources(profile.sources()?)?)?,
            json!([{"id": saved.id(),"kind":"stable","path":saved.root,"customSongs":true,"songsPath":saved.songs,"available":true,"scoreDestination":true}])
        );
        let report = profile.scan(Scan::Incremental)?;
        assert_eq!(report.completed, 1);
        profile.wait_for_calculator()?;
        let history: Value = serde_json::from_slice(&profile.worker_snapshot()?)?;
        assert_eq!(history["scores"], json!([]));
        assert_eq!(history["gameSources"], json!([]));
        assert!(history["lazerRoot"].is_null());
        assert!(!history.to_string().contains("private-stable"));
        let progress: Value = serde_json::from_slice(&profile.worker_progress()?)?;
        assert_eq!(progress["scan"]["phase"], "idle");
        assert_eq!(progress["calculation"]["running"], false);
        assert_eq!(progress["calculation"]["message"], "");
        assert!(export_folder(&profile, &songs).is_err());
        assert!(export_folder(&profile, &game).is_err());
        assert!(
            export_folder(
                &profile,
                profile.database().parent().ok_or("missing profile")?
            )
            .is_err()
        );
        assert!(export_folder(&profile, sandbox.path()).is_ok());
        let offline = game.join("offline.db");
        fs::rename(&scores, &offline)?;
        // A custom Songs folder remains usable for listening without any scores.
        assert!(sources(profile.sources()?)?[0].available);
        fs::remove_dir(&songs)?;
        assert!(!sources(profile.sources()?)?[0].available);
        profile.remove(0)?;
        assert_eq!(fs::read(offline)?, empty);
        Ok(())
    }

    #[test]
    fn initial_calculation_is_deferred_until_peer_releases_the_job() -> Test {
        let sandbox = tempfile::tempdir()?;
        let home = sandbox.path().join("dev.acrawford.osu-toolbox");
        let state = Managed::default();
        let profile = state.open(&home)?;
        let lock = fs::File::open(profile.database().with_file_name("jobs.lock"))?;
        lock.try_lock()?;
        state.ensure_calculator(&profile)?;
        assert!(!*state.calculator_started.lock().map_err(|_| "poisoned")?);
        profile.worker_snapshot()?;
        drop(lock);
        state.ensure_calculator(&profile)?;
        profile.wait_for_calculator()?;
        assert!(*state.calculator_started.lock().map_err(|_| "poisoned")?);
        Ok(())
    }

    #[test]
    fn diagnostics_and_replay_paths_never_enter_public_results() -> Test {
        let report = public_report(Report {
            completed: 1,
            skipped_folders: 0,
            errors: vec![
                "stable folder 2 — inaccessible C:/private".into(),
                "lazer folder 3 — this osu!lazer schema is unsupported, private".into(),
                "private folder 19 — private".into(),
                "lazer folder private — private".into(),
                "private /home/account".into(),
            ],
            cancelled: false,
            skipped: false,
            new_scores: 4,
            calculated: 0,
            reused: 0,
            unchanged: 0,
            elapsed_ms: 78,
        });
        let encoded = serde_json::to_value(report)?;
        assert!(!encoded.to_string().contains("private"));
        assert_eq!(encoded["newScores"], 4);
        assert!(
            encoded["errors"][0]
                .as_str()
                .is_some_and(|s| s.contains("stable folder 2"))
        );
        assert!(
            encoded["errors"][1]
                .as_str()
                .is_some_and(|s| s.contains("database is unsupported"))
        );
        let online: OnlineReplay = serde_json::from_value(json!({
            "state":"rate-limited", "message":"private", "retryAfter":9,
        }))?;
        assert_eq!(
            serde_json::to_value(online)?,
            json!({"state":"rate-limited","retryAfter":9})
        );
        assert_eq!(
            safe_error("retry")(Error::Operation("private".into())),
            "retry"
        );
        Ok(())
    }

    #[test]
    fn ids_accept_generated_keys_and_reject_paths_and_oversized_input() {
        for key in ["lazer:0123-4567", "stable:fd504c8ed931e77a3dcfce8330f23a40"] {
            assert!(serde_json::from_value::<ScoreId>(json!(key)).is_ok());
        }
        for key in [
            "",
            "stable:1",
            "lazer:../../private",
            "lazer:C:\\private",
            "lazer:",
        ] {
            assert!(serde_json::from_value::<ScoreId>(json!(key)).is_err());
        }
        assert!(ScoreId::try_from(format!("lazer:{}", "x".repeat(129))).is_err());
    }

    #[test]
    fn csv_save_is_utf8_and_never_overwrites_an_existing_file() -> Test {
        let sandbox = tempfile::tempdir()?;
        let name = sandbox.path().join("scores");
        let path = name.with_extension("csv");
        let text = "\u{feff}Player,Title\r\nFox,雪\r\n";
        save_csv(name, text)?;
        assert!(save_csv(path.clone(), "replacement").is_err());
        assert_eq!(fs::read_to_string(path)?, text);
        assert!(save_csv(sandbox.path().join("wrong.extension"), text).is_err());
        assert_eq!(fs::read_dir(sandbox.path())?.count(), 1);
        Ok(())
    }
}
