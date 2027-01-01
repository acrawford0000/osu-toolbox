//! Replay Viewer IPC for both desktop hosts. The webview never supplies a path.
//!
//! Register [on_window_event] on the host builder. A native drop emits
//! `viewer-drop` or `studio-drop` with a typed, path-free offer. Confirm the intended action
//! within one minute. A newer drop replaces it and it can be consumed only once.
pub(super) mod drops;
mod maps;
mod performance;
pub use performance::*;

use drops::Drops;
pub use drops::*;

use super::{
    LOCAL_ONLY, Managed, PICKER_BUSY, Reply, STORAGE, ScoreId, archive, blocking, safe_error,
    shared_home, verifier,
};
use maps::Located;
use osu_replay::{Beatmap, Replay};
use score_engine::{Profile, ReplayAttempt, ReplayDownloadError, ReplayPlayer};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};
use tauri::{Manager, Window, ipc::Response};
use tauri_plugin_dialog::DialogExt;

const CANCELLED: &str = "Replay loading was cancelled.";
const MISSING: &str = "The local replay is missing or does not match the score. Check the game folders or try online.";
const MEDIA_ERROR: &str = "This beatmap's media is missing or unreadable.";
const MODE_ERROR: &str = "This beatmap belongs to a different game mode than the recorded replay.";
const MAX_JSON: usize = 32 << 20;

#[derive(Default)]
struct Requests {
    generation: AtomicUsize,
    online: Mutex<()>,
    search_generation: AtomicUsize,
    waveform: Mutex<()>,
    performance: Mutex<()>,
    difficulty: Mutex<()>,
}

// Studio and Replay Viewer can both remain mounted in the Toolbox window.
// Capture the owner at invocation, before a navigation can change the active app.
#[derive(Clone, Copy)]
struct Generation {
    studio: bool,
    sequence: usize,
}

#[derive(Default)]
pub(super) struct Session {
    viewer: Requests,
    studio: Requests,
    drops: Mutex<Drops>,
    attempts: Mutex<()>,
    // Retain just the native grants for the two most recently located revisions.
    maps: Mutex<Vec<Located>>,
}

impl Session {
    fn requests(&self, studio: bool) -> &Requests {
        if studio { &self.studio } else { &self.viewer }
    }

    fn next(&self, studio: bool) -> Generation {
        let sequence = self
            .requests(studio)
            .generation
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1);
        Generation { studio, sequence }
    }

    fn current(&self, studio: bool) -> Generation {
        let sequence = self.requests(studio).generation.load(Ordering::Relaxed);
        Generation { studio, sequence }
    }

    fn stale(&self, generation: Generation) -> bool {
        self.current(generation.studio).sequence != generation.sequence
    }

    fn begin_open(&self, source: &Source, studio: bool) -> Reply<(Generation, Option<PathBuf>)> {
        // A revoked, expired or wrong-app grant must not cancel an existing load.
        let dropped = match source {
            Source::Dropped(token) => Some(
                self.drops
                    .lock()
                    .map_err(|_| STORAGE)?
                    .replay_for(*token, studio)?,
            ),
            _ => None,
        };
        Ok((self.next(studio), dropped))
    }

    fn located(&self, hash: &str) -> Reply<Option<Located>> {
        let maps = self.maps.lock().map_err(|_| STORAGE)?;
        Ok(maps.iter().find(|m| m.hash == hash).cloned())
    }

    fn locate(
        &self,
        generation: Generation,
        path: &Path,
        hash: &str,
        mode: u8,
        mods: u32,
    ) -> Reply<Response> {
        let cancelled = || self.stale(generation);
        if cancelled() {
            return Err(CANCELLED);
        }
        let (located, bytes) = Located::choose(path, hash, cancelled)?;
        let map = map_for_replay(&bytes, mode, mods, cancelled)?;
        let response = json(&map)?;
        let mut maps = self.maps.lock().map_err(|_| STORAGE)?;
        if cancelled() {
            return Err(CANCELLED);
        }
        maps.retain(|m| m.hash != hash);
        maps.insert(0, located);
        maps.truncate(2);
        Ok(response)
    }
}

/// Apply the same file and asset checks as the native skin picker.
///
/// # Errors
/// Rejects stale grants, replay tokens and malformed skins.
#[tauri::command]
pub async fn viewer_skin_drop(
    window: Window,
    token: u32,
) -> Reply<std::collections::BTreeMap<String, String>> {
    blocking(window, move |state, _| {
        let (path, folder) = state
            .viewer
            .drops
            .lock()
            .map_err(|_| STORAGE)?
            .skin(token)?;
        dropped_skin(&path, folder)
    })
    .await
}

fn dropped_skin(path: &Path, folder: bool) -> Reply<std::collections::BTreeMap<String, String>> {
    if folder {
        // A grant refers to the original root. Do not resolve a replacement
        // alias as though the user had selected a fresh directory.
        super::skins::load_folder(path)
    } else {
        drops::check_parent(path)?;
        super::skins::load(path, false)
    }
}

