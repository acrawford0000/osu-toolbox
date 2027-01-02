//! Detached, versioned copies for Mapping tools. No game paths cross this API.
use crate::catalog;
use osu_replay::mapping::{Shift, shift};
use rusqlite::{Connection, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const FILE: &str = "mapping-copies-v1.sqlite";
const EXAMPLE: &[u8] = include_bytes!("glass-harbor.osu");
const LIMIT: usize = 8 << 20;

/// A closed, path-free operation. Only import accepts beatmap text.
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
pub enum Request {
    /// All saved copies, newest activity first.
    List,
    /// Check a selected file without saving it.
    Validate {
        /// Base name only.
        name: String,
        /// Original UTF-8, preserving BOM and line endings.
        text: String,
    },
    /// Create a fresh copy even for a previously seen name.
    Open {
        /// Base name only.
        name: String,
        /// Original UTF-8.
        text: String,
    },
    /// Seed two synthetic revisions for guided review.
    Example,
    /// Inspect a verified version, defaulting to the current head.
    Read {
        /// Copy identity.
        id: u32,
        /// Optional historical version.
        version: Option<u32>,
    },
    /// Compute a non-writing preview.
    Preview {
        /// Copy identity.
        id: u32,
        /// Expected head.
        expected: u32,
        /// Signed shift in milliseconds.
        offset: i32,
    },
    /// Reproduce and verify the preview before committing.
    Apply {
        /// Copy identity.
        id: u32,
        /// Expected head.
        expected: u32,
        /// Approved shift.
        offset: i32,
        /// Fingerprint from the preview.
        token: String,
    },
    /// Permanently remove one private copy and its versions after confirmation.
    Remove {
        /// Copy identity, never reused.
        id: u32,
        /// Version displayed in the confirmation.
        expected: u32,
    },
    /// Append an earlier backup as a new revision.
    Restore {
        /// Copy identity.
        id: u32,
        /// Expected head.
        expected: u32,
        /// Backup to restore.
        version: u32,
    },
}

/// Safe display errors only. SQL and system diagnostics stay behind the adapter.
#[derive(Debug, thiserror::Error)]
pub enum Failure {
    /// A stale revision or different preview.
    #[error("The copy or preview changed. Reopen the copy and preview again.")]
    Stale,
    /// Unverified history.
    #[error("Backup verification failed. The copy was not changed.")]
    Damaged,
    /// Storage failure.
    #[error("Could not access Mapping tools storage. Check free space and retry.")]
    Storage,
    /// Invalid selection.
    #[error("Choose a UTF-8 .osu file up to 8 MiB with a valid file name.")]
    File,
    /// Resource bounds.
    #[error(
        "The working copy limit was reached (100 versions, 64 MiB per copy, 256 MiB total or 256 copies). No history was removed."
    )]
    Full,
    /// Input validation or cancellation.
    #[error(transparent)]
    Input(#[from] osu_replay::mapping::Failure),
}

impl From<rusqlite::Error> for Failure {
    fn from(_: rusqlite::Error) -> Self {
        Self::Storage
    }
}

/// Copy identity is independent of the selected file name.
#[derive(Debug, Serialize)]
pub struct CopyInfo {
    /// Local identifier.
    pub id: u32,
    /// Original base name.
    pub name: String,
    /// Difficulty display label.
    pub title: String,
    /// Current version.
    pub version: u32,
}

/// One entry in the backup picker.
#[derive(Debug, Serialize)]
pub struct Version {
    /// Immutable version number.
    pub version: u32,
    /// Unix milliseconds.
    pub created: i64,
    /// Change that created this version.
    pub label: String,
}

/// Display-only title from the verified chart. Copy labels stay version-bound.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SongLabel {
    title: String,
    title_reading: Option<String>,
    title_romanized: Option<String>,
    difficulty: String,
}

fn song_label(copy: &CopyInfo, bytes: &[u8]) -> Option<Box<SongLabel>> {
    if copy.title.is_ascii() {
        return None;
    }
    let meta = osu_media::parse(bytes).ok()?;
    if meta.title.is_empty()
        || meta.title.len() > 384
        || meta.difficulty.len() > 256
        || meta
            .title
            .chars()
            .chain(meta.difficulty.chars())
            .any(char::is_control)
    {
        return None;
    }
    let label = if meta.difficulty.is_empty() {
        meta.title.clone()
    } else {
        format!("{} [{}]", meta.title, meta.difficulty)
    };
    if copy.title != label {
        return None;
    }
    Some(Box::new(SongLabel {
        title_reading: crate::readings::reading(&meta.title),
        title_romanized: meta
            .title_romanized
            .filter(|s| s.len() <= 512 && !s.chars().any(char::is_control)),
        title: meta.title,
        difficulty: meta.difficulty,
    }))
}

