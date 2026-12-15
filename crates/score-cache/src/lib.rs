//! Read-only, closed-library projection for osu-score-explorer d4c00c2 (GPL-3.0).
//! Adapts library.rs and calculators.rs without imports, migration or replay access.

mod projection;
mod snapshot;

use osu_scores::{Calculator, Score};
use projection::Record;
use rusqlite::{Connection, ErrorCode, OptionalExtension, Row};
use std::{
    collections::HashMap,
    io,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

type Stop = Arc<AtomicBool>;
const MAX_ROWS: usize = 100_000;
const MAX_INPUT: usize = 128 * 1024 * 1024;

/// Failures safe to show without revealing source paths or private records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// Missing, unreadable, locked or non-regular input.
    #[error("Close Score Explorer and select a readable library.sqlite file directly.")]
    File,
    /// Sidecars, a conflicting lock or a change during the snapshot.
    #[error(
        "The library may be in use. Close Score Explorer normally and retry. Keep any sidecar files intact."
    )]
    Busy,
    /// Damaged file, unsupported schema or invalid score.
    #[error(
        "This is not a supported Score Explorer library. Select a complete library.sqlite or a known good backup."
    )]
    Invalid,
    /// Ambiguous or broken alias relationships.
    #[error("The library contains inconsistent score links. Try a known good backup.")]
    Links,
    /// Work or memory budget exceeded.
    #[error(
        "Choose a smaller library. Limits include 512 MiB per file, 100,000 stored scores, 64 KiB per record and 128 MiB of selected data."
    )]
    TooLarge,
    /// Caller requested cancellation before delivery.
    #[error("Import cancelled.")]
    Cancelled,
}

impl From<io::Error> for Error {
    fn from(_: io::Error) -> Self {
        Self::File
    }
}

impl From<rusqlite::Error> for Error {
    fn from(value: rusqlite::Error) -> Self {
        match value.sqlite_error_code() {
            Some(ErrorCode::TooBig | ErrorCode::OperationInterrupted | ErrorCode::OutOfMemory) => {
                Self::TooLarge
            }
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Self::Busy,
            _ => Self::Invalid,
        }
    }
}

fn check_cancel(stop: &Stop) -> Result<(), Error> {
    if stop.load(Ordering::Relaxed) {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}

/// Read a closed, checkpointed Score Explorer database. The caller supplies the selected file.
///
/// Limits are 512 MiB per file, 100,000 rows each for scores and links, 64 KiB per SQLite
/// record and 128 MiB of selected data. No partial reads.
///
/// # Errors
///
/// Returns an [`Error`] for an unavailable or changing file, unsupported records,
/// inconsistent score links or input exceeding the documented limits.
///
/// # Examples
///
/// ```no_run
/// use std::path::Path;
/// let scores = score_cache::read(Path::new("library.sqlite"))?;
/// assert!(scores.iter().all(|s| s.sources.contains(&s.source)));
/// # Ok::<(), score_cache::Error>(())
/// ```
pub fn read(path: &Path) -> Result<Vec<Score>, Error> {
    read_interruptible(path, Arc::default())
}

/// Like [`read`], polling a per-import cancellation flag during projection and SQL queries.
///
/// # Errors
///
/// Returns [`Error::Cancelled`] when requested, or the same errors as [`read`].
pub fn read_interruptible(path: &Path, cancelled: Arc<AtomicBool>) -> Result<Vec<Score>, Error> {
    check_cancel(&cancelled)?;
    let db = snapshot::snapshot(path, &cancelled)?;
    let result = project(&db, &cancelled);
    check_cancel(&cancelled)?;
    result
}

// Accept physical tables only. Views, virtual tables and generated columns may
// evaluate expressions even in an otherwise read-only SELECT.
fn has_table(db: &Connection, name: &str) -> Result<bool, Error> {
    let regular = db
        .query_row(
            "SELECT type='table' AND rootpage>0 FROM sqlite_schema WHERE name=?1 COLLATE NOCASE",
            [name],
            |r| r.get::<_, bool>(0),
        )
        .optional()?;
    if regular.is_none() {
        return Ok(false);
    }
    if regular != Some(true)
        || db.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_xinfo(?1) WHERE hidden<>0)",
            [name],
            |r| r.get::<_, bool>(0),
        )?
    {
        return Err(Error::Invalid);
    }
    Ok(true)
}