/// An exact revision, normalized once before catalog or session access.
#[derive(Debug, Deserialize)]
#[serde(try_from = "String")]
pub struct Revision(String);

impl TryFrom<String> for Revision {
    type Error = &'static str;
    fn try_from(mut value: String) -> Reply<Self> {
        if value.len() != 32 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("Invalid beatmap revision.");
        }
        value.make_ascii_lowercase();
        Ok(Self(value))
    }
}

/// Supported local media associated with one difficulty.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    /// Compressed audio track.
    Audio,
    /// Bounded JPEG or PNG background.
    Background,
}

#[derive(Serialize)]
struct Playback {
    replay: PlaybackReplay,
    beatmap: Option<Beatmap>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlaybackReplay {
    #[serde(flatten)]
    recording: Replay,
    #[serde(skip_serializing_if = "Option::is_none")]
    stars: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    player_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    player_id_inferred: Option<bool>,
}

// Build the JSON response on the blocking worker and stop serializing at the
// aggregate IPC limit. Returning JSON directly avoids a second large copy.
#[derive(Default)]
struct Json<const LIMIT: usize>(Vec<u8>);

impl<const LIMIT: usize> Write for Json<LIMIT> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > LIMIT - self.0.len() {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) fn json(value: &impl Serialize) -> Reply<Response> {
    limited_json::<MAX_JSON>(value)
}

fn limited_json<const LIMIT: usize>(value: &impl Serialize) -> Reply<Response> {
    let mut output = Json::<LIMIT>::default();
    serde_json::to_writer(&mut output, value)
        .map_err(|_| "This recording exceeds the 32 MiB viewer response limit.")?;
    Ok(Response::new(
        String::from_utf8(output.0).map_err(|_| "Could not encode this replay.")?,
    ))
}

fn extension(path: &Path, kind: &str) -> bool {
    path.extension()
        .is_some_and(|value| value.eq_ignore_ascii_case(kind))
}

fn select(
    state: &Managed,
    window: &Window,
    title: &str,
    extensions: &[&str],
) -> Reply<Option<PathBuf>> {
    let _dialog = state.picker.try_lock().map_err(|_| PICKER_BUSY)?;
    window
        .dialog()
        .file()
        .set_parent(window)
        .set_title(title)
        .add_filter("osu!", extensions)
        .blocking_pick_file()
        .map(|file| file.into_path().map_err(|_| LOCAL_ONLY))
        .transpose()
}

fn file_bytes(path: &Path) -> Reply<Vec<u8>> {
    if !path.is_absolute() || !extension(path, "osr") {
        return Err("Select an .osr file.");
    }
    osu_media::read_file(path, osu_replay::MAX_REPLAY_BYTES).map_err(|error| match error.kind() {
        io::ErrorKind::FileTooLarge => "This replay exceeds 64 MiB.",
        io::ErrorKind::NotFound => "This recording was moved or deleted.",
        _ => "Could not read the selected recording. Choose a regular local .osr file.",
    })
}

fn decode_error(error: osu_replay::Error) -> &'static str {
    use osu_replay::Error;
    match error {
        Error::Empty => "This recording contains no playable inputs.",
        Error::Limit => "This file exceeds the replay viewer’s size or complexity limits.",
        Error::Checksum => "This recording does not contain a valid beatmap checksum.",
        Error::Frames => "The recorded inputs are damaged or incomplete.",
        Error::Extension => "The lazer replay details are damaged or incomplete.",
        Error::Beatmap => "The beatmap is damaged or contains no playable objects.",
        Error::Cancelled => CANCELLED,
        _ => "The replay header is damaged or incomplete.",
    }
}

fn online_error(error: ReplayDownloadError) -> &'static str {
    use osu_api::Error;
    match error {
        ReplayDownloadError::InvalidLink => "Paste an official https://osu.ppy.sh/scores/ link.",
        ReplayDownloadError::Missing => "This score has no public replay available.",
        ReplayDownloadError::NoId => "This score has no usable online ID.",
        ReplayDownloadError::Mismatch => {
            "The recording from osu! does not match the selected score."
        }
        ReplayDownloadError::Api(Error::Http(401 | 403) | Error::Rejected) => {
            "osu! denied access to this replay. Check your connection in Settings."
        }
        ReplayDownloadError::Api(Error::Disconnected) => {
            "Connect to the osu! API in Settings to open an online replay."
        }
        ReplayDownloadError::Api(Error::RateLimited(_)) => {
            "The osu! API rate limit was reached. Try again later."
        }
        ReplayDownloadError::Api(Error::Network) => {
            "Could not reach osu! Check your internet connection."
        }
        ReplayDownloadError::Api(_) => {
            "Could not download this recording. Check the osu! connection and try again."
        }
    }
}

/// Score identifiers and path-free handles for exported files.
/// Export grants are rechecked against current installations on every open.
#[derive(Debug, Deserialize)]
#[serde(try_from = "String")]
pub struct RecordingId(String);