/// Bounded IPC results. File content remains native.
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum Response {
    /// Available working copies.
    Copies(Vec<CopyInfo>),
    /// Verified view of a version.
    Snapshot {
        /// Optional display metadata for this verified version only.
        #[serde(skip_serializing_if = "Option::is_none")]
        song: Option<Box<SongLabel>>,
        /// Current identity and head.
        copy: CopyInfo,
        /// Version under inspection.
        shown: u32,
        /// Source-order times in milliseconds.
        times: Vec<f64>,
        /// Source-order ends in milliseconds.
        ends: Vec<f64>,
        /// Native object names in source order.
        kinds: Vec<&'static str>,
        /// Newest first.
        history: Vec<Version>,
    },
    /// Candidate result without file bytes.
    Preview {
        /// Signed shift.
        offset: i32,
        /// Proposed milliseconds by source index.
        times: Vec<f64>,
        /// Source-order ends in milliseconds.
        ends: Vec<f64>,
        /// Identifies this exact proposal.
        token: String,
    },
    /// No changes.
    Valid,
}

fn valid_name(name: &str) -> bool {
    name.len() <= 255
        && name.len() > 4
        && name.to_ascii_lowercase().ends_with(".osu")
        && !name.contains(['/', '\\', ':'])
        && !name.contains(char::is_control)
}

fn title(bytes: &[u8], name: &str) -> Result<String, Failure> {
    if !valid_name(name) || bytes.len() > LIMIT {
        return Err(Failure::File);
    }
    let meta = osu_media::parse(bytes).map_err(|_| Failure::File)?;
    let label = match (meta.title.is_empty(), meta.difficulty.is_empty()) {
        (false, false) => format!("{} [{}]", meta.title, meta.difficulty),
        (false, true) => meta.title,
        _ => name.to_owned(),
    };
    Ok(label
        .chars()
        .filter(|c| !c.is_control())
        .take(256)
        .collect())
}

