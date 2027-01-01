mod inventory;
mod loose;
mod search;

pub(crate) use inventory::RecordingGrants;
pub use inventory::{
    Recording, RecordingCopy, RecordingInventory, RecordingListEdit, RecordingLists, RecordingScan,
};
pub(crate) use loose::ReplayFolders;
pub(crate) use search::{PlayerCache, RankCache, TextIndex};
pub use search::{
    ReplayComparison, ReplayModFilter, ReplayNameLink, ReplayOrder, ReplayScope, ReplaySearchPage,
    ReplaySort,
};

use crate::library::{self, Score};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayInfo {
    pub id: String,
    pub filename: String,
}
#[derive(Serialize)]
pub struct Availability {
    pub available: Vec<ReplayInfo>,
    pub warning: Option<String>,
}

/// Path-free results for a page of scores from the last committed scan.
#[derive(Serialize)]
pub struct LocalReplays {
    /// IDs with a matching, verified local recording.
    pub available: Vec<String>,
    /// An installation is offline or its replay index needs a rescan.
    pub warning: bool,
}

/// A verified local attempt without replay data or file paths.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayAttempt {
    /// Canonical Score Explorer ID for [crate::Profile::replay_bytes].
    pub id: String,
    /// Installation that holds the recording.
    pub source: String,
    /// Original basename for a loose export.
    pub filename: Option<String>,
    /// Exact beatmap revision.
    pub hash: String,
    /// Recorded ruleset.
    pub mode: u8,
    /// Display name at play time.
    pub player: String,
    /// Play timestamp in RFC 3339 format.
    pub date: String,
    /// Beatmap title.
    pub title: String,
    /// Estimated Japanese reading. Never an identifier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_reading: Option<String>,
    /// Mapper-provided title when distinct.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_romanized: Option<String>,
    /// Song artist.
    pub artist: String,
    /// Difficulty name.
    pub difficulty: String,
    /// Mapper of the recorded difficulty, or empty when unknown.
    pub mapper: String,
    /// Recorded fixed clock multiplier, if known. Variable rates have no single value.
    pub rate: Option<f64>,
    /// Legacy mod mask.
    pub mods: u32,
    /// Numeric Difficulty Adjust overrides for this play, without unrelated settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub difficulty_adjust: Option<serde_json::Value>,
    /// Display names for recorded or legacy mods.
    pub mods_display: String,
    /// Recorded accuracy percentage, when available.
    pub accuracy: Option<f64>,
    /// Cached play PP from the selected Score Explorer calculator, if verified.
    pub pp: Option<f64>,
    /// Modded difficulty from the same calculation as the play PP.
    pub stars: Option<f64>,
    /// Effective difficulty from the exact imported play, when available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub played: Option<crate::PlayedDifficulty>,
    /// Score as recorded in the history entry or replay header.
    pub raw_score: u32,
    /// Recorded highest combo.
    pub combo: u32,
    /// Recorded 300-equivalent count, interpreted by ruleset.
    pub n300: u32,
    /// Recorded 100-equivalent count, interpreted by ruleset.
    pub n100: u32,
    /// Recorded 50-equivalent count, interpreted by ruleset.
    pub n50: u32,
    /// Recorded Geki count, used for MAX judgements in osu!mania.
    pub n_geki: u32,
    /// Recorded Katu count, used for mania 200s or missed tiny droplets in osu!catch.
    pub n_katu: u32,
    /// Recorded miss count.
    pub misses: u32,
}

/// An account identified by a recording or its matching score history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReplayPlayer {
    /// The numeric osu! account ID.
    pub id: u64,
    /// Legacy imports may have filled in an account by username. Confirm
    /// before treating this ID as the player's identity in other recordings.
    pub inferred: bool,
}

impl ReplayAttempt {
    fn from_score(db: &Connection, mut score: Score, lazer: bool) -> Result<Self, crate::Error> {
        crate::calculators::project_play(db, &mut score, lazer)?;
        let (rate, difficulty_adjust) = score_settings(&score);
        Ok(Self {
            played: score.played_difficulty(),
            rate,
            difficulty_adjust,
            id: score.id,
            source: score.source,
            filename: None,
            hash: score.map_hash.to_ascii_lowercase(),
            mode: score.mode,
            player: score.player,
            date: score.date,
            title_reading: crate::readings::reading(&score.title),
            title_romanized: score
                .title_romanized
                .filter(|s| s.len() <= 512 && s != &score.title),
            title: score.title,
            artist: score.artist,
            difficulty: score.difficulty,
            mapper: score.mapper,
            mods: score.mods,
            mods_display: if score.mods_display.trim().is_empty() {
                legacy_mod_text(score.mods)
            } else {
                score.mods_display
            },
            accuracy: score.accuracy,
            pp: score.pp,
            stars: score.stars,
            raw_score: score.raw_score,
            combo: score.combo,
            n300: score.n300,
            n100: score.n100,
            n50: score.n50,
            n_geki: score.n_geki,
            n_katu: score.n_katu,
            misses: score.misses,
        })
    }
}

fn score_settings(score: &Score) -> (Option<f64>, Option<serde_json::Value>) {
    mod_settings(score.mods, &score.mods_json)
}

pub(crate) fn mod_settings(bits: u32, json: &str) -> (Option<f64>, Option<serde_json::Value>) {
    let mods = if json.is_empty() {
        None
    } else {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
            return (None, None);
        };
        Some(value)
    };
    let rate = osu_replay::fixed_rate(bits, mods.as_ref()).ok().flatten();
    let adjust = mods.as_ref().and_then(|items| {
        let settings = items
            .as_array()?
            .iter()
            .find(|m| m.get("acronym").and_then(|a| a.as_str()) == Some("DA"))?
            .get("settings")?;
        let mut values = serde_json::Map::new();
        for key in [
            "approach_rate",
            "circle_size",
            "overall_difficulty",
            "drain_rate",
        ] {
            if let Some(value) = settings
                .get(key)
                .filter(|v| v.as_f64().is_some_and(|n| (0.0..=11.0).contains(&n)))
            {
                values.insert(key.to_owned(), value.clone());
            }
        }
        (!values.is_empty()).then_some(serde_json::Value::Object(values))
    });
    (rate, adjust)
}