impl TryFrom<String> for RecordingId {
    type Error = &'static str;
    fn try_from(value: String) -> Reply<Self> {
        if let Some(key) = value.strip_prefix("export:") {
            if key.len() == 64
                && key
                    .bytes()
                    .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
            {
                return Ok(Self(value));
            }
            return Err("Invalid recording ID.");
        }
        ScoreId::try_from(value).map(|id| Self(id.0))
    }
}

pub(super) enum Source {
    ManagedCopy(String, String),
    Picker,
    Dropped(u32),
    Library(RecordingId, Option<String>),
    Online(ScoreId),
    Link(String),
}

pub(super) async fn open(window: Window, source: Source, studio: Option<bool>) -> Reply<Response> {
    let (generation, dropped) = window
        .state::<Managed>()
        .viewer
        .begin_open(&source, studio.unwrap_or_default())?;
    blocking(window, move |state, window| {
        let path = match &source {
            Source::Picker => select(state, window, "Open replay", &["osr"])?,
            _ => dropped,
        };
        // A slow network request must never prevent opening a local recording.
        let _read = if matches!(source, Source::Link(_) | Source::Online(_)) {
            state
                .viewer
                .requests(generation.studio)
                .online
                .try_lock()
                .map_err(|_| "An online replay request is still in progress.")?
        } else {
            state.replay_reader.lock().map_err(|_| STORAGE)?
        };
        if state.viewer.stale(generation) {
            return Err(CANCELLED);
        }
        let home = window.path().app_local_data_dir().ok();
        let bytes = match source {
            Source::Online(id) => state
                .open(home.as_deref().ok_or(STORAGE)?)?
                .online_replay_bytes(&id.0)
                .map_err(online_error)?,
            Source::Link(link) => {
                let cached = state
                    .downloader
                    .play
                    .lock()
                    .map_err(|_| STORAGE)?
                    .as_ref()
                    .filter(|(url, _)| *url == link)
                    .map(|(_, p)| p.bytes.clone());
                match cached {
                    Some(bytes) => bytes,
                    None => score_engine::replay_from_link(&link).map_err(online_error)?,
                }
            }
            Source::ManagedCopy(key, copy) => search_profile(
                state,
                home.as_deref().ok_or(STORAGE)?,
            )?
            .open_recording(&key, &copy)
            .map_err(safe_error(STORAGE))?
            .ok_or("This copy changed or is unavailable. Return to Replay Manager and refresh.")?,
            Source::Library(id, client) => search_profile(state, home.as_deref().ok_or(STORAGE)?)?
                .open_replay_result(&id.0, client.as_deref())
                .map_err(safe_error(STORAGE))?
                .ok_or(MISSING)?,
            Source::Picker | Source::Dropped(_) => {
                let Some(path) = path else { return json(&()) };
                if matches!(source, Source::Dropped(_)) {
                    drops::check_parent(&path)?;
                }
                file_bytes(&path)?
            }
        };
        playback(state, generation, home.as_deref(), bytes)
    })
    .await
}

fn map_for_replay(
    bytes: &[u8],
    mode: u8,
    mods: u32,
    cancelled: impl Fn() -> bool,
) -> Reply<Beatmap> {
    let map = osu_replay::beatmap_with_cancel(bytes, &cancelled).map_err(decode_error)?;
    // Only a native standard beatmap can be converted to another ruleset.
    if mode > 3 || (map.mode != 0 && map.mode != mode) {
        return Err(MODE_ERROR);
    }
    map.for_replay(bytes, mode, mods, cancelled)
        .map_err(decode_error)
}

fn playback_chart(state: &Managed, home: Option<&Path>, hash: &str) -> Reply<Option<Vec<u8>>> {
    // Selected files work without a profile. A stale grant, inaccessible
    // catalog or missing installation leaves Locate beatmap available.
    let located = state.viewer.located(hash)?;
    Ok(located
        .and_then(|m| m.read(None).ok())
        .or_else(|| {
            let profile = state.open_media(home?).ok()?;
            profile.beatmap_bytes(hash).ok().flatten()
        })
        .or_else(|| {
            state
                .downloader
                .play
                .lock()
                .ok()?
                .as_ref()
                .filter(|(_, p)| p.hash == hash)?
                .1
                .chart
                .clone()
        }))
}

