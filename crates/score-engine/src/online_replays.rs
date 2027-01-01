//! Public-scope replay lookup, durable availability cache and verified .osr export.
use crate::{
    library::{self, Score},
    replays,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
#[cfg_attr(not(test), derive(Default))]
pub struct Service {
    pub(crate) api: osu_api::OsuApi,
    checks: Mutex<()>,
}

/// Safe failures from an explicit in-memory osu! replay request.
#[derive(Debug, thiserror::Error)]
pub enum ReplayDownloadError {
    /// The saved play is missing or has no usable online ID.
    #[error("This score has no online ID. Open a local replay instead.")]
    NoId,
    /// The official API reports a private or missing recording.
    #[error("This score has no public replay available.")]
    Missing,
    /// The supplied URL is outside the supported official score namespaces.
    #[error("Paste an https://osu.ppy.sh/scores/ link.")]
    InvalidLink,
    /// The downloaded bytes disagree with the selected play or public score.
    #[error("The online recording does not match the selected score.")]
    Mismatch,
    /// Access, transport, or service failure from the shared connection.
    #[error(transparent)]
    Api(#[from] osu_api::Error),
}

/// Fetch an official score link in memory, without importing or exporting it.
///
/// # Errors
/// Rejects unsupported URLs, unavailable recordings and mismatched score details.
pub fn replay_from_link(link: &str) -> Result<Vec<u8>, ReplayDownloadError> {
    Service::default().load_link(link)
}

/// A native directory selection bound to the original folder's file identity.
/// No score library or game installation is required.
pub struct ReplayDestination {
    pub(crate) path: PathBuf,
    identity: same_file::Handle,
    registry_read: Mutex<()>,
}

impl ReplayDestination {
    /// Pin a native selection outside every registered installation.
    ///
    /// # Errors
    /// Returns a path-free error for unavailable or game-owned folders.
    pub fn select(registry: &crate::FolderRegistry, selected: &Path) -> Result<Self, String> {
        let path = osu_media::selected_directory(selected).map_err(|_| FOLDER_ERROR)?;
        let identity = same_file::Handle::from_path(&path).map_err(|_| FOLDER_ERROR)?;
        let destination = Self {
            path,
            identity,
            registry_read: Mutex::new(()),
        };
        destination.check(registry)?;
        Ok(destination)
    }

    /// Check the export folder identity and current installation exclusions again.
    ///
    /// # Errors
    /// Fails if the selected folder changed or now belongs to an installation.
    pub fn check(&self, registry: &crate::FolderRegistry) -> Result<(), String> {
        // Registry reads take a nonblocking file lock. Queue sibling checks
        // briefly, leaving all network and file transfers independent.
        let sources = {
            let _read = self.registry_read.lock().map_err(|_| FOLDER_ERROR)?;
            registry.sources().map_err(|_| FOLDER_ERROR)?
        };
        if !replays::outside_game(&self.path, &sources)
            || same_file::Handle::from_path(&self.path).map_err(|_| FOLDER_ERROR)? != self.identity
        {
            return Err(FOLDER_ERROR.into());
        }
        Ok(())
    }

    /// Download a single public play, validating the recording before publication.
    ///
    /// # Examples
    /// ```no_run
    /// # fn save(settings: &std::path::Path, selection: &std::path::Path) -> Result<(), String> {
    /// let folders = score_engine::FolderRegistry::open(settings).map_err(|e| e.to_string())?;
    /// let grant = score_engine::ReplayDestination::select(&folders, selection)?;
    /// let filename = grant.save(&folders, "42")?;
    /// assert_eq!(filename, "score-42.osr");
    /// # Ok(()) }
    /// ```
    ///
    /// # Errors
    /// Returns a safe message for invalid IDs, unavailable or mismatched recordings,
    /// changed grants, connection errors, naming collisions or write failure.
    pub fn save(&self, registry: &crate::FolderRegistry, id: &str) -> Result<String, String> {
        self.save_with(registry, id, &Service::default())
    }

    fn save_with(
        &self,
        registry: &crate::FolderRegistry,
        id: &str,
        service: &Service,
    ) -> Result<String, String> {
        if id.len() > 19
            || id.starts_with('0')
            || !id.bytes().all(|b| b.is_ascii_digit())
            || id.parse::<i64>().is_err()
        {
            return Err("Invalid score ID.".into());
        }
        let filename = format!("score-{id}.osr");
        let target = self.path.join(&filename);
        self.check(registry)?;
        if target.symlink_metadata().is_ok() {
            return Err(EXISTS.into());
        }
        let bytes = service
            .load_key(&format!("scores/{id}"), true)
            .map_err(|err| err.to_string())?;
        self.check(registry)?;
        let mut temporary = tempfile::NamedTempFile::new_in(&self.path).map_err(|_| WRITE_ERROR)?;
        use std::io::Write;
        temporary
            .write_all(&bytes)
            .and_then(|()| temporary.as_file().sync_all())
            .map_err(|_| WRITE_ERROR)?;
        self.check(registry)?;
        temporary.persist_noclobber(target).map_err(|err| {
            if err.error.kind() == std::io::ErrorKind::AlreadyExists {
                EXISTS
            } else {
                WRITE_ERROR
            }
        })?;
        Ok(filename)
    }
}

const FOLDER_ERROR: &str = "Choose an available folder outside your osu! installations.";
const WRITE_ERROR: &str = "Could not save the replay. Check folder permissions and free space.";
const EXISTS: &str = "This replay file already exists. Choose another folder to save a new copy.";

impl crate::Profile {
    /// Request a recording for an imported play, without writing to the library.
    ///
    /// # Errors
    /// Rejects unknown plays, unavailable recordings and mismatched replay data.
    pub fn online_replay_bytes(&self, id: &str) -> Result<Vec<u8>, ReplayDownloadError> {
        let rows = self
            .music_reader()
            .and_then(|c| replays::playback_records(&c, id))
            .map_err(|_| ReplayDownloadError::NoId)?;
        self.online.for_play(&rows)
    }
}
#[cfg(test)]
impl Default for Service {
    fn default() -> Self {
        Self {
            api: osu_api::OsuApi::fixture(0),
            checks: Mutex::default(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub id: String,
    pub state: String,
    pub message: String,
    pub retry_after: Option<u64>,
}
impl Status {
    fn new(id: &str, state: &str, message: &str) -> Self {
        Self {
            id: id.into(),
            state: state.into(),
            message: message.into(),
            retry_after: None,
        }
    }
}
pub(crate) fn schema(c: &Connection) -> Result<(), String> {
    c.execute_batch("CREATE TABLE IF NOT EXISTS online_replay_checks(key TEXT PRIMARY KEY,input TEXT NOT NULL,available INTEGER NOT NULL,checked INTEGER NOT NULL);CREATE TABLE IF NOT EXISTS online_replay_mismatches(key TEXT NOT NULL,input TEXT NOT NULL,checked INTEGER NOT NULL,PRIMARY KEY(key,input));CREATE TABLE IF NOT EXISTS online_replay_exports(id TEXT NOT NULL,path TEXT NOT NULL,PRIMARY KEY(id,path));").map_err(|e|e.to_string())
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
#[derive(Clone)]
struct Candidate<'a> {
    key: String,
    score: &'a Score,
}
fn candidates(rows: &[Score]) -> Vec<Candidate<'_>> {
    let modes = ["osu", "taiko", "fruits", "mania"];
    let mut result = Vec::new();
    for s in rows {
        let valid = |v: &&String| v.parse::<u64>().is_ok_and(|n| n > 0 && n < i64::MAX as u64);
        if let Some(id) = s.solo_online_id.as_ref().filter(valid) {
            result.push(Candidate {
                key: format!("scores/{id}"),
                score: s,
            });
        }
        if let Some(id) = s.legacy_online_id.as_ref().filter(valid)
            && let Some(mode) = modes.get(s.mode as usize)
        {
            result.push(Candidate {
                key: format!("scores/{mode}/{id}"),
                score: s,
            });
        }
    }
    let mut seen = std::collections::HashSet::new();
    result.retain(|v| seen.insert(v.key.clone()));
    result
}
fn fingerprint(s: &Score) -> String {
    format!(
        "{:x}",
        md5::compute(
            serde_json::json!([
                s.map_hash, s.mode, s.date, s.n300, s.n100, s.n50, s.n_geki, s.n_katu, s.misses,
                s.combo
            ])
            .to_string()
        )
    )
}
fn cached(c: &Connection, v: &Candidate<'_>) -> Option<bool> {
    let row: (String, bool, i64) = c
        .query_row(
            "SELECT input,available,checked FROM online_replay_checks WHERE key=?1",
            [&v.key],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .ok()??;
    (row.0 == fingerprint(v.score)
        && now().saturating_sub(row.2.max(0) as u64) < if row.1 { 86400 } else { 6 * 3600 })
    .then_some(row.1)
}
fn remember(c: &Connection, v: &Candidate, available: bool) -> Result<(), String> {
    c.execute(
        "INSERT OR REPLACE INTO online_replay_checks VALUES(?1,?2,?3,?4)",
        params![v.key, fingerprint(v.score), available, now() as i64],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}
// Keep a verification failure distinct from "no replay". The same online ID
// may be attached to another imported record; only this exact input is skipped.
fn cached_mismatch(c: &Connection, v: &Candidate<'_>) -> Result<bool, String> {
    let checked: Option<i64> = c
        .query_row(
            "SELECT checked FROM online_replay_mismatches WHERE key=?1 AND input=?2",
            params![v.key, fingerprint(v.score)],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    Ok(checked.is_some_and(|t| now().saturating_sub(t.max(0) as u64) < 86400))
}
fn remember_mismatch(c: &Connection, v: &Candidate<'_>) -> Result<(), String> {
    c.execute(
        "INSERT OR REPLACE INTO online_replay_mismatches VALUES(?1,?2,?3)",
        params![v.key, fingerprint(v.score), now() as i64],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}
impl Service {
    fn download(&self, key: &str) -> Result<Vec<u8>, ReplayDownloadError> {
        let response = self.api.replay(key)?;
        self.body(response)
    }

    fn body(&self, response: osu_api::ScoreResponse) -> Result<Vec<u8>, ReplayDownloadError> {
        match response.status {
            200..=299 => Ok(response.body),
            404 => Err(ReplayDownloadError::Missing),
            429 => Err(osu_api::Error::RateLimited(self.api.retry_after().unwrap_or(60)).into()),
            status => Err(osu_api::Error::Http(status).into()),
        }
    }

    fn load_link(&self, link: &str) -> Result<Vec<u8>, ReplayDownloadError> {
        let key = link
            .trim()
            .strip_prefix("https://osu.ppy.sh/")
            .ok_or(ReplayDownloadError::InvalidLink)?;
        let key = key.strip_suffix('/').unwrap_or(key);
        self.load_key(key, false)
    }

    pub(super) fn load_key(&self, key: &str, export: bool) -> Result<Vec<u8>, ReplayDownloadError> {
        self.public_recording(key, export).map(|(bytes, _)| bytes)
    }
    pub(super) fn public_recording(
        &self,
        key: &str,
        export: bool,
    ) -> Result<(Vec<u8>, Option<u32>), ReplayDownloadError> {
        // OsuApi rejects all but the five score namespaces before contacting the server.
        let response = self.api.score(key).map_err(|e| match e {
            osu_api::Error::InvalidRequest => ReplayDownloadError::InvalidLink,
            other => other.into(),
        })?;
        let value: serde_json::Value =
            serde_json::from_slice(&self.body(response)?).map_err(|_| osu_api::Error::Response)?;
        if value["has_replay"].as_bool() == Some(false) {
            return Err(ReplayDownloadError::Missing);
        }
        let bytes = self.download(key)?;
        let replay = osu_stable::replay(&bytes).map_err(|_| ReplayDownloadError::Mismatch)?;
        let mut modern_id = None;
        if export {
            let recording =
                osu_replay::decode(&bytes).map_err(|_| ReplayDownloadError::Mismatch)?;
            // The legacy header and lazer extension use different score namespaces.
            // The decoder falls back to the legacy ID when the extension omits one.
            let legacy = recording
                .legacy_id
                .as_deref()
                .and_then(|id| id.parse::<u64>().ok());
            let modern = recording
                .lazer
                .as_ref()
                .and_then(|details| details["online_id"].as_u64())
                .filter(|&id| id > 0);
            modern_id = modern;
            let expected_legacy = value["legacy_score_id"].as_u64().filter(|&id| id > 0);
            let expected_modern = value["id"].as_u64();
            let has_id = legacy.is_some_and(|id| Some(id) == expected_legacy)
                || modern.is_some_and(|id| Some(id) == expected_modern);
            if legacy.zip(expected_legacy).is_some_and(|(a, b)| a != b)
                || modern.is_some_and(|id| Some(id) != expected_modern)
                || value["has_replay"].as_bool() != Some(true)
                || recording.frames.is_empty()
                || (value["beatmap"]["checksum"].is_null() && !has_id)
                || (!value["beatmap"]["checksum"].is_null()
                    && !value["beatmap"]["checksum"].is_string())
            {
                return Err(ReplayDownloadError::Mismatch);
            }
        }
        if !matches_details(
            &value,
            key,
            replay.mode as u8,
            replay
                .beatmap_hash
                .as_deref()
                .ok_or(ReplayDownloadError::Mismatch)?,
            replay.timestamp.timestamp_millis(),
            || {
                if export {
                    modern_id
                } else {
                    osu_replay::decode(&bytes).ok()?.lazer?["online_id"].as_u64()
                }
            },
        ) {
            return Err(ReplayDownloadError::Mismatch);
        }
        let set = value["beatmap"]["beatmapset_id"]
            .as_u64()
            .or_else(|| value["beatmapset"]["id"].as_u64())
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n > 0);
        Ok((bytes, set))
    }

    fn for_play(&self, rows: &[Score]) -> Result<Vec<u8>, ReplayDownloadError> {
        let choices = candidates(rows);
        if choices.is_empty() {
            return Err(ReplayDownloadError::NoId);
        }
        let mut error = ReplayDownloadError::Missing;
        for choice in choices.into_iter().take(4) {
            match self.download(&choice.key) {
                Ok(bytes) if verify(&bytes, rows).is_ok() => return Ok(bytes),
                Ok(_) => error = ReplayDownloadError::Mismatch,
                Err(ReplayDownloadError::Missing) => continue,
                Err(e) => return Err(e),
            }
        }
        Err(error)
    }

    pub fn check(&self, path: &Path, id: &str) -> Result<Status, String> {
        let c = library::db(path)?;
        self.check_records(&c, id, &replays::records(&c, id)?)
    }

    fn check_records(&self, c: &Connection, id: &str, rows: &[Score]) -> Result<Status, String> {
        let _guard = self.checks.lock().map_err(|e| e.to_string())?;
        schema(c)?;
        let choices = candidates(rows);
        if choices.is_empty() {
            return Ok(Status::new(
                id,
                "no-id",
                "This score has no online score ID",
            ));
        }
        let mut mismatched = false;
        for choice in choices {
            if cached_mismatch(c, &choice)? {
                mismatched = true;
                continue;
            }
            if let Some(available) = cached(c, &choice) {
                if available {
                    return Ok(Status::new(id, "available", "Online replay available"));
                }
                continue;
            }
            if let Some(wait) = self.api.retry_after() {
                let mut s = Status::new(
                    id,
                    "rate-limited",
                    "Online checks paused while osu! API cools down",
                );
                s.retry_after = Some(wait);
                return Ok(s);
            }
            let r = self
                .api
                .score(&choice.key)
                .map_err(|error| error.to_string())?;
            match r.status {
                404 => {
                    remember(c, &choice, false)?;
                    continue;
                }
                429 => {
                    let mut s = Status::new(
                        id,
                        "rate-limited",
                        "Online checks paused by osu! API rate limit",
                    );
                    s.retry_after = self.api.retry_after();
                    return Ok(s);
                }
                401 | 403 => {
                    return Err(
                        "osu! denied this replay lookup. Reconnect the API in Settings.".into(),
                    );
                }
                n if !(200..300).contains(&n) => {
                    return Err(format!(
                        "osu! replay lookup unavailable (HTTP {n}); retry later"
                    ));
                }
                _ => {}
            }
            let value: serde_json::Value = serde_json::from_slice(&r.body)
                .map_err(|_| "osu! returned an invalid score response")?;
            if !metadata_matches(&value, &choice) {
                remember_mismatch(c, &choice)?;
                mismatched = true;
                continue;
            }
            let available = value["has_replay"]
                .as_bool()
                .ok_or("osu! did not report replay availability")?;
            remember(c, &choice, available)?;
            if available {
                return Ok(Status::new(id, "available", "Online replay available"));
            }
        }
        if mismatched {
            return Ok(Status::new(
                id,
                "mismatch",
                "Online score details do not match the imported score. Skipped safely; other scores are still checked. This result is saved for 24 hours.",
            ));
        }
        Ok(Status::new(
            id,
            "unavailable",
            "No online replay is available for this score",
        ))
    }
    pub fn export(&self, path: &Path, id: &str, directory: &Path) -> Result<PathBuf, String> {
        let c = library::db(path)?;
        if let Ok(file) = replays::export(path, id, directory) {
            return Ok(file);
        }
        self.export_records(&c, &c, id, directory)
    }

    fn export_records(
        &self,
        c: &Connection,
        source: &Connection,
        id: &str,
        directory: &Path,
    ) -> Result<PathBuf, String> {
        schema(c)?;
        replays::destination(source, directory)?;
        let rows = replays::records(source, id)?;
        for choice in candidates(&rows) {
            if cached_mismatch(c, &choice)? || cached(c, &choice) == Some(false) {
                continue;
            }
            let bytes = match self.download(&choice.key) {
                Ok(bytes) => bytes,
                Err(ReplayDownloadError::Missing) => {
                    remember(c, &choice, false)?;
                    continue;
                }
                Err(error) => return Err(error.to_string()),
            };
            verify(&bytes, &rows)?;
            let file = replays::save_into(source, directory, &rows, &bytes)?;
            c.execute(
                "INSERT OR REPLACE INTO online_replay_exports VALUES(?1,?2)",
                params![id, file.to_string_lossy()],
            )
            .map_err(|e| e.to_string())?;
            remember(c, &choice, true)?;
            return Ok(file);
        }
        Err("The online replay is no longer available".into())
    }
}
fn metadata_matches(value: &serde_json::Value, candidate: &Candidate<'_>) -> bool {
    let s = candidate.score;
    chrono::DateTime::parse_from_rfc3339(&s.date).is_ok_and(|date| {
        matches_details(
            value,
            &candidate.key,
            s.mode,
            &s.map_hash,
            date.timestamp_millis(),
            || None,
        )
    })
}

fn matches_details(
    value: &serde_json::Value,
    key: &str,
    mode: u8,
    hash: &str,
    time: i64,
    modern_id: impl FnOnce() -> Option<u64>,
) -> bool {
    let id = if key.matches('/').count() == 1 {
        value["id"].as_u64()
    } else {
        value["legacy_score_id"].as_u64()
    };
    let expected = key.rsplit('/').next().and_then(|v| v.parse::<u64>().ok());
    id == expected
        && value["ruleset_id"].as_u64() == Some(u64::from(mode))
        && value["beatmap"]["checksum"]
            .as_str()
            .is_none_or(|checksum| checksum.eq_ignore_ascii_case(hash))
        && value["ended_at"]
            .as_str()
            .and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok())
            .is_some_and(|a| {
                let drift = a.timestamp_millis().abs_diff(time);
                // Some lazer files end slightly after the server timestamp.
                // Require both independent identities before allowing that skew.
                drift <= 1000
                    || (drift <= 5000
                        && value["beatmap"]["checksum"].is_string()
                        && modern_id().is_some_and(|id| id > 0 && Some(id) == value["id"].as_u64()))
            })
}
fn verify(bytes: &[u8], rows: &[Score]) -> Result<(), String> {
    let replay =
        osu_stable::replay(bytes).map_err(|_| "Downloaded file is not a readable osu! replay")?;
    if replay.raw_replay_data.as_ref().is_none_or(|v| v.len() < 13) {
        return Err("Downloaded replay contains no playable replay data".into());
    }
    if !rows.iter().any(|s| {
        replay.mode as u8 == s.mode
            && replay
                .beatmap_hash
                .as_ref()
                .is_some_and(|h| h.eq_ignore_ascii_case(&s.map_hash))
            && chrono::DateTime::parse_from_rfc3339(&s.date).is_ok_and(|d| {
                (replay.timestamp.timestamp_millis() - d.timestamp_millis()).abs() <= 1000
            })
            && replays::matching_hits(&replay, s)
            && (s.gameplay_lazer || s.raw_score == replay.score)
    }) {
        return Err(
            "Downloaded replay does not match this score's map, date, combo, or judgments".into(),
        );
    }
    Ok(())
}
pub(crate) fn saved_bytes(
    c: &Connection,
    id: &str,
    rows: &[Score],
    budget: &mut replays::ReadBudget,
) -> Result<Option<Vec<u8>>, String> {
    let exists = c.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='online_replay_exports')",
        [],
        |r| r.get::<_, bool>(0),
    ).map_err(|e| e.to_string())?;
    if !exists {
        return Ok(None);
    }
    let mut q = c
        .prepare_cached("SELECT path FROM online_replay_exports WHERE id=?1")
        .map_err(|e| e.to_string())?;
    for candidate_id in std::iter::once(id).chain(
        rows.iter()
            .map(|score| score.id.as_str())
            .filter(|candidate| *candidate != id),
    ) {
        for file in q
            .query_map([candidate_id], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?
            .flatten()
        {
            if budget.exhausted() {
                return Ok(None);
            }
            let p = Path::new(&file);
            if p.is_absolute()
                && let Ok(bytes) = budget.read(p)
                && verify(&bytes, rows).is_ok()
            {
                return Ok(Some(bytes));
            }
        }
    }
    Ok(None)
}

/// A previous online download can be exported even while the native app is offline.
#[cfg(test)]
pub fn copy_cached_replay(
    path: &Path,
    cache: &Path,
    id: &str,
    directory: &Path,
) -> Result<Option<PathBuf>, String> {
    let source = replays::open_read_only(path)?;
    let rows = replays::records(&source, id)?;
    let cache = replays::open_read_only(cache)?;
    saved_bytes(&cache, id, &rows, &mut replays::ReadBudget::default())?
        .map(|bytes| replays::save_into(&source, directory, &rows, &bytes))
        .transpose()
}

#[cfg(test)]
pub fn has_cached_replay(path: &Path, cache: &Path, id: &str) -> Result<bool, String> {
    let source = replays::open_read_only(path)?;
    let rows = replays::records(&source, id)?;
    let cache = replays::open_read_only(cache)?;
    Ok(saved_bytes(&cache, id, &rows, &mut replays::ReadBudget::default())?.is_some())
}

pub fn preferred_score_url(path: &Path, id: &str) -> Result<String, String> {
    let c = replays::open_read_only(path)?;
    // Read one extra alias so a truncated group cannot hide a conflicting ID.
    let rows = replays::record_group(&c, id, 65)?;
    let primary = rows
        .iter()
        .find(|row| row.id == id)
        .ok_or("Unknown score")?;
    // A direct ID remains useful without local beatmap bytes. A linked
    // recording must still agree with the chosen play before lending its ID.
    let aliases = rows
        .iter()
        .filter(|row| crate::lazer::linked_play(primary, row));
    for legacy in [false, true] {
        let url = |row: &Score| {
            let value = if legacy {
                &row.legacy_online_id
            } else {
                &row.solo_online_id
            };
            let number = value.as_deref().filter(|v| v.len() <= 19)?;
            crate::links::score_url(number, row.mode, legacy).ok()
        };
        if let Some(link) = url(primary) {
            return Ok(link);
        }
        if rows.len() > 65 {
            continue;
        }
        let mut links = aliases.clone().filter_map(url);
        if let Some(link) = links.next()
            && links.all(|other| other == link)
        {
            return Ok(link);
        }
    }
    Err("This score has no online score ID".into())
}
#[cfg(test)]
#[path = "online_replays_tests.rs"]
mod tests;