fn legacy_mod_text(mods: u32) -> String {
    rosu_mods::GameModsIntermode::from_bits(mods).to_string()
}

impl crate::Profile {
    /// Read the same verified local recording used by export, without making a copy.
    ///
    /// # Errors
    /// Returns a storage or permission error if the committed library cannot be read.
    ///
    /// # Examples
    /// ```
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let dir = tempfile::tempdir()?;
    /// let profile = score_engine::Profile::open(dir.path())?;
    /// for play in profile.replay_attempts(None)? {
    ///     let bytes = profile.replay_bytes(&play.id)?;
    ///     // A replay file can have disappeared since listing the play.
    /// }
    /// # Ok(()) }
    /// ```
    pub fn replay_bytes(&self, id: &str) -> Result<Option<Vec<u8>>, crate::Error> {
        self.check_folders()?;
        let mut reader = self.music_reader()?;
        let db = reader.transaction().map_err(crate::collections::sql)?;
        let rows = playback_records(&db, id)?;
        Ok(local_bytes(&db, id, &rows, &mut ReadBudget::default())?)
    }

    /// Verify at most 64 recent scores and return up to 24 playable attempts.
    /// Passing an exact revision restricts the search before applying the limits.
    /// All candidates and cached downloads share a 128 MiB read budget.
    ///
    /// # Errors
    /// Rejects malformed checksums, changed grants and unreadable score histories.
    pub fn replay_attempts(&self, hash: Option<&str>) -> Result<Vec<ReplayAttempt>, crate::Error> {
        use crate::collections::sql;
        if hash.is_some_and(|h| osu_source::revision_md5(h).is_none()) {
            return Err(crate::Error::Operation("Invalid beatmap revision".into()));
        }
        self.check_folders()?;
        let mut reader = self.music_reader()?;
        let db = reader.transaction().map_err(sql)?;
        // Keep the hash-specific branch usable with scores_map_hash_lower.
        // A lazer import can identify a difficulty only by its store SHA.
        let scope = if hash.is_some() {
            "lower(json_extract(data,'$.mapHash')) IN (
                SELECT lower(?1) UNION ALL SELECT sha FROM verified_revisions WHERE md5=lower(?1))"
        } else {
            "?1 IS NULL"
        };
        let mut statement = db
            .prepare(&format!(
                "SELECT id FROM scores WHERE {scope}
             AND NOT EXISTS (SELECT 1 FROM score_links WHERE alias_id=scores.id)
             ORDER BY json_extract(data,'$.date') DESC, id LIMIT 64"
            ))
            .map_err(sql)?;
        let mut result = Vec::with_capacity(24);
        let lazer = crate::calculators::selected(&db) == "lazer";
        let mut budget = ReadBudget::default();
        for id in statement
            .query_map([hash], |row| row.get::<_, String>(0))
            .map_err(sql)?
        {
            let id = id.map_err(sql)?;
            let rows = playback_records(&db, &id)?;
            if local_bytes(&db, &id, &rows, &mut budget)?.is_some()
                && let Some(score) = rows.into_iter().next()
            {
                result.push(ReplayAttempt::from_score(&db, score, lazer)?);
            }
            if result.len() == 24 || budget.exhausted() {
                break;
            }
        }
        Ok(result)
    }

    /// Verify up to 100 local replays without reserving the writer or starting Realm.
    ///
    /// # Errors
    /// Rejects oversized pages and unreadable score libraries.
    pub fn local_replays(&self, ids: &[String]) -> Result<LocalReplays, crate::Error> {
        if ids.len() > 100 {
            return Err(crate::Error::Operation(
                "Check at most 100 scores at a time".into(),
            ));
        }
        self.check_folders()?;
        let mut reader = open_read_only(&self.path)?;
        let snapshot = reader.transaction().map_err(|e| e.to_string())?;
        let warning = crate::sources::list(&snapshot)?.iter().any(|source| {
            if !source.is_readable() {
                return true;
            }
            if source.kind != "lazer" {
                return false;
            }
            let root = Path::new(&source.root);
            let install = crate::sources::key("lazer", root);
            let saved = metadata(&snapshot, &format!("replay_stamp:{install}"));
            !media_stamp(root).is_ok_and(|stamp| saved.as_ref() == Some(&stamp))
        });
        let matches = check_local(&snapshot, ids, None)?;
        Ok(LocalReplays {
            available: matches.available.into_iter().map(|item| item.id).collect(),
            warning,
        })
    }
}

fn metadata(c: &Connection, key: &str) -> Option<String> {
    c.query_row("SELECT data FROM metadata WHERE key=?1", [key], |r| {
        r.get(0)
    })
    .optional()
    .ok()
    .flatten()
}
fn table(c: &Connection) -> Result<(), String> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS audio_files(hash TEXT NOT NULL,source_key TEXT NOT NULL,path TEXT NOT NULL,PRIMARY KEY(hash,source_key)); CREATE TABLE IF NOT EXISTS replay_files(id TEXT PRIMARY KEY,path TEXT NOT NULL); CREATE TABLE IF NOT EXISTS replay_locations(id TEXT NOT NULL,source_key TEXT NOT NULL,path TEXT NOT NULL,PRIMARY KEY(id,source_key));",
    )
    .map_err(|e| e.to_string())
}
// Index references from an immutable snapshot, without revisiting PP calculations.
pub fn refresh_lazer(path: &Path) -> Result<(), String> {
    refresh_lazer_with_control(
        path,
        &crate::scan::Controller::default(),
        &mut crate::catalog::Refresh::default(),
    )
}