fn playback(
    state: &Managed,
    generation: Generation,
    home: Option<&Path>,
    bytes: Vec<u8>,
) -> Reply<Response> {
    let cancelled = || state.viewer.stale(generation);
    let replay = osu_replay::decode_with_cancel(&bytes, cancelled).map_err(decode_error)?;
    drop(bytes);
    if cancelled() {
        return Err(CANCELLED);
    }
    let (player, stars) = home
        .map(|home| Profile::replay_context(&shared_home(home), &replay))
        .and_then(Result::ok)
        .unwrap_or_else(|| {
            (
                replay.recorded_player_id().map(|id| ReplayPlayer {
                    id,
                    inferred: false,
                }),
                None,
            )
        });
    let map = playback_chart(state, home, &replay.hash)?;
    let beatmap = map
        .as_deref()
        .map(|bytes| map_for_replay(bytes, replay.mode, replay.mods, cancelled))
        .transpose()?;
    // A loose replay may have no linked history. Use its own mod list and
    // the verified chart, independent of the score and judgement totals.
    let stars = stars.or_else(|| {
        if cancelled() {
            return None;
        }
        let bytes = map.as_deref()?;
        let settings = match replay.lazer.as_ref().and_then(|data| data.get("mods")) {
            Some(mods) => serde_json::to_string(mods).ok()?,
            None => String::new(),
        };
        score_engine::play_rating(
            bytes,
            replay.mode,
            replay.mods,
            &settings,
            replay.version >= 30_000_000,
        )
        .map(|rating| rating.stars)
    });
    drop(map);
    if cancelled() {
        return Err(CANCELLED);
    }
    let playback = Playback {
        replay: PlaybackReplay {
            recording: replay,
            stars,
            player_id: player.map(|player| player.id),
            player_id_inferred: player.filter(|player| player.inferred).map(|_| true),
        },
        beatmap,
    };
    playback_json::<MAX_JSON>(playback, cancelled)
}

fn playback_json<const LIMIT: usize>(
    mut playback: Playback,
    cancelled: impl Fn() -> bool,
) -> Reply<Response> {
    // Optional timing estimates must not displace a playable recording at the IPC limit.
    let response = match limited_json::<LIMIT>(&playback) {
        Err(_)
            if (playback.replay.recording.catch_offsets.is_some()
                || playback.replay.recording.input_offsets.is_some())
                && !cancelled() =>
        {
            playback.replay.recording.input_offsets = None;
            playback.replay.recording.catch_offsets = None;
            limited_json::<LIMIT>(&playback)?
        }
        result => result?,
    };
    if cancelled() {
        return Err(CANCELLED);
    }
    Ok(response)
}

/// Load a single native difficulty for Auto without creating a score, a file
/// grant or a history. The catalog reader verifies the live revision again.
///
/// # Errors
/// Returns a safe message if the file changed, the map is invalid or a newer
/// playback request superseded this one.
#[tauri::command]
pub async fn viewer_beatmap(
    window: Window,
    hash: Revision,
    studio: Option<bool>,
) -> Reply<Response> {
    let generation = window
        .state::<Managed>()
        .viewer
        .next(studio.unwrap_or_default());
    blocking(window, move |state, window| {
        let _read = state.replay_reader.lock().map_err(|_| STORAGE)?;
        let cancelled = || state.viewer.stale(generation);
        if cancelled() {
            return Err(CANCELLED);
        }
        let home = window.path().app_local_data_dir().map_err(|_| STORAGE)?;
        let bytes = state
            .open_media(&home)?
            .beatmap_bytes(&hash.0)
            .map_err(safe_error(STORAGE))?
            .ok_or("This beatmap changed or is missing. Refresh beatmaps and try again.")?;
        let map = osu_replay::beatmap_with_cancel(&bytes, cancelled).map_err(decode_error)?;
        drop(bytes);
        if cancelled() {
            return Err(CANCELLED);
        }
        let response = json(&map)?;
        if cancelled() {
            return Err(CANCELLED);
        }
        Ok(response)
    })
    .await
}

/// Open a local play, or ask for an .osr when no library ID is supplied.
///
/// # Errors
/// Rejects missing, mismatched or malformed recordings and superseded requests.
#[tauri::command]
pub async fn viewer_open(
    window: Window,
    score_id: Option<RecordingId>,
    client: Option<String>,
    studio: Option<bool>,
) -> Reply<Response> {
    if !matches!(client.as_deref(), None | Some("stable" | "lazer")) {
        return Err("Invalid replay client.");
    }
    open(
        window,
        score_id.map_or(Source::Picker, |id| Source::Library(id, client)),
        studio,
    )
    .await
}

/// Consume one confirmed replay drop. Expired or stale tokens are rejected.
///
/// # Errors
/// Fails like [viewer_open] for unreadable or invalid files.
#[tauri::command]
pub async fn viewer_drop(window: Window, token: u32, studio: Option<bool>) -> Reply<Response> {
    open(window, Source::Dropped(token), studio).await
}

/// Fetch an online recording only in response to a separate explicit request.
///
/// # Errors
/// Rejects invalid links, connection errors and missing or mismatched recordings.
#[tauri::command]
pub async fn viewer_online(
    window: Window,
    link: Option<String>,
    score_id: Option<ScoreId>,
    studio: Option<bool>,
) -> Reply<Response> {
    match (link, score_id) {
        (Some(link), None) if link.len() <= 128 => open(window, Source::Link(link), studio).await,
        (None, Some(id)) => open(window, Source::Online(id), studio).await,
        _ => Err("Choose one score or paste one official score link."),
    }
}

/// Stop decoding inputs or beatmap objects for a superseded load.
#[tauri::command]
pub fn viewer_cancel(state: tauri::State<'_, Managed>, studio: Option<bool>) {
    state.viewer.next(studio.unwrap_or_default());
}

