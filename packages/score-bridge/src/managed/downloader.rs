//! Native folder grants and bounded online work for Score Downloader.
use super::{
    FolderRegistry, PICKER_BUSY, Reply, STORAGE, Window, blocking, folder, media_library,
    shared_home,
};
use score_engine::ReplayDestination;
use serde::Serialize;
use std::time::{Duration, Instant};
use std::{
    hash::{BuildHasher, RandomState},
    sync::{Mutex, RwLock},
};
use tauri::Manager;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

struct Batch {
    token: String,
    destinations: Vec<score_engine::ImportGrant>,
    remaining: u32,
    expires: Instant,
}

const BUSY: &str = "Wait for the current replay to finish saving.";
const CHOOSE: &str = "Choose a replay folder first.";

struct RatingInput {
    id: String,
    checksum: String,
    mode: u8,
    mods: String,
    lazer: bool,
}

#[derive(Default)]
pub(super) struct Session {
    ratings: Mutex<std::collections::VecDeque<RatingInput>>,
    folder: RwLock<Option<(String, ReplayDestination)>>,
    transfers: [Mutex<()>; 3],
    search: Mutex<()>,
    batch: Mutex<Option<Batch>>,
    pub(super) play: Mutex<Option<(String, score_engine::PreparedPlay)>>,
}

#[derive(Serialize)]
/// A session-only choice with a display label and no directory path.
pub struct Selection {
    token: String,
    name: String,
}

fn registry(window: &Window) -> Reply<FolderRegistry> {
    let home = window.path().app_local_data_dir().map_err(|_| STORAGE)?;
    FolderRegistry::open(&shared_home(&home)).map_err(|_| STORAGE)
}

fn main_window(window: &Window) -> Reply<()> {
    if window.label() == "main" {
        Ok(())
    } else {
        Err("Open Score Downloader in the main window.")
    }
}

impl Session {
    fn transfer(&self) -> Reply<std::sync::MutexGuard<'_, ()>> {
        self.transfers
            .iter()
            .find_map(|slot| slot.try_lock().ok())
            .ok_or(BUSY)
    }
    fn remember<'a>(
        &self,
        mode: u8,
        scores: impl Iterator<Item = &'a osu_api::PublicScore>,
    ) -> Reply<()> {
        let mut ratings = self.ratings.lock().map_err(|_| STORAGE)?;
        for score in scores {
            if let (Some(checksum), Some(mods)) = (&score.checksum, &score.rating_mods) {
                ratings.push_front(RatingInput {
                    id: score.id.clone(),
                    checksum: checksum.clone(),
                    mode,
                    mods: mods.clone(),
                    lazer: score.gameplay_lazer,
                });
            }
        }
        ratings.truncate(200);
        Ok(())
    }
}

/// Read a global leaderboard without opening the local library.
///
/// # Errors
/// Rejects invalid difficulties, concurrent searches and unavailable score lists.
#[tauri::command]
pub async fn downloader_leaderboard(
    window: Window,
    id: u32,
    mode: u8,
) -> Result<Vec<osu_api::LeaderboardEntry>, String> {
    main_window(&window)?;
    blocking(window, move |state, _| {
        let _search = state
            .downloader
            .search
            .try_lock()
            .map_err(|_| "A search is already running.")?;
        let result = osu_api::OsuApi::default().beatmap_scores(id, mode);
        if let Ok(rows) = &result {
            state
                .downloader
                .remember(mode, rows.iter().map(|row| &row.play))?;
        }
        Ok(result)
    })
    .await?
    .map_err(|err| match err {
        osu_api::Error::Http(404) => {
            "Beatmap or leaderboard unavailable. Check the difficulty ID and mode.".into()
        }
        _ => err.to_string(),
    })
}

/// Resolve the player and fetch one public score page without opening a history.
///
/// # Errors
/// Rejects invalid searches, denied access, invalid responses and concurrent lookups.
#[tauri::command]
pub async fn downloader_scores(
    window: Window,
    username: String,
    mode: u8,
    category: osu_api::ScoreCategory,
    offset: u32,
) -> Result<osu_api::ScorePage, String> {
    main_window(&window)?;
    blocking(window, move |state, _| {
        let _search = state
            .downloader
            .search
            .try_lock()
            .map_err(|_| "A player search is already running.")?;
        let result =
            osu_api::OsuApi::default().user_scores(&username, mode, category, offset, || false);
        if let Ok(page) = &result {
            state.downloader.remember(mode, page.scores.iter())?;
        }
        Ok(result)
    })
    .await?
    .map_err(|err| match err {
        osu_api::Error::Http(404) => {
            "Player or score list unavailable. Check the username and mode.".into()
        }
        _ => err.to_string(),
    })
}

