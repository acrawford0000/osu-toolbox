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
            let r = self
                .api
                .replay(&choice.key)
                .map_err(|error| error.to_string())?;
            if r.status == 404 {
                remember(c, &choice, false)?;
                continue;
            }
            if !(200..300).contains(&r.status) {
                return Err(format!(
                    "Replay download unavailable (HTTP {}). Reconnect or retry later.",
                    r.status
                ));
            }
            let bytes = r.body;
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
    let id = if candidate.key.matches('/').count() == 1 {
        value["id"].as_u64()
    } else {
        value["legacy_score_id"].as_u64()
    };
    let expected = candidate
        .key
        .rsplit('/')
        .next()
        .and_then(|v| v.parse::<u64>().ok());
    id == expected
        && value["ruleset_id"].as_u64() == Some(u64::from(s.mode))
        && value["beatmap"]["checksum"]
            .as_str()
            .is_none_or(|hash| hash.eq_ignore_ascii_case(&s.map_hash))
        && value["ended_at"]
            .as_str()
            .and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok())
            .zip(chrono::DateTime::parse_from_rfc3339(&s.date).ok())
            .is_some_and(|(a, b)| (a.timestamp_millis() - b.timestamp_millis()).abs() <= 1000)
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
) -> Result<Option<Vec<u8>>, String> {
    saved_bytes_for_records(c, id, rows)
}

fn saved_bytes_for_records(
    c: &Connection,
    id: &str,
    rows: &[Score],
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
            let p = Path::new(&file);
            if p.is_absolute()
                && std::fs::metadata(p)
                    .is_ok_and(|m| m.is_file() && m.len() <= osu_stable::MAX_REPLAY_BYTES as u64)
                && let Ok(bytes) = osu_media::read_file(p, osu_stable::MAX_REPLAY_BYTES)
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
    saved_bytes_for_records(&cache, id, &rows)?
        .map(|bytes| replays::save_into(&source, directory, &rows, &bytes))
        .transpose()
}

#[cfg(test)]
pub fn has_cached_replay(path: &Path, cache: &Path, id: &str) -> Result<bool, String> {
    let source = replays::open_read_only(path)?;
    let rows = replays::records(&source, id)?;
    let cache = replays::open_read_only(cache)?;
    Ok(saved_bytes_for_records(&cache, id, &rows)?.is_some())
}

pub fn preferred_score_url(path: &Path, id: &str) -> Result<String, String> {
    let c = replays::open_read_only(path)?;
    let rows = replays::records(&c, id)?;
    let choices = candidates(&rows);
    let choice = choices
        .iter()
        .find(|item| item.key.matches('/').count() == 1)
        .or_else(|| choices.first())
        .ok_or("This score has no online score ID")?;
    let legacy = choice.key.matches('/').count() != 1;
    let id = choice.key.rsplit('/').next().ok_or("Missing score ID")?;
    crate::links::score_url(id, choice.score.mode, legacy)
}
#[cfg(test)]
#[path = "online_replays_tests.rs"]
mod tests;