/// Locate a matching loose difficulty or a member of an .osz without installing it.
///
/// # Errors
/// Rejects a wrong revision, unsafe archive, cancelled work or malformed difficulty.
#[tauri::command]
pub async fn viewer_locate(
    window: Window,
    hash: Revision,
    mode: u8,
    mods: Option<u32>,
    studio: Option<bool>,
) -> Reply<Response> {
    if mode > 3 {
        return Err(MODE_ERROR);
    }
    let generation = window
        .state::<Managed>()
        .viewer
        .next(studio.unwrap_or_default());
    blocking(window, move |state, window| {
        let Some(path) = select(state, window, "Locate beatmap", &["osu", "osz"])? else {
            return json(&());
        };
        let _read = state.replay_reader.lock().map_err(|_| STORAGE)?;
        state
            .viewer
            .locate(generation, &path, &hash.0, mode, mods.unwrap_or_default())
    })
    .await
}

/// Return one confined, validated asset or empty bytes when it is missing.
///
/// # Errors
/// Rejects stale grants, unreadable storage and oversize inputs.
#[tauri::command]
pub async fn viewer_media(window: Window, hash: Revision, kind: MediaKind) -> Reply<Response> {
    blocking(window, move |state, window| {
        media_bytes(state, window, &hash, kind).map(Response::new)
    })
    .await
}

fn media_bytes(
    state: &Managed,
    window: &Window,
    hash: &Revision,
    kind: MediaKind,
) -> Reply<Vec<u8>> {
    let _read = state.media.lock().map_err(|_| STORAGE)?;
    // A previously selected file may have been removed. The catalog can
    // still supply a copy of the same revision.
    let data = if let Some(map) = state.viewer.located(&hash.0)?
        && let Ok(data) = map.read(Some(kind))
        && !data.is_empty()
    {
        data
    } else {
        let home = window.path().app_local_data_dir().map_err(|_| STORAGE)?;
        let profile = state.open_media(&home)?;
        match kind {
            MediaKind::Audio => profile.song_bytes(&hash.0),
            MediaKind::Background => profile.beatmap_cover(&hash.0),
        }
        .map_err(safe_error(MEDIA_ERROR))?
        .unwrap_or_default()
    };
    let valid = match kind {
        MediaKind::Audio => score_engine::is_track(&data),
        MediaKind::Background => verifier::image_type(&data).is_some(),
    };
    Ok(if valid { data } else { Vec::new() })
}

/// Check whether two revisions resolve to matching validated audio bytes.
///
/// # Errors
/// Rejects invalid revisions, stale grants and unreadable storage.
#[tauri::command]
pub async fn viewer_same_audio(window: Window, first: Revision, second: Revision) -> Reply<bool> {
    blocking(window, move |state, window| {
        same_audio(&first, &second, |hash| {
            media_bytes(state, window, hash, MediaKind::Audio)
        })
    })
    .await
}

fn same_audio(
    first: &Revision,
    second: &Revision,
    mut read: impl FnMut(&Revision) -> Reply<Vec<u8>>,
) -> Reply<bool> {
    let signature = |bytes: Vec<u8>| {
        // The first track is dropped before opening the second.
        (!bytes.is_empty()).then(|| (bytes.len(), Sha256::digest(bytes)))
    };
    let Some(first_audio) = signature(read(first)?) else {
        return Ok(false);
    };
    if first.0 == second.0 {
        return Ok(true);
    }
    Ok(signature(read(second)?) == Some(first_audio))
}

/// Compute the normal 300 peaks or a bounded high-resolution alignment envelope.
///
/// # Errors
/// Rejects missing or unsupported audio, exhausted decoding budgets and superseded requests.
#[tauri::command]
pub async fn viewer_waveform(
    window: Window,
    hash: Revision,
    duration: f64,
    offset: f64,
    alignment: Option<bool>,
    studio: Option<bool>,
) -> Reply<Vec<f32>> {
    let generation = window
        .state::<Managed>()
        .viewer
        .current(studio.unwrap_or_default());
    blocking(window, move |state, window| {
        let cancelled = || state.viewer.stale(generation);
        let _single = state
            .viewer
            .requests(generation.studio)
            .waveform
            .try_lock()
            .map_err(|_| "A waveform is already loading.")?;
        if cancelled() {
            return Err(CANCELLED);
        }
        let bytes = media_bytes(state, window, &hash, MediaKind::Audio)?;
        let peaks = if alignment == Some(true) {
            let buckets = (duration / 10.).ceil().clamp(300., 60_000.) as usize;
            verifier_core::waveform_peaks(bytes, duration, offset, buckets, &cancelled)
        } else {
            verifier_core::waveform(bytes, duration, offset, &cancelled)
        };
        if cancelled() {
            return Err(CANCELLED);
        }
        peaks.ok_or("A waveform is unavailable for this audio track.")
    })
    .await
}

