//! Replay Viewer IPC for both desktop hosts. The webview never supplies a path.
//!
//! Register [on_window_event] on the host builder. A native drop emits
//! `viewer-drop` with a typed, path-free offer. Confirm the intended action
//! within one minute. A newer drop replaces it and it can be consumed only once.
mod maps;

use super::{
    LOCAL_ONLY, Managed, PICKER_BUSY, Reply, STORAGE, ScoreId, archive, blocking, safe_error,
    shared_home, verifier,
};
use maps::Located;
use osu_replay::{Beatmap, Replay};
use score_engine::{Profile, ReplayAttempt, ReplayDownloadError};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::{DragDropEvent, Emitter, Manager, Window, WindowEvent, ipc::Response};
use tauri_plugin_dialog::DialogExt;

const CANCELLED: &str = "Replay loading was cancelled.";
const MISSING: &str = "The local replay is missing or does not match the score. Check the game folders or try online.";
const MEDIA_ERROR: &str = "This beatmap's media is missing or unreadable.";
const MODE_ERROR: &str = "This beatmap belongs to a different game mode than the recorded replay.";
const MAX_JSON: usize = 32 << 20;

#[derive(Default)]
pub(super) struct Session {
    generation: AtomicUsize,
    drops: Mutex<Drops>,
    drop_generation: AtomicUsize,
    online: Mutex<()>,
    attempts: Mutex<()>,
    search_generation: AtomicUsize,
    waveform: Mutex<()>,
    // Retain just the native grants for the two most recently located revisions.
    maps: Mutex<Vec<Located>>,
}

impl Session {
    fn next(&self) -> usize {
        self.generation
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1)
    }

    fn stale(&self, generation: usize) -> bool {
        self.generation.load(Ordering::Relaxed) != generation
    }

    fn located(&self, hash: &str) -> Reply<Option<Located>> {
        let maps = self.maps.lock().map_err(|_| STORAGE)?;
        Ok(maps.iter().find(|m| m.hash == hash).cloned())
    }

    fn locate(&self, generation: usize, path: &Path, hash: &str, mode: u8) -> Reply<Response> {
        let cancelled = || self.stale(generation);
        if cancelled() {
            return Err(CANCELLED);
        }
        let (located, bytes) = Located::choose(path, hash, cancelled)?;
        let map = map_for_replay(&bytes, mode, cancelled)?;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum DropKind {
    Replay,
    Skin,
    Folder,
}

#[derive(Clone, Serialize)]
struct Offer {
    token: u32,
    name: String,
    kind: DropKind,
}

#[derive(Default)]
struct Drops {
    token: u32,
    pending: Option<(Instant, DropKind, PathBuf)>,
}

impl Drops {
    #[cfg(test)]
    fn offer(&mut self, paths: &[PathBuf]) -> Option<Offer> {
        let [path] = paths else { return None };
        self.register(path, Self::classify(path)?)
    }

    fn classify(path: &Path) -> Option<DropKind> {
        if !path.is_absolute() {
            return None;
        }
        let kind = if path.is_dir() {
            DropKind::Folder
        } else if extension(path, "osr") {
            DropKind::Replay
        } else if extension(path, "osk") {
            DropKind::Skin
        } else {
            return None;
        };
        Some(kind)
    }

    fn register(&mut self, path: &Path, kind: DropKind) -> Option<Offer> {
        let name = path.file_name()?.to_string_lossy().into_owned();
        self.token = self.token.wrapping_add(1);
        self.pending = Some((Instant::now(), kind, path.to_owned()));
        Some(Offer {
            token: self.token,
            name,
            kind,
        })
    }

    fn discard(&mut self, token: u32) {
        if self.token == token {
            self.pending = None;
        }
    }

    fn take(&mut self, token: u32, skin: bool) -> Reply<(DropKind, PathBuf)> {
        const STALE: &str = "This drop expired. Drop the file again to continue.";
        if token != self.token {
            return Err(STALE);
        }
        let (when, kind, path) = self.pending.take().ok_or(STALE)?;
        if when.elapsed() >= Duration::from_secs(60) || skin == (kind == DropKind::Replay) {
            return Err(STALE);
        }
        Ok((kind, path))
    }
}

/// Offer one replay, skin archive or skin folder in the main window.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if window.label() != "main" {
        return;
    }
    if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event
        && let [path] = paths.as_slice()
        && let Some(state) = window.try_state::<Managed>()
    {
        let generation = state
            .viewer
            .drop_generation
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1);
        let window = window.clone();
        let path = path.clone();
        // Metadata lookup can touch a sleeping drive. Keep it off the event
        // thread and outside the token lock, and discard late completions.
        tauri::async_runtime::spawn_blocking(move || {
            let Some(kind) = Drops::classify(&path) else {
                return;
            };
            if let Some(state) = window.try_state::<Managed>()
                && let Ok(mut drops) = state.viewer.drops.lock()
                && state.viewer.drop_generation.load(Ordering::Relaxed) == generation
                && let Some(offer) = drops.register(&path, kind)
                && window.emit("viewer-drop", offer).is_err()
            {
                drops.pending = None;
            }
        });
    }
}

