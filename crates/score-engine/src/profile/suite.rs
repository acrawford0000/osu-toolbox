//! A release store is published as one complete directory. Private history
//! stays recoverable and is only ever opened with a read-only SQLite handle.
use super::{Error, File, MARKER, OWNER, Path, PathBuf, Profile, fs};
use crate::{
    calculators, catalog,
    collections::sql,
    installations::{SharedFolders, named_lock},
};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::{
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};

const SUITE_OWNER: &[u8] = b"osu-toolbox/shared-history/v1\n";
const DIRECTORY: &str = "score-explorer-v1";
pub(super) const SCHEMA: i64 = 3;

/// One verified, populated host from the preceding release family.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HistoryChoice {
    /// Position in the native host allowlist. Never a path.
    pub source: usize,
    /// Play count after stable/lazer linking.
    pub plays: i64,
    /// Opaque token for rejecting a stale selection.
    pub token: String,
}

/// Whether a first launch can open saved scores or needs a one-time choice.
#[derive(Debug, Serialize)]
pub struct HistoryStatus {
    /// At least one score is available in the shared store.
    pub ready: bool,
    /// Empty after adoption, even if both original files still exist.
    pub choices: Vec<HistoryChoice>,
}

fn bootstrap(shared: &Path) -> Result<File, Error> {
    if !shared.is_absolute() {
        return Err(Error::Unmanaged);
    }
    fs::create_dir_all(shared)?;
    if !osu_media::pinned_directory(shared) {
        return Err(Error::Unmanaged);
    }
    let until = Instant::now() + Duration::from_secs(4);
    loop {
        match named_lock(shared, "bootstrap.lock") {
            Err(Error::Busy) if Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(30))
            }
            result => return result,
        }
    }
}

fn existing(home: &Path, owner: &[u8]) -> Result<Option<PathBuf>, Error> {
    let dir = home.join(DIRECTORY);
    if !dir.try_exists()? {
        if dir.symlink_metadata().is_ok() {
            return Err(Error::Unmanaged);
        }
        return Ok(None);
    }
    if !osu_media::pinned_directory(home)
        || !osu_media::pinned_directory(&dir)
        || osu_media::read_file(&dir.join(MARKER), owner.len()).map_err(|e| {
            match e.raw_os_error() {
                Some(32 | 33) if cfg!(windows) => Error::Locked,
                _ => Error::Unmanaged,
            }
        })? != owner
    {
        return Err(Error::Unmanaged);
    }
    let path = catalog::database_path(&dir, "library.sqlite")?;
    if !path.is_file() {
        return Err(Error::Unmanaged);
    }
    Ok(Some(path))
}

pub(super) fn validate(c: &Connection, expected: i64) -> Result<(), Error> {
    let v: i64 = c
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(sql)?;
    if v != expected {
        return Err(Error::Version);
    }
    Ok(())
}

// Version one is still fully readable. Only the suite writer migrates.
fn readable(db: &Connection) -> Result<(), Error> {
    match validate(db, SCHEMA) {
        Err(Error::Version) => match validate(db, 2) {
            Err(Error::Version) => validate(db, 1),
            result => result,
        },
        result => result,
    }
}
fn present(c: &Connection) -> Result<bool, Error> {
    c.query_row("SELECT EXISTS(SELECT 1 FROM scores)", [], |r| r.get(0))
        .map_err(sql)
}

fn totals(c: &Connection) -> Result<[i64; 4], Error> {
    c.query_row(
        "SELECT (SELECT count(*) FROM scores),
        (SELECT count(*) FROM score_links),
        (SELECT count(*) FROM calculator_results),
        (SELECT count(*) FROM scores s WHERE NOT EXISTS
            (SELECT 1 FROM score_links l WHERE l.alias_id=s.id))",
        [],
        |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?]),
    )
    .map_err(sql)
}

struct Source {
    choice: HistoryChoice,
    db: Connection,
    _lock: File,
}

fn candidates(homes: &[PathBuf]) -> Result<Vec<Source>, Error> {
    let mut sources = Vec::new();
    for (source, home) in homes.iter().enumerate() {
        let Some(path) = existing(home, OWNER)? else {
            continue;
        };
        let lock = osu_media::open_file(&home.join(DIRECTORY).join(MARKER))?;
        lock.try_lock().map_err(|_| Error::Locked)?;
        let db = Profile::reader_at(&path)?;
        db.execute_batch("BEGIN").map_err(sql)?;
        validate(&db, 0)?;
        if !present(&db)? {
            continue;
        }
        let counts = totals(&db)?;
        let epoch = crate::sources::checked_value(&db, "catalog_epoch")?.unwrap_or_default();
        let calculator = calculator_state(&db)?;
        let stamp = path.metadata()?.modified()?;
        let wal = path
            .with_file_name("library.sqlite-wal")
            .metadata()
            .ok()
            .filter(|m| m.len() > 0)
            .and_then(|m| m.modified().ok());
        let timestamp = crate::sources::checked_value(&db, "imported_at")?.unwrap_or_default();
        let token = format!(
            "{:x}",
            md5::compute(format!(
                "{source}:{epoch}:{timestamp}:{counts:?}:{calculator:?}:{stamp:?}:{wal:?}"
            ))
        );
        sources.push(Source {
            choice: HistoryChoice {
                source,
                plays: counts[3],
                token,
            },
            db,
            _lock: lock,
        });
    }
    Ok(sources)
}