// A standalone viewer can browse exports before a score import. Do not
// initialize a new history or automatically adopt another app's library.
pub(super) fn search_profile(state: &Managed, home: &Path) -> Reply<std::sync::Arc<Profile>> {
    if Profile::history_status(&shared_home(home), &[])
        .map_err(safe_error(STORAGE))?
        .ready
    {
        state.open(home)
    } else {
        state.open_media(home)
    }
}

/// Search criteria for one page in the shared replay index.
#[derive(Deserialize)]
pub struct ReplaySearch {
    #[serde(default)]
    comparisons: Vec<score_engine::ReplayComparison>,
    mods: Option<score_engine::ReplayModFilter>,
    #[serde(default)]
    order: score_engine::ReplayOrder,
    #[serde(default, rename = "nameLinks")]
    name_links: Vec<score_engine::ReplayNameLink>,
    query: String,
    player: Option<String>,
    kind: Option<String>,
    mode: Option<u8>,
    hash: Option<Revision>,
    mapset: Option<Revision>,
    origin: Option<String>,
    collection: Option<(String, String)>,
    offset: usize,
    refresh: Option<bool>,
}

/// Search only registered installations. Queued keystrokes skip obsolete work.
///
/// # Errors
/// Invalid filters, changed grants and inaccessible histories return safe messages.
#[tauri::command]
pub async fn viewer_search(
    window: Window,
    filters: ReplaySearch,
    studio: Option<bool>,
) -> Reply<score_engine::ReplaySearchPage> {
    let ReplaySearch {
        comparisons,
        mods,
        order,
        name_links,
        query,
        player,
        kind,
        mode,
        hash,
        mapset,
        origin,
        collection,
        offset,
        refresh,
    } = filters;
    let collection = match collection {
        Some((key, revision)) if !key.starts_with("copy:") => {
            Some((Revision::try_from(key)?.0, Revision::try_from(revision)?.0))
        }
        other => other,
    };
    if hash.is_some() && mapset.is_some() {
        return Err("Choose either a single difficulty or the whole mapset.");
    }
    if comparisons.len() > 64
        || query.len() > 256
        || collection
            .as_ref()
            .is_some_and(|(key, version)| key.len() > 64 || version.len() > 32)
        || player.as_ref().is_some_and(|name| name.len() > 256)
        || mode.is_some_and(|m| m > 3)
        || !matches!(kind.as_deref(), None | Some("stable" | "lazer"))
        || !matches!(origin.as_deref(), None | Some("history" | "exports"))
    {
        return Err("Choose a game mode and client, and limit the search to 256 bytes.");
    }
    let studio = studio.unwrap_or_default();
    let generation = window
        .state::<Managed>()
        .viewer
        .requests(studio)
        .search_generation
        .fetch_add(1, Ordering::Relaxed)
        .wrapping_add(1);
    blocking(window, move |state, window| {
        let _read = state.viewer.attempts.lock().map_err(|_| STORAGE)?;
        if state
            .viewer
            .requests(studio)
            .search_generation
            .load(Ordering::Relaxed)
            != generation
        {
            return Err("Search replaced.");
        }
        let home = window.path().app_local_data_dir().map_err(|_| STORAGE)?;
        let profile = search_profile(state, &home)?;
        if refresh == Some(true) {
            profile
                .refresh_replay_search()
                .map_err(safe_error(STORAGE))?;
        }
        profile
            .search_scoped_replays(
                &query,
                kind.as_deref(),
                mode,
                score_engine::ReplayScope {
                    comparisons: &comparisons,
                    mods: mods.as_ref(),
                    accepts: None,
                    order,
                    name_links: &name_links,
                    player: player.as_deref(),
                    hash: hash.as_ref().map(|s| s.0.as_str()),
                    mapset: mapset.as_ref().map(|s| s.0.as_str()),
                    collection: collection
                        .as_ref()
                        .map(|(id, revision)| (id.as_str(), revision.as_str())),
                },
                origin.as_deref(),
                offset,
            )
            .map_err(safe_error(
                "Could not search local replays. Check your installations and refresh.",
            ))
    })
    .await
}