/// Revoke an offer on escape, cancel or navigation. Never revoke a newer drop.
///
/// # Errors
/// Reports unavailable session state.
#[tauri::command]
pub fn viewer_discard(state: tauri::State<'_, Managed>, token: u32) -> Reply<()> {
    state
        .viewer
        .drops
        .lock()
        .map_err(|_| STORAGE)?
        .discard(token);
    Ok(())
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
        let (kind, path) = state
            .viewer
            .drops
            .lock()
            .map_err(|_| STORAGE)?
            .take(token, true)?;
        super::skins::load(&path, kind == DropKind::Folder)
    })
    .await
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
    replay: Replay,
    beatmap: Option<Beatmap>,
}

// Build the JSON response on the blocking worker and stop serializing at the
// aggregate IPC limit. Returning JSON directly avoids a second large copy.
#[derive(Default)]
struct Json(Vec<u8>);

impl Write for Json {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > MAX_JSON - self.0.len() {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn json(value: &impl Serialize) -> Reply<Response> {
    let mut output = Json::default();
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

enum Source {
    Picker,
    Dropped(u32),
    Library(RecordingId, Option<String>),
    Online(ScoreId),
    Link(String),
}

async fn open(window: Window, source: Source) -> Reply<Response> {
    let generation = window.state::<Managed>().viewer.next();
    blocking(window, move |state, window| {
        let path = match &source {
            Source::Picker => select(state, window, "Open replay", &["osr"])?,
            Source::Dropped(token) => Some(
                state
                    .viewer
                    .drops
                    .lock()
                    .map_err(|_| STORAGE)?
                    .take(*token, false)?
                    .1,
            ),
            _ => None,
        };
        // A slow network request must never prevent opening a local recording.
        let _read = if matches!(source, Source::Link(_) | Source::Online(_)) {
            state
                .viewer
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
            Source::Link(link) => score_engine::replay_from_link(&link).map_err(online_error)?,
            Source::Library(id, client) => search_profile(state, home.as_deref().ok_or(STORAGE)?)?
                .open_replay_result(&id.0, client.as_deref())
                .map_err(safe_error(STORAGE))?
                .ok_or(MISSING)?,
            Source::Picker | Source::Dropped(_) => {
                let Some(path) = path else { return json(&()) };
                file_bytes(&path)?
            }
        };
        playback(state, generation, home.as_deref(), bytes)
    })
    .await
}

fn map_for_replay(bytes: &[u8], mode: u8, cancelled: impl Fn() -> bool) -> Reply<Beatmap> {
    let map = osu_replay::beatmap_with_cancel(bytes, cancelled).map_err(decode_error)?;
    // Only a native standard beatmap can be converted to another ruleset.
    if mode > 3 || (map.mode != 0 && map.mode != mode) {
        return Err(MODE_ERROR);
    }
    Ok(map)
}

fn playback(
    state: &Managed,
    generation: usize,
    home: Option<&Path>,
    bytes: Vec<u8>,
) -> Reply<Response> {
    let cancelled = || state.viewer.stale(generation);
    let replay = osu_replay::decode_with_cancel(&bytes, cancelled).map_err(decode_error)?;
    drop(bytes);
    // Selected files work without a profile. A stale grant, inaccessible
    // catalog or missing installation leaves Locate beatmap available.
    let located = state.viewer.located(&replay.hash)?;
    let map = located.and_then(|m| m.read(None).ok()).or_else(|| {
        let profile = state.open_media(home?).ok()?;
        profile.beatmap_bytes(&replay.hash).ok().flatten()
    });
    let beatmap = map
        .as_deref()
        .map(|bytes| map_for_replay(bytes, replay.mode, cancelled))
        .transpose()?;
    drop(map);
    if cancelled() {
        return Err(CANCELLED);
    }
    let response = json(&Playback { replay, beatmap })?;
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
pub async fn viewer_beatmap(window: Window, hash: Revision) -> Reply<Response> {
    let generation = window.state::<Managed>().viewer.next();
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
) -> Reply<Response> {
    if !matches!(client.as_deref(), None | Some("stable" | "lazer")) {
        return Err("Invalid replay client.");
    }
    open(
        window,
        score_id.map_or(Source::Picker, |id| Source::Library(id, client)),
    )
    .await
}

/// Consume one confirmed replay drop. Expired or stale tokens are rejected.
///
/// # Errors
/// Fails like [viewer_open] for unreadable or invalid files.
#[tauri::command]
pub async fn viewer_drop(window: Window, token: u32) -> Reply<Response> {
    open(window, Source::Dropped(token)).await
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
) -> Reply<Response> {
    match (link, score_id) {
        (Some(link), None) if link.len() <= 128 => open(window, Source::Link(link)).await,
        (None, Some(id)) => open(window, Source::Online(id)).await,
        _ => Err("Choose one score or paste one official score link."),
    }
}

/// Stop decoding inputs or beatmap objects for a superseded load.
#[tauri::command]
pub fn viewer_cancel(state: tauri::State<'_, Managed>) {
    state.viewer.next();
}

/// Locate a matching loose difficulty or a member of an .osz without installing it.
///
/// # Errors
/// Rejects a wrong revision, unsafe archive, cancelled work or malformed difficulty.
#[tauri::command]
pub async fn viewer_locate(window: Window, hash: Revision, mode: u8) -> Reply<Response> {
    if mode > 3 {
        return Err(MODE_ERROR);
    }
    let generation = window.state::<Managed>().viewer.next();
    blocking(window, move |state, window| {
        let Some(path) = select(state, window, "Locate beatmap", &["osu", "osz"])? else {
            return json(&());
        };
        let _read = state.replay_reader.lock().map_err(|_| STORAGE)?;
        state.viewer.locate(generation, &path, &hash.0, mode)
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

/// Compute 300 chart-aligned peaks on demand from the same track used for playback.
///
/// # Errors
/// Rejects missing or unsupported audio, exhausted decoding budgets and superseded requests.
#[tauri::command]
pub async fn viewer_waveform(
    window: Window,
    hash: Revision,
    duration: f64,
    offset: f64,
) -> Reply<Vec<f32>> {
    let generation = window
        .state::<Managed>()
        .viewer
        .generation
        .load(Ordering::Relaxed);
    blocking(window, move |state, window| {
        let cancelled = || state.viewer.stale(generation);
        let _single = state
            .viewer
            .waveform
            .try_lock()
            .map_err(|_| "A waveform is already loading.")?;
        if cancelled() {
            return Err(CANCELLED);
        }
        let bytes = media_bytes(state, window, &hash, MediaKind::Audio)?;
        let peaks = verifier_core::waveform(bytes, duration, offset, &cancelled);
        if cancelled() {
            return Err(CANCELLED);
        }
        peaks.ok_or("A waveform is unavailable for this audio track.")
    })
    .await
}

// A standalone viewer can browse exports before a score import. Do not
// initialize a new history or automatically adopt another app's library.
fn search_profile(state: &Managed, home: &Path) -> Reply<std::sync::Arc<Profile>> {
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
    query: String,
    kind: Option<String>,
    mode: Option<u8>,
    hash: Option<Revision>,
    origin: Option<String>,
    collection: Option<(Revision, Revision)>,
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
) -> Reply<score_engine::ReplaySearchPage> {
    let ReplaySearch {
        query,
        kind,
        mode,
        hash,
        origin,
        collection,
        offset,
        refresh,
    } = filters;
    if query.len() > 256
        || mode.is_some_and(|m| m > 3)
        || !matches!(kind.as_deref(), None | Some("stable" | "lazer"))
        || !matches!(origin.as_deref(), None | Some("history" | "exports"))
    {
        return Err("Choose a game mode and client, and limit the search to 256 bytes.");
    }
    let generation = window
        .state::<Managed>()
        .viewer
        .search_generation
        .fetch_add(1, Ordering::Relaxed)
        .wrapping_add(1);
    blocking(window, move |state, window| {
        let _read = state.viewer.attempts.lock().map_err(|_| STORAGE)?;
        if state.viewer.search_generation.load(Ordering::Relaxed) != generation {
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
                    hash: hash.as_ref().map(|s| s.0.as_str()),
                    collection: collection
                        .as_ref()
                        .map(|(id, revision)| (id.0.as_str(), revision.0.as_str())),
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
    fn drops_are_local_single_use_and_superseded_by_newer_drops()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("replay.OSR");
        let mut drops = Drops::default();
        assert!(drops.offer(&[PathBuf::from("untrusted.osr")]).is_none());
        assert!(drops.offer(&[root.path().join("song.osu")]).is_none());
        let first = drops
            .offer(std::slice::from_ref(&path))
            .ok_or("missing drop")?;
        let next = drops
            .offer(std::slice::from_ref(&path))
            .ok_or("missing drop")?;
        assert_eq!(first.name, "replay.OSR");
        drops.discard(first.token);
        assert!(drops.take(first.token, false).is_err());
        assert_eq!(
            drops.take(next.token, false)?,
            (DropKind::Replay, path.clone())
        );
        assert!(drops.take(next.token, false).is_err());
        let skin = drops
            .offer(&[root.path().join("custom.OSK")])
            .ok_or("skin")?;
        assert!(drops.take(skin.token, false).is_err());
        let folder = drops.offer(&[root.path().to_owned()]).ok_or("folder")?;
        assert_eq!(drops.take(folder.token, true)?.0, DropKind::Folder);
        let cancelled = drops.offer(std::slice::from_ref(&path)).ok_or("cancel")?;
        drops.discard(cancelled.token);
        assert!(drops.take(cancelled.token, false).is_err());
        let expired = drops.offer(std::slice::from_ref(&path)).ok_or("expired")?;
        drops.pending.as_mut().ok_or("pending")?.0 -= Duration::from_secs(61);
        assert!(drops.take(expired.token, false).is_err());
        let replay = drops.offer(std::slice::from_ref(&path)).ok_or("replay")?;
        assert!(drops.take(replay.token, true).is_err());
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
            session.locate(session.next(), &path, &hash, 0),
            Err(MODE_ERROR)
        ));
        assert!(session.located(&hash)?.is_none());
        session.locate(session.next(), &path, &hash, 1)?;
        assert!(matches!(
            playback(&state, session.next(), None, recording(&hash)),
            Err(MODE_ERROR)
        ));
        let standard = b"osu file format v14\n[HitObjects]\n120,200,350,1,0";
        assert_eq!(map_for_replay(standard, 1, || false)?.mode, 0);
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
        let generation = session.next();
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
        session.locate(session.next(), &matching, &hash, 0)?;
        assert!(session.locate(session.next(), &wrong, &hash, 0).is_err());
        assert!(matches!(
            playback(&state, generation, None, file_bytes(&path)?),
            Err(CANCELLED)
        ));
        let response = playback(&state, session.next(), None, file_bytes(&path)?)?;
        let value: serde_json::Value = response.body()?.deserialize()?;
        assert_eq!(value["beatmap"]["title"], "Sample");
        assert_eq!(value["beatmap"]["objects"][0]["time"], 350.0);
        assert!(!value.to_string().contains("matching.osu"));
        Ok(())
    }
}