pub(crate) fn refresh_lazer_with_control(
    path: &Path,
    control: &crate::scan::Controller,
    refresh: &mut crate::catalog::Refresh,
) -> Result<(), String> {
    let c = library::db(path)?;
    let mut errors = Vec::new();
    for source in crate::sources::list(&c)?
        .into_iter()
        .filter(|s| s.kind == "lazer")
    {
        control.checkpoint("Indexing lazer media", 0, 0)?;
        if !source.available() {
            refresh.keep_collections.push(source.id());
            errors.push("Installation moved or unavailable".into());
            continue;
        }
        match refresh_one(path, Path::new(&source.root), control) {
            Ok(None) => continue,
            Ok(Some(warning)) => errors.push(warning),
            Err(e) => {
                refresh.incomplete = true;
                errors.push(e);
            }
        }
        refresh.keep_collections.push(source.id());
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}
fn media_stamp(root: &Path) -> Result<String, String> {
    let stamp = library::stamp(&root.join("client.realm"))?;
    // library::stamp already includes the canonical path. The picker spelling can vary.
    Ok(format!("media-7:{stamp}"))
}

/// Cached associations for a single lazer store file in one installation.
#[derive(Deserialize, Serialize)]
pub(crate) struct MapMedia {
    pub audio: Option<String>,
    pub background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_id: Option<String>,
}

fn refresh_one(
    path: &Path,
    root: &Path,
    control: &crate::scan::Controller,
) -> Result<Option<String>, String> {
    let mut c = library::db(path)?;
    table(&c)?;
    let install = crate::sources::key("lazer", root);
    let stamp_key = format!("replay_stamp:{install}");
    let fingerprint = media_stamp(root)?;
    if metadata(&c, &stamp_key).as_deref() == Some(&fingerprint) {
        return Ok(None);
    }
    let (export, collections) = osu_lazer::media_and_collections(root, || {
        control.checkpoint("Indexing lazer media", 0, 0).is_err()
    })
    .map_err(|error| error.to_string())?;
    let tx = c.transaction().map_err(|e| e.to_string())?;
    let collection_error = match collections {
        Ok(lists) => {
            crate::collections::lazer(&tx, &install, lists, control)?;
            None
        }
        Err(err) => Some(err),
    };
    tx.execute(
        "DELETE FROM replay_locations WHERE source_key=?1",
        [&install],
    )
    .map_err(|e| e.to_string())?;
    let total = export.rows.len() + export.audio.len() + export.maps.len();
    let mut indexed: usize = 0;
    let mut progress = || -> Result<(), String> {
        if indexed.is_multiple_of(256) {
            control.checkpoint("Saving lazer media", indexed, total)?;
        }
        indexed += 1;
        Ok(())
    };
    {
        let mut insert = tx
            .prepare("INSERT OR REPLACE INTO replay_locations VALUES(?1,?2,?3)")
            .map_err(|e| e.to_string())?;
        for row in export.rows {
            progress()?;
            if let Some(file) = row.path {
                insert
                    .execute(params![row.id, install, file])
                    .map_err(|e| e.to_string())?;
            }
        }
    }
    tx.execute("DELETE FROM audio_files WHERE source_key=?1", [&install])
        .map_err(|e| e.to_string())?;
    {
        let mut insert = tx
            .prepare("INSERT OR REPLACE INTO audio_files VALUES(?1,?2,?3)")
            .map_err(|e| e.to_string())?;
        for audio in export.audio {
            progress()?;
            insert
                .execute(params![audio.hash, install, audio.path])
                .map_err(|e| e.to_string())?;
        }
    }
    tx.execute_batch("CREATE TABLE IF NOT EXISTS map_locations(source_key TEXT NOT NULL,path TEXT NOT NULL,data TEXT NOT NULL DEFAULT '{}',PRIMARY KEY(source_key,path));").map_err(|e|e.to_string())?;
    let has_data = {
        let mut q = tx
            .prepare("PRAGMA table_info(map_locations)")
            .map_err(|e| e.to_string())?;
        q.query_map([], |r| r.get::<_, String>(1))
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .any(|v| v == "data")
    };
    if !has_data {
        tx.execute_batch("ALTER TABLE map_locations ADD COLUMN data TEXT NOT NULL DEFAULT '{}'")
            .map_err(|e| e.to_string())?;
    }
    tx.execute("DELETE FROM map_locations WHERE source_key=?1", [&install])
        .map_err(|e| e.to_string())?;
    {
        // A store file can be linked from multiple difficulties. Keep it
        // playable but never let the last conflicting row choose a set.
        let mut insert = tx
            .prepare(
                "INSERT INTO map_locations(source_key,path,data) VALUES(?1,?2,?3)
                ON CONFLICT(source_key,path) DO UPDATE SET data=CASE
                  WHEN data=excluded.data THEN data
                  ELSE json_remove(excluded.data,'$.set_id') END",
            )
            .map_err(|e| e.to_string())?;
        for map in export.maps {
            progress()?;
            // Only installed locations are retired. Historical scores, audio
            // and replay references above are independent of set deletion.
            if map.delete_pending {
                continue;
            }
            let data = MapMedia {
                audio: map.audio,
                background: map.background,
                set_id: map.set_id,
            };
            insert
                .execute(params![
                    install,
                    map.path,
                    serde_json::to_string(&data).map_err(|e| e.to_string())?
                ])
                .map_err(|e| e.to_string())?;
        }
    }
    if collection_error.is_none() {
        tx.execute(
            "INSERT OR REPLACE INTO metadata VALUES(?1,?2)",
            [&stamp_key, &fingerprint],
        )
        .map_err(|e| e.to_string())?;
    }
    control.checkpoint("Saving lazer media", total, total)?;
    if media_stamp(root)? != fingerprint {
        return Err(
            "client.realm changed during replay indexing. Retry when saving finishes.".into(),
        );
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(collection_error.map(|e| e.to_string()))
}

fn within(base: &Path, candidate: &Path) -> Option<PathBuf> {
    osu_media::safe_file(base, candidate)
}
fn stable_filename(s: &Score) -> Option<String> {
    if s.map_hash.len() != 32 || !s.map_hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let date = chrono::DateTime::parse_from_rfc3339(&s.date).ok()?;
    let ticks = i128::from(date.timestamp()) * 10_000_000
        + i128::from(date.timestamp_subsec_nanos() / 100)
        + 116_444_736_000_000_000;
    Some(format!("{}-{ticks}.osr", s.map_hash))
}
pub(crate) fn records(c: &Connection, id: &str) -> Result<Vec<Score>, String> {
    record_group(c, id, -1)
}

pub(super) fn record_group(c: &Connection, id: &str, aliases: i32) -> Result<Vec<Score>, String> {
    let mut q = c
        .prepare_cached(
            "SELECT data FROM scores WHERE id=?1 OR id IN (
        SELECT alias_id FROM score_links WHERE canonical_id=?1 LIMIT ?2)
        ORDER BY id DESC",
        )
        .map_err(|e| e.to_string())?;
    q.query_map(params![id, aliases], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .map(|r| serde_json::from_str(&r.map_err(|e| e.to_string())?).map_err(|e| e.to_string()))
        .collect()
}

pub(crate) fn playback_records(c: &Connection, id: &str) -> Result<Vec<Score>, crate::Error> {
    let mut rows = record_group(c, id, 64)?;
    if rows.iter().any(|s| s.map_hash.len() == 64) {
        crate::Profile::project_revisions(c, &mut rows)?;
    }
    // Never follow a stale alias to another revision or another game mode,
    // including when looking up a previously downloaded recording.
    let Some(index) = rows.iter().position(|s| s.id == id) else {
        return Ok(Vec::new());
    };
    let primary = rows.swap_remove(index);
    // A store SHA identifies a file, but has no direct comparison with the
    // MD5 recorded in an .osr. Require the catalog's verified projection.
    if primary.mode > 3 || osu_source::revision_md5(&primary.map_hash).is_none() {
        return Ok(Vec::new());
    }
    rows.retain(|s| s.mode == primary.mode && s.map_hash.eq_ignore_ascii_case(&primary.map_hash));
    rows.insert(0, primary);
    Ok(rows)
}
fn candidates(c: &Connection, score: &Score) -> Vec<PathBuf> {
    let sources = crate::sources::list(c).unwrap_or_default();
    files_for_score(c, score, sources.iter().filter(|s| s.available()))
}

fn files_for_score<'a>(
    c: &Connection,
    score: &Score,
    sources: impl Iterator<Item = &'a crate::sources::GameSource>,
) -> Vec<PathBuf> {
    sources
        .filter(|s| s.kind == score.source)
        .flat_map(|source| installed_files(c, score, source).unwrap_or_default())
        .collect()
}

fn installed_files(
    db: &Connection,
    score: &Score,
    source: &crate::GameSource,
) -> Result<Vec<PathBuf>, rusqlite::Error> {
    let root = Path::new(&source.root);
    if score.source == "stable" {
        return Ok(stable_filename(score)
            .and_then(|name| within(root, &Path::new("Data/r").join(name)))
            .into_iter()
            .collect());
    }
    let mut query = db.prepare_cached(
        "SELECT path FROM replay_locations WHERE id=?1 AND source_key=?2
         UNION SELECT path FROM replay_files WHERE id=?1",
    )?;
    let install = crate::sources::key("lazer", root);
    let rows = query.query_map(params![score.id, install], |r| r.get::<_, String>(0))?;
    let base = root.join("files");
    let mut files = Vec::new();
    for row in rows {
        if let Some(file) = within(&base, Path::new(&row?)) {
            files.push(file);
        }
    }
    Ok(files)
}
// Reconstructed standard headers can omit combo-end bonuses. Catch and mania
// still need their extra judgements, even when the primary counts agree.
pub(crate) fn matching_hits(replay: &osu_db::Replay, s: &Score) -> bool {
    u32::from(replay.max_combo) == s.combo
        && u32::from(replay.count_300) == s.n300
        && u32::from(replay.count_100) == s.n100
        && u32::from(replay.count_50) == s.n50
        && u32::from(replay.count_miss) == s.misses
        && (s.mode != 3 || u32::from(replay.count_geki) == s.n_geki)
        && (!matches!(s.mode, 2 | 3) || u32::from(replay.count_katsu) == s.n_katu)
}

pub(crate) struct ReadBudget {
    bytes: usize,
    checks: usize,
}

impl Default for ReadBudget {
    fn default() -> Self {
        Self {
            bytes: 128 << 20,
            checks: 256,
        }
    }
}

impl ReadBudget {
    pub(crate) fn exhausted(&self) -> bool {
        self.bytes == 0 || self.checks == 0
    }

    pub(crate) fn read(&mut self, file: &Path) -> std::io::Result<Vec<u8>> {
        use std::io::ErrorKind;
        self.checks = self.checks.checked_sub(1).ok_or(ErrorKind::FileTooLarge)?;
        let len = usize::try_from(osu_media::database_size(file)?)
            .ok()
            .filter(|n| *n <= osu_stable::MAX_REPLAY_BYTES)
            .ok_or(ErrorKind::FileTooLarge)?;
        // Charge before the read, including changed files and failed checks.
        self.bytes = self.bytes.checked_sub(len).ok_or(ErrorKind::FileTooLarge)?;
        osu_media::read_file(file, len)
    }
}

fn verified(file: &Path, score: &Score, budget: &mut ReadBudget) -> Result<Vec<u8>, String> {
    let bytes = budget.read(file).map_err(|e| e.to_string())?;
    let replay = osu_stable::replay(&bytes).map_err(|e| format!("Cannot read replay: {e}"))?;
    let date = chrono::DateTime::parse_from_rfc3339(&score.date).map_err(|e| e.to_string())?;
    if replay.mode as u8 != score.mode
        || !matching_hits(&replay, score)
        || (replay.timestamp.timestamp_millis() - date.timestamp_millis()).abs() > 1
        || (score.map_hash.len() == 32
            && !replay
                .beatmap_hash
                .as_deref()
                .is_some_and(|hash| hash.eq_ignore_ascii_case(&score.map_hash)))
        || (score.source == "stable"
            && (replay.player_name.as_deref() != Some(&score.player)
                || replay.score != score.raw_score))
        || replay
            .raw_replay_data
            .as_ref()
            .is_none_or(|data| data.len() < 13)
    {
        return Err("Replay is incomplete or does not match this score".into());
    }
    Ok(bytes)
}
pub fn filename(score: &Score) -> String {
    let name = format!(
        "{} - {} - {} [{}] ({})",
        score.player,
        score.artist,
        score.title,
        score.difficulty,
        score.date.get(..10).unwrap_or("unknown-date")
    );
    let clean: String = name
        .chars()
        .filter(|ch| !ch.is_control() && !"<>:\"/\\|?*".contains(*ch))
        .take(160)
        .collect();
    // Leave room for " (9999).osr" even on byte-limited filesystems.
    let stem = &clean[..clean.floor_char_boundary(240)];
    format!("{}.osr", stem.trim().trim_end_matches('.'))
}
pub fn availability(
    path: &Path,
    ids: &[String],
    warning: Option<String>,
) -> Result<Availability, String> {
    if ids.len() > 100 {
        return Err("Check at most 100 scores at a time".into());
    }
    let c = library::db(path)?;
    table(&c)?;
    check_local(&c, ids, warning)
}

/// Verify local recordings without creating indexes or updating the library.
#[cfg(test)]
pub fn availability_read_only(path: &Path, id: &str) -> Result<bool, String> {
    let c = open_read_only(path)?;
    let rows = records(&c, id)?;
    has_local(&c, id, &rows)
}

pub(crate) fn open_read_only(path: &Path) -> Result<Connection, String> {
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("Could not open the saved score library: {e}"))?;
    c.busy_timeout(std::time::Duration::from_secs(2))
        .map_err(|e| e.to_string())?;
    crate::catalog::overlay::attach(&c, path)?;
    Ok(c)
}