fn calculator(db: &Connection) -> Result<Calculator, Error> {
    if !has_table(db, "metadata")? {
        return Ok(Calculator::Rosu);
    }
    let mut query =
        db.prepare("SELECT data FROM metadata NOT INDEXED WHERE key='calculator' LIMIT 2")?;
    let mut rows = query.query([])?;
    let choice = rows.next()?.map(|r| r.get::<_, String>(0)).transpose()?;
    if rows.next()?.is_some() {
        return Err(Error::Invalid);
    }
    match choice.as_deref() {
        None | Some("rosu") => Ok(Calculator::Rosu),
        Some("lazer") => Ok(Calculator::Lazer),
        _ => Err(Error::Invalid),
    }
}

fn charge(row: &Row<'_>, remaining: &mut usize) -> Result<(), Error> {
    for i in 0..row.as_ref().column_count() {
        let bytes = row
            .get_ref(i)?
            .as_bytes_or_null()
            .map_err(|_| Error::Invalid)?
            .unwrap_or_default();
        *remaining = remaining.checked_sub(bytes.len()).ok_or(Error::TooLarge)?;
    }
    Ok(())
}

fn project(db: &Connection, stop: &Stop) -> Result<Vec<Score>, Error> {
    if !has_table(db, "scores")? {
        return Err(Error::Invalid);
    }
    let engine = calculator(db)?;
    let overlay = engine == Calculator::Lazer && has_table(db, "calculator_results")?;
    let mut query = db.prepare(if overlay {
        "SELECT s.id,s.data,r.input_key,r.data,m.data FROM scores AS s NOT INDEXED
        LEFT JOIN calculator_results AS r ON r.score_id=s.id AND r.engine=?1
        LEFT JOIN metadata AS m ON m.key='lazer-input:' || s.id"
    } else {
        "SELECT id,data FROM scores NOT INDEXED"
    })?;
    let mut rows = if overlay {
        query.query([projection::ENGINE])?
    } else {
        query.query([])?
    };
    let mut remaining = MAX_INPUT;
    let mut records = Vec::new();
    while let Some(row) = rows.next()? {
        check_cancel(stop)?;
        if records.len() == MAX_ROWS {
            return Err(Error::TooLarge);
        }
        charge(row, &mut remaining)?;
        let record = Record::decode(row, engine, overlay)?;
        records.push(record);
    }
    records.sort_unstable_by(|a, b| a.score.id.cmp(&b.score.id));
    if records.windows(2).any(|w| w[0].score.id == w[1].score.id) {
        return Err(Error::Invalid);
    }
    if has_table(db, "score_links")? {
        let mut q = db.prepare("SELECT alias_id,canonical_id FROM score_links NOT INDEXED")?;
        let mut links = q.query([])?;
        let mut aliases = HashMap::new();
        while let Some(row) = links.next()? {
            check_cancel(stop)?;
            if aliases.len() == MAX_ROWS {
                return Err(Error::TooLarge);
            }
            charge(row, &mut remaining)?;
            let lookup = |id: &str| {
                records
                    .binary_search_by(|r| r.score.id.as_str().cmp(id))
                    .map_err(|_| Error::Links)
            };
            let from = lookup(row.get_ref(0)?.as_str().map_err(|_| Error::Links)?)?;
            let to = lookup(row.get_ref(1)?.as_str().map_err(|_| Error::Links)?)?;
            if aliases.insert(from, to).is_some() {
                return Err(Error::Links);
            }
        }
        // Iterate in score ID order for deterministic metadata fallback.
        for i in 0..records.len() {
            if let Some(&j) = aliases.get(&i) {
                check_cancel(stop)?;
                if aliases.contains_key(&j) {
                    return Err(Error::Links);
                }
                let [alias, canonical] =
                    records.get_disjoint_mut([i, j]).map_err(|_| Error::Links)?;
                canonical.merge(alias)?;
            }
        }
    }
    Ok(records
        .into_iter()
        .map(|r| r.score)
        .filter(|s| !s.sources.is_empty())
        .collect())
}