fn calculator_state(db: &Connection) -> Result<[Option<String>; 2], Error> {
    Ok([
        crate::sources::checked_value(db, "calculator")?,
        crate::sources::checked_value(db, "lazer_calculation_hold")?,
    ])
}

fn verify_copy(dest: &Connection, expected: i64) -> Result<(), Error> {
    let invalid: bool = dest
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM score_links l
        LEFT JOIN scores a ON a.id=l.alias_id LEFT JOIN scores b ON b.id=l.canonical_id
        LEFT JOIN score_links chain ON chain.alias_id=l.canonical_id
        WHERE a.id IS NULL OR b.id IS NULL OR chain.alias_id IS NOT NULL)",
            [],
            |r| r.get(0),
        )
        .map_err(sql)?;
    if invalid {
        return Err(Error::Unmanaged);
    }
    let mut history = crate::library::project_library::<false>(dest)?;
    if history.scores.len() as i64 != expected {
        return Err(Error::Unmanaged);
    }
    Profile::project_revisions(dest, &mut history.scores)?;
    history.game_sources.clear();
    history.lazer_root = None;
    super::worker_json(&history, super::MAX_WORKER_BYTES)?;
    Ok(())
}

fn publish(shared: &Path, source: Option<&Connection>) -> Result<PathBuf, Error> {
    let staging = tempfile::Builder::new()
        .prefix(".history-")
        .tempdir_in(shared)?;
    let profile = Profile::open(staging.path())?;
    let path = profile.database().to_owned();
    drop(profile);
    {
        let mut dest = Connection::open(&path).map_err(sql)?;
        if let Some(origin) = source {
            let expected = totals(origin)?;
            {
                let copy = rusqlite::backup::Backup::new(origin, &mut dest).map_err(sql)?;
                copy.run_to_completion(512, Duration::from_millis(1), None)
                    .map_err(sql)?;
            }
            if totals(&dest)? != expected
                || calculator_state(&dest)? != calculator_state(origin)?
                || dest
                    .query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))
                    .map_err(sql)?
                    != "ok"
            {
                return Err(Error::Unmanaged);
            }
        }
        drop(dest);
        // Run current schema initialization only on the private staging copy.
        let dest = crate::library::db(&path)?;
        dest.execute(
            "INSERT OR IGNORE INTO metadata VALUES('catalog_epoch',lower(hex(randomblob(16))))",
            [],
        )
        .map_err(sql)?;
        if source.is_some() {
            verify_copy(&dest, totals(&dest)?[3])?;
        }
        dest.pragma_update(None, "user_version", SCHEMA)
            .map_err(sql)?;
        dest.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
            .map_err(sql)?;
        dest.close().map_err(|(_, e)| sql(e))?;
    }
    fs::write(staging.path().join(DIRECTORY).join(MARKER), SUITE_OWNER)?;
    let target = shared.join(DIRECTORY);
    if target.try_exists()? {
        return Err(Error::Busy);
    }
    fs::rename(staging.path().join(DIRECTORY), &target)?;
    catalog::database_path(&target, "library.sqlite")
}

pub(super) fn version(db: &Connection) -> Result<i64, Error> {
    db.query_row("PRAGMA data_version", [], |r| r.get(0))
        .map_err(sql)
}

impl Profile {
    // Passive consumers may inspect an existing suite history without
    // creating, adopting or acquiring a writer on it.
    pub(crate) fn suite_reader(shared: &Path) -> Result<Option<Connection>, Error> {
        existing(shared, SUITE_OWNER)?
            .map(|path| {
                let db = Self::reader_at(&path)?;
                readable(&db)?;
                Ok(db)
            })
            .transpose()
    }

    /// Look for earlier Toolbox histories without initializing an empty store.
    /// # Errors
    /// Rejects unknown formats, busy private profiles and linked files.
    pub fn history_status(shared: &Path, homes: &[PathBuf]) -> Result<HistoryStatus, Error> {
        let _gate = bootstrap(shared)?;
        if let Some(path) = existing(shared, SUITE_OWNER)? {
            let db = Self::reader_at(&path)?;
            readable(&db)?;
            return Ok(HistoryStatus {
                ready: present(&db)?,
                choices: vec![],
            });
        }
        Ok(HistoryStatus {
            ready: false,
            choices: candidates(homes)?.into_iter().map(|s| s.choice).collect(),
        })
    }