/// List verified recent plays, optionally restricted to one exact revision.
///
/// # Errors
/// Reports unreadable score data. An empty profile returns no attempts.
#[tauri::command]
pub async fn viewer_attempts(window: Window, hash: Option<Revision>) -> Reply<Vec<ReplayAttempt>> {
    blocking(window, move |state, window| {
        let home = window.path().app_local_data_dir().map_err(|_| STORAGE)?;
        // Do not initialize a blank history or adopt another host's scores.
        if !Profile::history_status(&shared_home(&home), &[])
            .map_err(safe_error(STORAGE))?
            .ready
        {
            return Ok(Vec::new());
        }
        // One bounded background query may run alongside an explicit open.
        let _read = state.viewer.attempts.lock().map_err(|_| STORAGE)?;
        state
            .open(&home)?
            .replay_attempts(hash.as_ref().map(|value| value.0.as_str()))
            .map_err(safe_error("Could not read recent replays."))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tauri::ipc::IpcResponse;

    #[test]
    fn replay_search_accepts_only_known_comparisons() -> serde_json::Result<()> {
        let mut filters = serde_json::json!({"query":"song","offset":0});
        assert!(
            serde_json::from_value::<ReplaySearch>(filters.clone())?
                .comparisons
                .is_empty()
        );
        filters["comparisons"] = serde_json::json!([
            {"field":"ar","operator":">","value":10},
            {"field":"stars","operator":"<=","value":6.25}
        ]);
        assert_eq!(
            serde_json::from_value::<ReplaySearch>(filters.clone())?
                .comparisons
                .len(),
            2
        );
        filters["comparisons"][0]["field"] = serde_json::json!("artist");
        assert!(serde_json::from_value::<ReplaySearch>(filters).is_err());
        Ok(())
    }

    #[test]
    fn player_selection_is_optional_and_preserves_the_recorded_name() -> serde_json::Result<()> {
        let mut filters = serde_json::json!({"query":"song","offset":0});
        assert!(
            serde_json::from_value::<ReplaySearch>(filters.clone())?
                .player
                .is_none()
        );
        filters["player"] = serde_json::json!("D'Été");
        let search: ReplaySearch = serde_json::from_value(filters)?;
        assert_eq!(search.player.as_deref(), Some("D'Été"));
        Ok(())
    }

    #[test]
    fn cross_difficulty_audio_requires_matching_nonempty_bytes() -> Reply<()> {
        let first = Revision::try_from("a".repeat(32))?;
        let second = Revision::try_from("b".repeat(32))?;
        let audio = b"Same audio bytes";
        assert!(same_audio(&first, &second, |_| Ok(audio.to_vec()))?);
        assert!(!same_audio(&first, &second, |hash| {
            Ok(if hash.0 == first.0 {
                audio.to_vec()
            } else {
                b"Diff audio bytes".to_vec()
            })
        })?);
        assert!(!same_audio(&first, &second, |hash| {
            Ok(if hash.0 == first.0 {
                audio.to_vec()
            } else {
                Vec::new()
            })
        })?);
        assert!(!same_audio(&first, &second, |hash| {
            assert_eq!(
                hash.0, first.0,
                "a missing first track stops the comparison"
            );
            Ok(Vec::new())
        })?);
        assert_eq!(
            same_audio(&first, &second, |_| Err(MEDIA_ERROR)),
            Err(MEDIA_ERROR)
        );
        Ok(())
    }

    #[test]
    fn a_new_load_only_supersedes_its_own_app_and_waveform() -> Reply<()> {
        let state = Managed::default();
        let session = &state.viewer;
        let (studio, _) = session.begin_open(&Source::Picker, true)?;
        let studio_waveform = session.current(true);
        let (viewer, _) = session.begin_open(&Source::Picker, false)?;
        let viewer_waveform = session.current(false);
        let hash = "0123456789abcdef0123456789abcdef";
        playback(&state, studio, None, recording(hash))?;
        session.next(true);
        assert!(session.stale(studio_waveform));
        assert!(!session.stale(viewer_waveform));
        assert!(matches!(
            playback(&state, studio, None, recording(hash)),
            Err(CANCELLED)
        ));
        playback(&state, viewer, None, recording(hash))?;
        let (next_studio, _) = session.begin_open(&Source::Picker, true)?;
        session.next(false);
        assert!(session.stale(viewer));
        assert!(!session.stale(next_studio));
        Ok(())
    }

    #[test]
    fn stale_drop_cannot_cancel_an_in_flight_load() {
        let session = Session::default();
        let viewer = session.next(false);
        let studio = session.next(true);
        for owner in [false, true] {
            assert!(session.begin_open(&Source::Dropped(12), owner).is_err());
            assert!(!session.stale(viewer));
            assert!(!session.stale(studio));
        }
    }

    #[test]
    fn oversized_replay_is_rejected() -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("replay.OSR");
        fs::File::create(&path)?.set_len(osu_replay::MAX_REPLAY_BYTES as u64 + 1)?;
        assert_eq!(file_bytes(&path), Err("This replay exceeds 64 MiB."));
        Ok(())
    }

    #[test]
    fn export_handles_are_not_paths() {
        assert!(RecordingId::try_from(format!("export:{}", "a".repeat(64))).is_ok());
        for input in [
            "export:../file.osr",
            "export:ab",
            "file:///replay.osr",
            "stable:bad",
        ] {
            assert!(RecordingId::try_from(input.to_owned()).is_err());
        }
    }

    fn recording(hash: &str) -> Vec<u8> {
        let frames = include_bytes!("../../../../crates/osu-replay/tests/fixtures/stable.lzma");
        let mut data = vec![0];
        data.extend(20240101_u32.to_le_bytes());
        data.extend([11, 32]);
        data.extend(hash.as_bytes());
        data.extend([0; 26]); // empty metadata and counters
        data.extend(621_355_968_000_000_000_u64.to_le_bytes());
        data.extend((frames.len() as u32).to_le_bytes());
        data.extend(frames);
        data.extend(0_u64.to_le_bytes());
        data
    }

    #[test]
    fn optional_motion_yields_to_recorded_frames_at_the_response_limit()
    -> Result<(), Box<dyn std::error::Error>> {
        let replay = osu_replay::decode(&recording("0123456789abcdef0123456789abcdef"))?;
        for mode in [0, 2] {
            let mut replay = replay.clone();
            replay.mode = mode;
            replay.frames.resize(1000, (1., 0., 0., 0));
            if mode == 2 {
                replay.catch_offsets = Some(vec![-500; 1000]);
            } else {
                replay.input_offsets = Some(vec![-490; 1000]);
            }
            let package = Playback {
                replay: PlaybackReplay {
                    recording: replay,
                    stars: None,
                    player_id: None,
                    player_id_inferred: None,
                },
                beatmap: None,
            };
            assert!(limited_json::<18000>(&package).is_err());
            let response = playback_json::<18000>(package, || false)?;
            let value: serde_json::Value = response.body()?.deserialize()?;
            assert!(value["replay"].get("catchOffsets").is_none());
            assert!(value["replay"].get("inputOffsets").is_none());
            assert!(value["replay"]["frames"][999].is_array());
        }
        Ok(())
    }

    #[test]
    fn playback_serializes_optional_account_with_the_recording()
    -> Result<(), Box<dyn std::error::Error>> {
        let hash = "0123456789abcdef0123456789abcdef";
        let replay = osu_replay::decode(&recording(hash))?;
        for (player_id, player_id_inferred) in
            [(Some(42), Some(true)), (Some(42), None), (None, None)]
        {
            let response = json(&Playback {
                replay: PlaybackReplay {
                    recording: replay.clone(),
                    stars: Some(5.25),
                    player_id,
                    player_id_inferred,
                },
                beatmap: None,
            })?;
            let value: serde_json::Value = response.body()?.deserialize()?;
            assert_eq!(value["replay"]["hash"], hash);
            assert_eq!(value["replay"]["stars"], 5.25);
            assert!(value["replay"]["frames"][1].is_array());
            assert_eq!(
                value["replay"]
                    .get("playerId")
                    .and_then(serde_json::Value::as_u64),
                player_id
            );
            assert_eq!(
                value["replay"]
                    .get("playerIdInferred")
                    .and_then(serde_json::Value::as_bool),
                player_id_inferred
            );
            assert!(value.get("playerId").is_none());
        }
        Ok(())
    }

    #[test]
    fn nonstandard_map_requires_its_native_ruleset_on_locate_and_reopen()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let bytes = b"osu file format v14\n[General]\nMode:1\n[Metadata]\nTitle:Drums\n[HitObjects]\n120,200,350,1,0";
        let path = root.path().join("drums.osu");
        fs::write(&path, bytes)?;
        let hash = osu_media::parse(bytes)?.hash;
        let state = Managed::default();
        let session = &state.viewer;
        assert!(matches!(
            session.locate(session.next(false), &path, &hash, 0, 0),
            Err(MODE_ERROR)
        ));
        assert!(session.located(&hash)?.is_none());
        session.locate(session.next(false), &path, &hash, 1, 0)?;
        assert!(matches!(
            playback(&state, session.next(false), None, recording(&hash)),
            Err(MODE_ERROR)
        ));
        let standard = b"osu file format v14\n[HitObjects]\n120,200,350,1,0";
        assert_eq!(map_for_replay(standard, 1, 0, || false)?.mode, 1);
        Ok(())
    }

    #[test]
    fn offline_playback_keeps_inputs_and_uses_only_a_verified_replacement()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let chart = b"osu file format v14\n[Metadata]\nTitle:Sample\n[HitObjects]\n120,200,350,1,0";
        let hash = osu_media::parse(chart)?.hash;
        let path = root.path().join("play.osr");
        fs::write(&path, recording(&hash))?;
        let state = Managed::default();
        let session = &state.viewer;
        let generation = session.next(false);
        let response = playback(&state, generation, None, file_bytes(&path)?)?;
        let value: serde_json::Value = response.body()?.deserialize()?;
        assert!(value["beatmap"].is_null());
        assert_eq!(
            value["replay"]["frames"][1],
            serde_json::json!([0.0, 12.0, 32.0, 5])
        );
        let matching = root.path().join("matching.osu");
        let wrong = root.path().join("other.osu");
        fs::write(&matching, chart)?;
        fs::write(&wrong, b"osu file format v14\n[Metadata]\nTitle:Different")?;
        session.locate(session.next(false), &matching, &hash, 0, 0)?;
        assert!(
            session
                .locate(session.next(false), &wrong, &hash, 0, 0)
                .is_err()
        );
        assert!(matches!(
            playback(&state, generation, None, file_bytes(&path)?),
            Err(CANCELLED)
        ));
        let response = playback(&state, session.next(false), None, file_bytes(&path)?)?;
        let value: serde_json::Value = response.body()?.deserialize()?;
        assert_eq!(value["beatmap"]["title"], "Sample");
        assert_eq!(value["beatmap"]["objects"][0]["time"], 350.0);
        assert!(!value.to_string().contains("matching.osu"));
        Ok(())
    }
}