fn has_local(c: &Connection, id: &str, rows: &[Score]) -> Result<bool, String> {
    Ok(local_bytes(c, id, rows, &mut ReadBudget::default())?.is_some())
}

fn local_bytes(
    c: &Connection,
    id: &str,
    rows: &[Score],
    budget: &mut ReadBudget,
) -> Result<Option<Vec<u8>>, String> {
    if rows.is_empty() {
        return Ok(None);
    }
    for score in rows {
        if budget.exhausted() {
            return Ok(None);
        }
        for file in candidates(c, score) {
            if let Ok(bytes) = verified(&file, score, budget) {
                return Ok(Some(bytes));
            }
        }
    }
    crate::online_replays::saved_bytes(c, id, rows, budget)
}

fn check_local(
    c: &Connection,
    ids: &[String],
    warning: Option<String>,
) -> Result<Availability, String> {
    let mut available = Vec::new();
    for id in ids {
        let rows = records(c, id)?;
        if has_local(c, id, &rows)? {
            available.push(ReplayInfo {
                id: id.clone(),
                filename: filename(&rows[0]),
            });
        }
    }
    Ok(Availability { available, warning })
}
pub(super) fn outside_game(directory: &Path, sources: &[crate::GameSource]) -> bool {
    if !osu_media::pinned_directory(directory) {
        return false;
    }
    for parent in directory.ancestors() {
        if [
            "osu!.db",
            "scores.db",
            "osu!.exe",
            "client.realm",
            "osu!lazer.exe",
        ]
        .iter()
        .any(|name| parent.join(name).try_exists().unwrap_or(true))
        {
            return false;
        }
    }
    !sources.iter().any(|game| {
        std::iter::once(game.root.as_str())
            .chain(game.songs.as_deref())
            .any(|root| {
                directory.starts_with(root)
                    || directory
                        .ancestors()
                        .any(|parent| osu_media::matches_directory(Path::new(root), parent))
            })
    })
}