/// Rating of an installed revision, when the selected mods are supported.
#[derive(Serialize)]
pub struct MapRating {
    rating: Option<score_engine::PlayRating>,
}

/// Verify one exact installed revision using the shared catalog.
///
/// # Errors
/// Rejects malformed revisions and inaccessible game folders.
#[tauri::command]
pub async fn downloader_map(
    window: Window,
    checksum: String,
    score_id: String,
) -> Reply<Option<MapRating>> {
    main_window(&window)?;
    if checksum.len() != 32 || !checksum.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid beatmap revision.");
    }
    media_library(window, move |profile, state, _| {
        let _read = state.replay_reader.lock().map_err(|_| STORAGE)?;
        let Some(bytes) = profile.beatmap_bytes(&checksum).map_err(|_| STORAGE)? else {
            return Ok(None);
        };
        drop(_read);
        let inputs = state.downloader.ratings.lock().map_err(|_| STORAGE)?;
        let input = inputs
            .iter()
            .find(|i| i.id == score_id && i.checksum == checksum)
            .map(|i| (i.mode, i.mods.clone(), i.lazer));
        drop(inputs);
        let rating = input.and_then(|(mode, mods, lazer)| {
            score_engine::play_rating(&bytes, mode, 0, &mods, lazer)
        });
        Ok(Some(MapRating { rating }))
    })
    .await
}

/// Replace the native export grant after a successful directory selection.
///
/// # Errors
/// Rejects inaccessible or unsafe locations and overlapping native operations.
#[tauri::command]
pub async fn downloader_folder(window: Window) -> Result<Option<Selection>, String> {
    main_window(&window)?;
    blocking(window, |state, window| {
        let _picker = state.picker.try_lock().map_err(|_| PICKER_BUSY)?;
        let mut grant = state.downloader.folder.try_write().map_err(|_| BUSY)?;
        let Some(path) = folder(window, "Save replays outside your osu! folders")? else {
            return Ok(Ok(None));
        };
        let registry = registry(window)?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Selected folder")
            .to_string();
        let token = format!("{:016x}", RandomState::new().hash_one("replay folder"));
        Ok(
            ReplayDestination::select(&registry, &path).map(|destination| {
                *grant = Some((token.clone(), destination));
                Some(Selection { token, name })
            }),
        )
    })
    .await?
}

/// Fetch, verify and publish one replay under its decimal score ID.
///
/// # Errors
/// Rejects stale grants, excess transfers, invalid recordings and connection errors.
#[tauri::command]
pub async fn downloader_save(window: Window, token: String, id: String) -> Result<String, String> {
    main_window(&window)?;
    blocking(window, move |state, window| {
        let _slot = state.downloader.transfer()?;
        let grant = state.downloader.folder.try_read().map_err(|_| BUSY)?;
        let (_, destination) = grant
            .as_ref()
            .filter(|(key, _)| *key == token)
            .ok_or(CHOOSE)?;
        Ok(destination.save(&registry(window)?, &id))
    })
    .await?
}