fn open(home: &Path) -> Result<Connection, Failure> {
    if !home.is_absolute() {
        return Err(Failure::Storage);
    }
    std::fs::create_dir_all(home).map_err(|_| Failure::Storage)?;
    let db = catalog::connect_file(home, FILE).map_err(|_| Failure::Storage)?;
    db.set_limit(rusqlite::limits::Limit::SQLITE_LIMIT_LENGTH, 9 << 20)?;
    db.execute_batch("PRAGMA synchronous=FULL;
        CREATE TABLE IF NOT EXISTS copies(
            id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, title TEXT NOT NULL, version INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS versions(
            id INTEGER NOT NULL, version INTEGER NOT NULL, created INTEGER NOT NULL,
            label TEXT NOT NULL, content BLOB NOT NULL, content_hash BLOB NOT NULL, digest BLOB NOT NULL,
            PRIMARY KEY(id,version)) WITHOUT ROWID;")?;
    Ok(db)
}

fn info(row: &rusqlite::Row<'_>) -> rusqlite::Result<CopyInfo> {
    Ok(CopyInfo {
        id: row.get(0)?,
        name: row.get(1)?,
        title: row.get(2)?,
        version: row.get(3)?,
    })
}

fn head(db: &Connection, id: u32, expected: Option<u32>) -> Result<CopyInfo, Failure> {
    let copy = db
        .query_row(
            "SELECT id,name,title,version FROM copies WHERE id=?1
         AND length(CAST(name AS BLOB))<=255 AND length(CAST(title AS BLOB))<=1024",
            [id],
            info,
        )
        .map_err(|err| match err {
            rusqlite::Error::QueryReturnedNoRows => Failure::Stale,
            _ => Failure::Storage,
        })?;
    if !valid_name(&copy.name) || !(1..=100).contains(&copy.version) {
        return Err(Failure::Damaged);
    }
    if expected.is_some_and(|v| v != copy.version) {
        return Err(Failure::Stale);
    }
    Ok(copy)
}

fn digest(copy: &CopyInfo, v: &Version, data: &[u8]) -> [u8; 32] {
    Sha256::new()
        .chain_update(copy.id.to_le_bytes())
        .chain_update(v.version.to_le_bytes())
        .chain_update(v.created.to_le_bytes())
        .chain_update(&copy.name)
        .chain_update([0])
        .chain_update(&copy.title)
        .chain_update([0])
        .chain_update(&v.label)
        .chain_update([0])
        .chain_update(data)
        .finalize()
        .into()
}

fn version(row: &rusqlite::Row<'_>) -> rusqlite::Result<Version> {
    Ok(Version {
        version: row.get(0)?,
        created: row.get(1)?,
        label: row.get(2)?,
    })
}

fn read(db: &Connection, copy: &CopyInfo, n: u32) -> Result<Vec<u8>, Failure> {
    if n == 0 || n > copy.version {
        return Err(Failure::Stale);
    }
    let (v, bytes, hash): (Version, Vec<u8>, Vec<u8>) = db
        .query_row(
            "SELECT version,created,label,content,digest FROM versions WHERE id=?1 AND version=?2
        AND length(content)<=8388608 AND length(digest)=32 AND length(CAST(label AS BLOB))<=80",
            params![copy.id, n],
            |r| Ok((version(r)?, r.get(3)?, r.get(4)?)),
        )
        .map_err(|err| match err {
            rusqlite::Error::QueryReturnedNoRows => Failure::Damaged,
            _ => Failure::Storage,
        })?;
    if digest(copy, &v, &Sha256::digest(&bytes)) != hash.as_slice() {
        return Err(Failure::Damaged);
    }
    Ok(bytes)
}

fn snapshot(db: &Connection, copy: CopyInfo, shown: u32, edit: Shift) -> Result<Response, Failure> {
    let mut query = db.prepare(
        "SELECT version,created,label,content_hash,digest FROM versions
         WHERE id=?1 AND length(CAST(label AS BLOB))<=80 AND length(content_hash)=32
         AND length(digest)=32 ORDER BY version DESC LIMIT 101",
    )?;
    let mut rows = query.query([copy.id])?;
    let mut history = Vec::new();
    while let Some(row) = rows.next()? {
        let mut v = version(row)?;
        let hash: [u8; 32] = row.get(3)?;
        let expected: [u8; 32] = row.get(4)?;
        if digest(&copy, &v, &hash) != expected {
            if v.version == shown {
                return Err(Failure::Damaged);
            }
            v.label = "Damaged backup".to_owned();
            v.created = 0;
        }
        history.push(v);
    }
    if history.len() != copy.version as usize
        || history
            .iter()
            .rev()
            .enumerate()
            .any(|(i, v)| v.version as usize != i + 1)
    {
        return Err(Failure::Damaged);
    }
    Ok(Response::Snapshot {
        song: song_label(&copy, &edit.bytes),
        copy,
        shown,
        times: edit.times,
        ends: edit.ends,
        kinds: edit.kinds,
        history,
    })
}

// The old head is an immutable, verified backup. No revision is ever overwritten.
fn append(db: &Connection, copy: &mut CopyInfo, label: String, data: &[u8]) -> Result<(), Failure> {
    let (used, total): (i64, i64) = db.query_row(
        "SELECT coalesce(sum(length(content)) FILTER (WHERE id=?1),0),
         coalesce(sum(length(content)),0) FROM versions",
        [copy.id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if copy.version >= 100
        || used.saturating_add(data.len() as i64) > 64 << 20
        || total.saturating_add(data.len() as i64) > 256 << 20
    {
        return Err(Failure::Full);
    }
    let v = Version {
        version: copy.version + 1,
        created: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Failure::Storage)?
            .as_millis()
            .try_into()
            .map_err(|_| Failure::Storage)?,
        label,
    };
    db.execute(
        "INSERT INTO versions VALUES(?1,?2,?3,?4,?5,?6,?7)",
        params![
            copy.id,
            v.version,
            v.created,
            v.label,
            data,
            Sha256::digest(data).as_slice(),
            digest(copy, &v, &Sha256::digest(data))
        ],
    )?;
    if db.execute(
        "UPDATE copies SET version=?1 WHERE id=?2 AND version=?3",
        params![v.version, copy.id, copy.version],
    )? != 1
    {
        return Err(Failure::Stale);
    }
    copy.version = v.version;
    if read(db, copy, v.version)? != data {
        return Err(Failure::Damaged);
    }
    Ok(())
}

fn proposal(
    copy: &CopyInfo,
    bytes: &[u8],
    offset: i32,
    stop: &impl Fn() -> bool,
) -> Result<(Shift, String), Failure> {
    if offset == 0 {
        return Err(Failure::Stale);
    }
    let edit = shift(bytes, offset, stop)?;
    let token = Sha256::new()
        .chain_update(copy.id.to_le_bytes())
        .chain_update(copy.version.to_le_bytes())
        .chain_update(offset.to_le_bytes())
        .chain_update(Sha256::digest(bytes))
        .chain_update(&edit.bytes)
        .finalize();
    Ok((edit, format!("{token:x}")))
}

fn create(
    db: &Connection,
    name: String,
    bytes: &[u8],
    example: bool,
    stop: &impl Fn() -> bool,
) -> Result<Response, Failure> {
    let label = title(bytes, &name)?;
    let current = shift(bytes, 0, stop)?;
    if db.query_row("SELECT count(*) FROM copies", [], |r| r.get::<_, u32>(0))? >= 256 {
        return Err(Failure::Full);
    }
    db.execute(
        "INSERT INTO copies(name,title,version) VALUES(?1,?2,0)",
        params![name, label],
    )?;
    let id = u32::try_from(db.last_insert_rowid()).map_err(|_| Failure::Full)?;
    let mut copy = CopyInfo {
        id,
        name,
        title: label,
        version: 0,
    };
    if example {
        let first = shift(bytes, 4, stop)?;
        append(db, &mut copy, "Imported".into(), &first.bytes)?;
        append(db, &mut copy, "Shift −4 ms".into(), bytes)?;
    } else {
        append(db, &mut copy, "Imported".into(), bytes)?;
    }
    let shown = copy.version;
    snapshot(db, copy, shown, current)
}

/// Manage verified Toolbox copies without accessing installed libraries.
/// The native host supplies a private, trusted Toolbox data directory.
///
/// ```
/// # fn main() -> Result<(),Box<dyn std::error::Error>> {
/// let dir=tempfile::tempdir()?;
/// score_engine::mapping::execute(dir.path(),score_engine::mapping::Request::Example,||false)?;
/// # Ok(()) }
/// ```
///
/// # Errors
/// Rejects unverified data, stale proposals, cancellation and storage failures.
pub fn execute(
    home: &Path,
    request: Request,
    stop: impl Fn() -> bool,
) -> Result<Response, Failure> {
    if let Request::Validate { name, text } = &request {
        title(text.as_bytes(), name)?;
        shift(text.as_bytes(), 0, stop)?;
        return Ok(Response::Valid);
    }
    let mut db = open(home)?;
    let behavior = match request {
        Request::List | Request::Read { .. } | Request::Preview { .. } => {
            TransactionBehavior::Deferred
        }
        _ => TransactionBehavior::Immediate,
    };
    let tx = db.transaction_with_behavior(behavior)?;
    let result = match request {
        Request::List => {
            let list=tx.prepare("SELECT c.id,c.name,c.title,c.version FROM copies c LEFT JOIN versions v ON c.id=v.id AND c.version=v.version
                    WHERE length(CAST(c.name AS BLOB))<=255 AND length(CAST(c.title AS BLOB))<=1024
                    ORDER BY v.created DESC,c.id DESC LIMIT 256")?.query_map([],info)?.collect::<rusqlite::Result<Vec<_>>>()?;
            if list.iter().any(|c| !valid_name(&c.name)) {
                return Err(Failure::Damaged);
            }
            Response::Copies(list)
        }
        Request::Read { id, version } => {
            let copy = head(&tx, id, None)?;
            let shown = version.unwrap_or(copy.version);
            let file = read(&tx, &copy, shown)?;
            snapshot(&tx, copy, shown, shift(&file, 0, &stop)?)?
        }
        Request::Remove { id, expected } => {
            head(&tx, id, Some(expected))?;
            tx.execute("DELETE FROM versions WHERE id=?1", [id])?;
            if tx.execute(
                "DELETE FROM copies WHERE id=?1 AND version=?2",
                params![id, expected],
            )? != 1
            {
                return Err(Failure::Stale);
            }
            Response::Valid
        }
        Request::Open { name, text } => create(&tx, name, text.as_bytes(), false, &stop)?,
        Request::Example => create(&tx, "Glass Harbor [Hard].osu".into(), EXAMPLE, true, &stop)?,
        Request::Preview {
            id,
            expected,
            offset,
        } => {
            let copy = head(&tx, id, Some(expected))?;
            let file = read(&tx, &copy, expected)?;
            let (edit, token) = proposal(&copy, &file, offset, &stop)?;
            Response::Preview {
                offset,
                times: edit.times,
                ends: edit.ends,
                token,
            }
        }
        Request::Apply {
            id,
            expected,
            offset,
            token,
        } => {
            let mut copy = head(&tx, id, Some(expected))?;
            let file = read(&tx, &copy, expected)?;
            let (edit, check) = proposal(&copy, &file, offset, &stop)?;
            if token != check {
                return Err(Failure::Stale);
            }
            let label = format!("Shift {offset:+} ms").replace('-', "−");
            append(&tx, &mut copy, label, &edit.bytes)?;
            snapshot(&tx, copy, expected + 1, edit)?
        }
        Request::Restore {
            id,
            expected,
            version,
        } => {
            let mut copy = head(&tx, id, Some(expected))?;
            if version >= expected {
                return Err(Failure::Stale);
            }
            read(&tx, &copy, expected)?;
            let file = read(&tx, &copy, version)?;
            let edit = shift(&file, 0, &stop)?;
            append(&tx, &mut copy, format!("Restored v{version}"), &file)?;
            snapshot(&tx, copy, expected + 1, edit)?
        }
        Request::Validate { .. } => return Err(Failure::File),
    };
    if stop() {
        return Err(osu_replay::mapping::Failure::Cancelled.into());
    }
    tx.commit()?;
    Ok(result)
}