pub(crate) fn destination(c: &Connection, directory: &Path) -> Result<PathBuf, String> {
    let directory = directory
        .canonicalize()
        .map_err(|_| "Choose an existing replay export folder".to_string())?;
    if !directory.is_dir() {
        return Err("Replay export destination must be a folder".into());
    }
    for source in crate::sources::list(c)? {
        if let Ok(base) = PathBuf::from(&source.root)
            .join(if source.kind == "stable" {
                "Data"
            } else {
                "files"
            })
            .canonicalize()
            && directory.starts_with(base)
        {
            return Err("Choose a folder outside the game's internal data storage".into());
        }
    }
    Ok(directory)
}
pub fn export(path: &Path, id: &str, directory: &Path) -> Result<PathBuf, String> {
    let c = library::db(path)?;
    table(&c)?;
    export_into(&c, id, directory)
}

/// Export a verified copy while leaving the score library read-only.
#[cfg(test)]
pub fn export_read_only(path: &Path, id: &str, directory: &Path) -> Result<PathBuf, String> {
    export_into(&open_read_only(path)?, id, directory)
}

pub(crate) fn export_into(c: &Connection, id: &str, directory: &Path) -> Result<PathBuf, String> {
    destination(c, directory)?;
    let rows = records(c, id)?;
    let bytes = local_bytes(c, id, &rows, &mut ReadBudget::default())?.ok_or(
        "A matching local replay is no longer available. Check your game folders and rescan.",
    )?;
    save_into(c, directory, &rows, &bytes)
}
pub(crate) fn save_into(
    c: &Connection,
    directory: &Path,
    rows: &[Score],
    bytes: &[u8],
) -> Result<PathBuf, String> {
    let directory = destination(c, directory)?;
    let name = filename(rows.first().ok_or("Unknown score")?);
    let stem = name.trim_end_matches(".osr");
    for index in 0..10_000 {
        let destination = directory.join(if index == 0 {
            name.clone()
        } else {
            format!("{stem} ({index}).osr")
        });
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&destination)
        {
            Ok(mut output) => {
                if let Err(e) = output.write_all(bytes).and_then(|_| output.sync_all()) {
                    drop(output);
                    let _ = fs::remove_file(&destination);
                    return Err(e.to_string());
                }
                return Ok(destination);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("Too many replay files with the same name in this folder".into())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn score(source: &str) -> Score {
        serde_json::from_value(serde_json::json!({"id":format!("{source}:fixture"),"mapHash":"0123456789abcdef0123456789abcdef","player":"Fixture","date":"2017-01-01T00:00:00Z","mode":0,"title":"Title?","artist":"Artist","difficulty":"Test","mapper":"Test","mods":0,"n300":99,"n100":1,"n50":0,"misses":0,"combo":100,"maxCombo":100,"rawScore":12345,"accuracy":99.0,"fc":true,"ss":false,"stars":null,"pp":null,"fcPp":null,"source":source,"status":"Fixture","hasArtwork":false})).unwrap()
    }
    #[test]
    fn long_unicode_filenames_leave_space_for_duplicate_suffixes() {
        let mut play = score("lazer");
        play.title = "長い🎵".repeat(90);
        let filename = filename(&play);
        let stem = filename.strip_suffix(".osr").unwrap();
        assert!(stem.contains("長い🎵"));
        assert!(format!("{stem} (9999).osr").len() <= 255);
    }
    pub(crate) fn replay_bytes(score: &Score, version: u32) -> Vec<u8> {
        let replay = osu_db::Replay {
            mode: osu_db::Mode::from_raw(score.mode).unwrap(),
            version,
            beatmap_hash: Some(score.map_hash.clone()),
            player_name: Some(score.player.clone()),
            replay_hash: None,
            count_300: u16::try_from(score.n300).unwrap(),
            count_100: u16::try_from(score.n100).unwrap(),
            count_50: u16::try_from(score.n50).unwrap(),
            count_geki: u16::try_from(score.n_geki).unwrap(),
            count_katsu: u16::try_from(score.n_katu).unwrap(),
            count_miss: u16::try_from(score.misses).unwrap(),
            score: score.raw_score,
            max_combo: u16::try_from(score.combo).unwrap(),
            perfect_combo: true,
            mods: osu_db::ModSet::from_bits(score.mods),
            life_graph: None,
            timestamp: chrono::DateTime::parse_from_rfc3339(&score.date)
                .unwrap()
                .to_utc(),
            replay_data: None,
            raw_replay_data: Some(vec![
                93, 0, 0, 128, 0, 255, 255, 255, 255, 255, 255, 255, 255, 0, 24, 31, 2, 67, 81, 3,
                180, 14, 134, 195, 201, 57, 249, 30, 119, 32, 159, 24, 94, 214, 198, 32, 134, 3,
                161, 140, 121, 56, 162, 255, 238, 252, 0, 0,
            ]),
            online_score_id: 1,
        };
        let mut bytes = Vec::new();
        replay.to_writer(&mut bytes, None).unwrap();
        if version >= 30_000_001 {
            bytes.extend_from_slice(b"preserve-lazer-extension-exactly");
        }
        bytes
    }
    #[test]
    fn local_replay_rejects_mismatched_combo_and_judgements() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fixture.osr");
        let mut play = score("stable");
        fs::write(&path, replay_bytes(&play, 20170101)).unwrap();
        let mut budget = ReadBudget::default();
        assert!(verified(&path, &play, &mut budget).is_ok());
        play.combo -= 1;
        assert!(verified(&path, &play, &mut budget).is_err());
        play.combo += 1;
        play.n100 += 1;
        assert!(verified(&path, &play, &mut budget).is_err());
    }

    #[test]
    fn scanning_charges_invalid_files_before_trying_another_candidate() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("broken.osr");
        fs::write(&file, b"partial").unwrap();
        let mut budget = ReadBudget {
            bytes: 7,
            checks: 2,
        };
        assert!(verified(&file, &score("lazer"), &mut budget).is_err());
        assert!(budget.exhausted());
        assert!(budget.read(&file).is_err());
    }

    #[test]
    fn attempts_resolve_verified_lazer_revisions_and_cached_aliases() {
        let home = tempfile::tempdir().unwrap();
        let profile = crate::Profile::open(home.path()).unwrap();
        let c = library::db(profile.database()).unwrap();
        crate::online_replays::schema(&c).unwrap();
        let mut primary = score("lazer");
        let alias = score("stable");
        let bytes = replay_bytes(&primary, 20_170_101);
        let file = home.path().join("cached.osr");
        fs::write(&file, &bytes).unwrap();
        primary.map_hash = "A".repeat(64);
        for play in [&primary, &alias] {
            c.execute(
                "INSERT INTO scores(id,data) VALUES(?1,?2)",
                params![play.id, serde_json::to_string(play).unwrap()],
            )
            .unwrap();
        }
        c.execute(
            "INSERT INTO score_links VALUES(?1,?2)",
            params![alias.id, primary.id],
        )
        .unwrap();
        c.execute(
            "INSERT INTO online_replay_exports VALUES(?1,?2)",
            params![alias.id, file.to_str().unwrap()],
        )
        .unwrap();
        assert!(
            profile
                .replay_attempts(Some(&alias.map_hash))
                .unwrap()
                .is_empty()
        );
        c.execute(
            "INSERT INTO verified_revisions VALUES(?1,?2)",
            params![primary.map_hash.to_lowercase(), alias.map_hash],
        )
        .unwrap();
        let plays = profile.replay_attempts(Some(&alias.map_hash)).unwrap();
        assert_eq!(plays.len(), 1);
        assert_eq!(plays[0].hash, alias.map_hash);
        assert_eq!(plays[0].id, primary.id);
        assert_eq!(profile.replay_bytes(&primary.id).unwrap(), Some(bytes));
    }

    #[test]
    fn page_checks_keep_using_the_last_replay_index_while_the_writer_is_busy() {
        let home = tempfile::tempdir().unwrap();
        let game = tempfile::tempdir().unwrap();
        let root = game.path();
        let realm = root.join("client.realm");
        fs::write(&realm, b"synthetic stamp").unwrap();
        let profile = crate::Profile::open(home.path()).unwrap();
        profile.add(crate::Installation::Lazer(root)).unwrap();
        let c = library::db(profile.database()).unwrap();
        table(&c).unwrap();
        let play = score("lazer");
        let install = crate::sources::key("lazer", root);
        let file = root.join("files/recording");
        fs::create_dir(root.join("files")).unwrap();
        fs::write(&file, replay_bytes(&play, 30_000_019)).unwrap();
        c.execute(
            "INSERT INTO scores VALUES(?1,?2,NULL)",
            params![play.id, serde_json::to_string(&play).unwrap()],
        )
        .unwrap();
        c.execute(
            "INSERT INTO replay_locations VALUES(?1,?2,?3)",
            params![play.id, install, file.to_string_lossy()],
        )
        .unwrap();
        c.execute(
            "INSERT INTO metadata VALUES(?1,?2)",
            params![
                format!("replay_stamp:{install}"),
                media_stamp(root).unwrap()
            ],
        )
        .unwrap();

        let sha = "a".repeat(64);
        c.execute(
            "UPDATE scores SET data=json_set(data,'$.mapHash',?1)",
            [&sha],
        )
        .unwrap();
        // Even an otherwise exact replay cannot be verified from its store SHA alone.
        assert!(profile.replay_bytes(&play.id).unwrap().is_none());
        c.execute(
            "INSERT INTO verified_revisions VALUES(?1,?2)",
            params![sha, play.map_hash],
        )
        .unwrap();
        let _writer = profile.writer().unwrap();
        c.execute_batch("BEGIN IMMEDIATE; DELETE FROM replay_locations;")
            .unwrap();
        let ids = [play.id];
        let attempts = profile
            .replay_attempts(Some(&play.map_hash.to_uppercase()))
            .unwrap();
        assert_eq!(attempts.len(), 1);
        assert_eq!(attempts[0].id, ids[0]);
        assert_eq!(attempts[0].hash, play.map_hash);
        assert_eq!(
            profile.replay_bytes(&ids[0]).unwrap().unwrap(),
            fs::read(&file).unwrap()
        );
        assert!(profile.replay_attempts(Some("not a hash")).is_err());
        assert!(
            profile
                .replay_attempts(Some("00000000000000000000000000000000"))
                .unwrap()
                .is_empty()
        );
        let page = profile.local_replays(&ids).unwrap();
        assert_eq!(
            serde_json::to_value(page).unwrap(),
            serde_json::json!({
                "available": ids, "warning": false
            })
        );
        fs::write(&realm, b"changed since last scan").unwrap();
        let stale = profile.local_replays(&ids).unwrap();
        assert!(stale.warning);
        assert_eq!(stale.available, ids);
        assert!(profile.local_replays(&vec![ids[0].clone(); 101]).is_err());
        fs::remove_file(file).unwrap();
        assert!(profile.replay_attempts(None).unwrap().is_empty());
        assert!(profile.replay_bytes(&ids[0]).unwrap().is_none());
        c.execute_batch("ROLLBACK;").unwrap();
    }

    #[test]
    fn redirected_data_directory_is_never_a_replay_source() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("stable");
        let other = dir.path().join("other");
        fs::create_dir(&root).unwrap();
        fs::create_dir_all(other.join("r")).unwrap();
        let play = score("stable");
        fs::write(
            other.join("r").join(stable_filename(&play).unwrap()),
            replay_bytes(&play, 20170101),
        )
        .unwrap();
        let c = library::db(&dir.path().join("library.sqlite")).unwrap();
        crate::sources::save(
            &c,
            vec![crate::sources::GameSource {
                kind: "stable".into(),
                root: root.to_str().unwrap().into(),
                songs: None,
            }],
        )
        .unwrap();
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let status=std::process::Command::new("powershell.exe").creation_flags(0x0800_0000)
                 .env("TEST_JUNCTION",root.join("Data")).env("TEST_TARGET",&other)
                 .args(["-NoProfile","-NonInteractive","-Command","New-Item -ItemType Junction -Path $env:TEST_JUNCTION -Target $env:TEST_TARGET -ErrorAction Stop | Out-Null"]).status().unwrap();
            assert!(status.success());
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(&other, root.join("Data")).unwrap();
        assert!(root.join("Data/r").is_dir());
        assert!(candidates(&c, &play).is_empty());
    }

    #[test]
    fn exports_both_clients_preserves_extensions_and_handles_merged_missing_copies() {
        let root = std::env::temp_dir().join(format!("sx-replay-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let stable = root.join("stable");
        let lazer = root.join("lazer");
        let output = root.join("exports");
        fs::create_dir_all(stable.join("Data/r")).unwrap();
        fs::create_dir_all(lazer.join("files/a")).unwrap();
        fs::create_dir_all(&output).unwrap();
        let path = root.join("library.sqlite");
        let a = score("stable");
        let b = score("lazer");
        let stable_bytes = replay_bytes(&a, 20_170_101);
        let lazer_bytes = replay_bytes(&b, 30_000_019);
        let stable_file = stable.join("Data/r").join(stable_filename(&a).unwrap());
        let lazer_file = lazer.join("files/a/fixture");
        fs::write(&stable_file, &stable_bytes).unwrap();
        fs::write(&lazer_file, &lazer_bytes).unwrap();
        {
            let c = library::db(&path).unwrap();
            table(&c).unwrap();
            for s in [&a, &b] {
                c.execute(
                    "INSERT INTO scores VALUES(?1,?2,NULL)",
                    params![s.id, serde_json::to_string(s).unwrap()],
                )
                .unwrap();
            }
            for (key, value) in [("stable_root", &stable), ("lazer_root", &lazer)] {
                c.execute(
                    "INSERT INTO metadata VALUES(?1,?2)",
                    params![key, value.to_string_lossy()],
                )
                .unwrap();
            }
            c.execute(
                "INSERT INTO replay_files VALUES(?1,?2)",
                params![b.id, lazer_file.to_string_lossy()],
            )
            .unwrap();
            c.execute("INSERT INTO score_links VALUES(?1,?2)", params![b.id, a.id])
                .unwrap();
        }
        let before = fs::read(&path).unwrap();
        assert!(availability_read_only(&path, &a.id).unwrap());
        let native = export_read_only(&path, &a.id, &output).unwrap();
        assert_eq!(fs::read(&native).unwrap(), stable_bytes);
        assert!(export_read_only(&path, &a.id, &lazer.join("files")).is_err());
        assert_eq!(
            fs::read(&path).unwrap(),
            before,
            "native replay actions do not mutate the saved library"
        );
        assert_eq!(
            availability(&path, &[a.id.clone(), b.id.clone()], None)
                .unwrap()
                .available
                .len(),
            2
        );
        let first = export(&path, &a.id, &output).unwrap();
        assert_eq!(fs::read(&first).unwrap(), stable_bytes);
        let second = export(&path, &a.id, &output).unwrap();
        assert_ne!(first, second);
        assert_eq!(fs::read(&first).unwrap(), stable_bytes);
        assert!(export(&path, &a.id, &stable.join("Data/r")).is_err());
        let other_stable = root.join("other-stable");
        fs::create_dir_all(other_stable.join("Data/r")).unwrap();
        let other_file = other_stable
            .join("Data/r")
            .join(stable_filename(&a).unwrap());
        fs::write(&other_file, &stable_bytes).unwrap();
        {
            let c = library::db(&path).unwrap();
            crate::sources::remember(&c, "stable", &other_stable, None).unwrap();
        }
        // Merged cards can still export from lazer after the stable copy disappears.
        fs::remove_file(&stable_file).unwrap();
        assert_eq!(
            fs::read(export(&path, &a.id, &output).unwrap()).unwrap(),
            stable_bytes,
            "another stable install remains usable"
        );
        fs::remove_file(other_file).unwrap();
        let fallback = export(&path, &a.id, &output).unwrap();
        assert_eq!(fs::read(fallback).unwrap(), lazer_bytes);
        assert_eq!(fs::read(&lazer_file).unwrap(), lazer_bytes);
        let other_lazer = root.join("other-lazer");
        fs::create_dir_all(other_lazer.join("files")).unwrap();
        let other_replay = other_lazer.join("files/copy");
        fs::write(&other_replay, &lazer_bytes).unwrap();
        {
            let c = library::db(&path).unwrap();
            crate::sources::remember(&c, "lazer", &other_lazer, None).unwrap();
            c.execute(
                "INSERT INTO replay_locations VALUES(?1,?2,?3)",
                params![
                    b.id,
                    crate::sources::key("lazer", &other_lazer),
                    other_replay.to_string_lossy()
                ],
            )
            .unwrap();
        }
        fs::remove_file(&lazer_file).unwrap();
        assert_eq!(
            fs::read(export(&path, &a.id, &output).unwrap()).unwrap(),
            lazer_bytes,
            "another lazer install remains usable"
        );
        fs::remove_file(other_replay).unwrap();

        // Cached downloads can be copied with no connection and no source writes.
        let api_cache = root.join("native-api.sqlite");
        {
            let c = library::db(&api_cache).unwrap();
            crate::online_replays::schema(&c).unwrap();
            c.execute(
                "INSERT INTO online_replay_exports VALUES(?1,?2)",
                params![a.id, native.to_string_lossy()],
            )
            .unwrap();
        }
        assert!(crate::online_replays::has_cached_replay(&path, &api_cache, &a.id).unwrap());
        let before = fs::read(&path).unwrap();
        let cached = crate::online_replays::copy_cached_replay(&path, &api_cache, &a.id, &output)
            .unwrap()
            .unwrap();
        assert_eq!(fs::read(cached).unwrap(), stable_bytes);
        assert_eq!(fs::read(&path).unwrap(), before);

        // Wrong-score files and references outside the source storage are rejected.
        let mut wrong = b.clone();
        wrong.map_hash = "ffffffffffffffffffffffffffffffff".into();
        fs::write(&lazer_file, replay_bytes(&wrong, 30_000_019)).unwrap();
        assert!(
            availability(&path, std::slice::from_ref(&a.id), None)
                .unwrap()
                .available
                .is_empty()
        );
        assert!(export(&path, &a.id, &output).is_err());
        assert!(within(&lazer.join("files"), &first).is_none());
        fs::remove_file(lazer_file).unwrap();
        assert!(
            availability(&path, std::slice::from_ref(&b.id), None)
                .unwrap()
                .available
                .is_empty()
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn stable_filetime_and_export_names_are_safe() {
        let mut s = score("stable");
        assert_eq!(
            stable_filename(&s).unwrap(),
            "0123456789abcdef0123456789abcdef-131277024000000000.osr"
        );
        s.player = "../illegal:player".into();
        let name = filename(&s);
        assert!(!name.contains('/'));
        assert!(!name.contains(':'));
        assert!(!name.contains('?'));
        s.map_hash = "../invalid".into();
        assert!(stable_filename(&s).is_none());
    }
}