/// Confirm the resolved native destination once for a bounded batch.
///
/// # Errors
/// Rejects stale registrations, concurrent work and excessive batch sizes.
#[tauri::command]
pub async fn downloader_authorize(
    window: Window,
    target: String,
    secondary: Option<String>,
    count: u32,
) -> Result<Option<String>, String> {
    main_window(&window)?;
    if !(1..=1200).contains(&count)
        || target.len() > 256
        || secondary.as_ref().is_some_and(|s| s.len() > 256)
    {
        return Err("Select up to 1,200 replays for import.".into());
    }
    super::library(window, move |profile, state, window| {
        let _picker = state.picker.try_lock().map_err(|_| PICKER_BUSY)?;
        let mut batch = state.downloader.batch.try_lock().map_err(|_| BUSY)?;
        *batch = None;
        let mut destinations = Vec::new();
        for target in std::iter::once(target).chain(secondary) {
            let mut destination = match profile.import_destination(&target) {
                Ok(grant) => grant,
                Err(err) => return Ok(Err(err)),
            };
            if destination.needs_launcher() {
                let Some(chosen) = window
                    .dialog()
                    .file()
                    .set_parent(window)
                    .set_title("Choose your installed osu!lazer application for this batch")
                    .blocking_pick_file()
                else {
                    return Ok(Ok(None));
                };
                let path = chosen.into_path().map_err(|_| super::LOCAL_ONLY)?;
                if let Err(e) = destination.choose_launcher(&path) {
                    return Ok(Err(e));
                }
            }
            destinations.push(destination);
        }
        destinations.sort_by_key(|g| !g.is_stable());
        if destinations.len() == 2 && destinations[0].is_stable() == destinations[1].is_stable() {
            return Err("Choose one installation per game.");
        }
        // Count registered sources here too. An offline first installation
        // must never silently redirect a batch to a second stable database.
        let single = profile
            .sources()
            .map_err(super::safe_error(STORAGE))?
            .iter()
            .filter(|s| s.score_destination())
            .count() == 1
            && destinations.len() == 1;
        let confirmed = single || window
            .dialog()
            .message(format!(
                "Import up to {count} public replay(s)? Download missing mapsets and install them before each replay. Lazer opens mapsets and replays through its launcher.\n\n{}",
                destinations.iter().map(score_engine::ImportGrant::description).collect::<Vec<_>>().join("\n\n")
            ))
            .title("Confirm game import")
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::YesNo)
            .parent(window)
            .blocking_show();
        if !confirmed {
            return Ok(Ok(None));
        }
        let token = format!(
            "{:016x}{:016x}",
            RandomState::new().hash_one("batch"),
            RandomState::new().hash_one("destination")
        );
        *batch = Some(Batch {
            token: token.clone(),
            destinations,
            remaining: count,
            expires: Instant::now() + Duration::from_secs(4 * 3600),
        });
        Ok(Ok(Some(token)))
    })
    .await?
}

/// Per-client summary for a single verified recording.
#[derive(Serialize)]
pub struct ImportResult {
    message: String,
    failed: bool,
    partial: bool,
    retry: Option<&'static str>,
    pending: bool,
    ready: bool,
    recovered: bool,
}

/// Import into the confirmed registered game using an opaque session token.
///
/// # Errors
/// An invalid, unsupported, expired or changed destination will not be used.
#[tauri::command]
pub async fn downloader_import(
    window: Window,
    id: String,
    target: String,
    progress: tauri::ipc::Channel<String>,
) -> Result<ImportResult, String> {
    main_window(&window)?;
    super::library(window, move |profile, state, _| {
        let _slot = state.downloader.transfer()?;
        let valid = |b: &Batch| b.token == target && b.remaining > 0 && Instant::now() < b.expires;
        if !state
            .downloader
            .batch
            .lock()
            .map_err(|_| BUSY)?
            .as_ref()
            .is_some_and(valid)
        {
            return Err("Confirm the game destination again to resume this batch.");
        }
        let report = |stage: &'static str| {
            let _ = progress.send(stage.to_owned());
        };
        report("Downloading replay");
        let recording = match profile.download_public(&id) {
            Ok(play) => play,
            Err(e) => return Ok(Err(e)),
        };
        report("Waiting to install");
        let _exclusive = state.downloader.folder.write().map_err(|_| BUSY)?;
        let mut batch = state.downloader.batch.lock().map_err(|_| BUSY)?;
        let grant = batch
            .as_mut()
            .filter(|b| valid(b))
            .ok_or("Confirm the game destination again to resume this batch.")?;
        let play = match profile.install_public(recording, &grant.destinations, report) {
            Ok(p) => p,
            Err(e) => return Ok(Err(e)),
        };
        grant.remaining -= 1;
        let result = ImportResult {
            message: play.message.clone(),
            failed: play.failed,
            partial: play.partial,
            retry: play.retry,
            pending: play.pending,
            ready: play.chart.is_some(),
            recovered: play.recovered,
        };
        *state.downloader.play.lock().map_err(|_| STORAGE)? =
            Some((format!("https://osu.ppy.sh/scores/{id}"), play));
        Ok(Ok(result))
    })
    .await?
}