    /// Copy a confirmed, still-current source into a pristine shared store.
    /// # Errors
    /// Fails closed if a peer already adopted, the preview changed or verification failed.
    pub fn adopt(shared: &Path, homes: &[PathBuf], token: &str) -> Result<(), Error> {
        let _gate = bootstrap(shared)?;
        if existing(shared, SUITE_OWNER)?.is_some() {
            return Err(Error::Busy);
        }
        let sources = candidates(homes)?;
        let selected = sources
            .iter()
            .find(|s| s.choice.token == token)
            .ok_or(Error::Choice)?;
        publish(shared, Some(&selected.db))?;
        Ok(())
    }

    /// Open a shared score history without reserving a job for the life of this app.
    /// Pass only native data directories returned by the suite's identity resolver.
    /// # Errors
    /// Refuses unknown schema versions, unresolved prior history and unsafe paths.
    pub fn open_suite(shared: &Path, homes: &[PathBuf]) -> Result<Self, Error> {
        let _gate = bootstrap(shared)?;
        let path = match existing(shared, SUITE_OWNER)? {
            Some(path) => path,
            None if candidates(homes)?.is_empty() => publish(shared, None)?,
            None => return Err(Error::Choice),
        };
        let db = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )
        .map_err(sql)?;
        db.busy_timeout(Duration::from_secs(2)).map_err(sql)?;
        if matches!(validate(&db, SCHEMA), Err(Error::Version)) {
            readable(&db)?;
            let _job = named_lock(path.parent().ok_or(Error::Unmanaged)?, "jobs.lock")?;
            let _catalog = named_lock(shared, "beatmaps-v1.lock")?;
            let tx =
                rusqlite::Transaction::new_unchecked(&db, rusqlite::TransactionBehavior::Immediate)
                    .map_err(sql)?;
            readable(&tx)?;
            crate::maps::schema(&tx)?;
            tx.pragma_update(None, "user_version", 2).map_err(sql)?;
            tx.commit().map_err(sql)?;
            catalog::overlay::migrate(shared, &path)?;
            db.pragma_update(None, "user_version", SCHEMA)
                .map_err(sql)?;
        }
        validate(&db, SCHEMA)?;

        let mut profile = Self::session(path, db, None)?;
        profile.calculations = Arc::new(calculators::Controller::with_catalog(shared.to_owned()));
        profile.shared_folders = Some(SharedFolders {
            home: shared.to_owned(),
            applied: Default::default(),
        });
        // Never infer an interrupted import from a live peer's checkpoint.
        match profile.writer() {
            Ok(_job) => {
                profile.sync_folders_locked()?;
                profile.scans.restore(&profile.music_reader()?)?;
                profile.downloads.restore(profile.database());
            }
            Err(Error::Busy) => {}
            Err(e) => return Err(e),
        }
        Ok(profile)
    }

    pub(super) fn acquire_job(&self) -> Result<Option<Arc<File>>, Error> {
        if self.private_lock.is_some() {
            return Ok(None);
        }
        let mut cached = self.calculations.lease.lock().map_err(|_| Error::Busy)?;
        if let Some(lease) = cached.upgrade() {
            return Ok(Some(lease));
        }
        let dir = self.path.parent().ok_or(Error::Unmanaged)?;
        let file = Arc::new(named_lock(dir, "jobs.lock")?);
        let db = self.anchor.lock().map_err(|_| Error::Busy)?;
        validate(&db, SCHEMA)?;
        *cached = Arc::downgrade(&file);
        Ok(Some(file))
    }

    pub(crate) fn revision(&self) -> Result<i64, Error> {
        let db = self.anchor.lock().map_err(|_| Error::Busy)?;
        version(&db)
    }

    // data_version is meaningful only on the same long-lived observer connection.
    // Coalesce hundreds of calculator commits into one reload at the end of a job.
    pub(super) fn observe_changes(&self) -> Result<(bool, bool), Error> {
        if self.private_lock.is_some() || self.calculating() {
            return Ok((false, false));
        }
        let Ok(_local) = self.writer.try_lock() else {
            return Ok((false, false));
        };
        let _lease = match self.acquire_job() {
            Ok(lease) => lease,
            Err(Error::Busy) => return Ok((false, true)),
            Err(e) => return Err(e),
        };
        // A reader can join after the last checkpoint and see no further commits
        // before its peer terminates. Reconcile the checkpoint even in that case.
        self.scans
            .restore(&*self.anchor.lock().map_err(|_| Error::Busy)?)?;
        let changed = self.revision()? != self.observed.load(Ordering::Acquire);
        if changed {
            self.calculations.discard_published_updates();
        }
        Ok((changed, false))
    }
}
