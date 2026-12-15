//! Single-writer, host-owned Score Explorer storage and job coordination.
use crate::{calculators, downloads, library, online_replays, replay_actions, scan, sources};
use serde::Serialize;
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};

/// A failure before a job starts, or a failure affecting the entire profile.
/// Folder-specific failures are returned in the scan report instead.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The target is unowned, linked or otherwise unsafe to open.
    #[error(
        "Choose a private Toolbox data directory. This profile is not owned by Toolbox or contains linked files."
    )]
    Unmanaged,
    /// File access or storage failed.
    #[error("Profile I/O failed: {0}")]
    Storage(#[from] io::Error),
    /// Another host holds the profile lock.
    #[error("Close the other Score Explorer host before opening this profile.")]
    Locked,
    /// A conflicting job is still active.
    #[error("Wait for the active import, download or settings change to finish.")]
    Busy,
    /// Local diagnostic for the trusted native caller. Redact before IPC or logging.
    #[error("{0}")]
    Operation(String),
}
impl From<String> for Error {
    fn from(detail: String) -> Self {
        Self::Operation(detail)
    }
}

/// Choose a new import or resume the last interrupted batch.
#[derive(Clone, Copy)]
pub enum Scan {
    /// Reuse cached data when the inputs are unchanged.
    Incremental,
    /// Recheck all configured installations.
    Force,
    /// Continue the saved source list, preserving the original force flag.
    Resume,
}

/// A single source selected in the native host.
#[derive(Clone, Copy)]
pub enum Installation<'a> {
    /// Stable root with an optional custom Songs directory.
    Stable(&'a Path, Option<&'a Path>),
    /// Lazer root containing client.realm and its content store.
    Lazer(&'a Path),
}
impl Installation<'_> {
    fn source(self) -> Result<sources::GameSource, Error> {
        let (kind, root, songs, file) = match self {
            Self::Stable(root, songs) => ("stable", root, songs, "scores.db"),
            Self::Lazer(root) => ("lazer", root, None, "client.realm"),
        };
        let directory = |p: &Path| {
            if !p.is_absolute() || osu_media::directory(p).is_none() {
                return Err(Error::Operation(
                    "Choose an existing, absolute, unlinked installation or Songs folder.".into(),
                ));
            }
            p.to_str()
                .map(str::to_owned)
                .ok_or_else(|| Error::Operation("Folder names must be UTF-8.".into()))
        };
        let source = sources::GameSource {
            kind: kind.into(),
            root: directory(root)?,
            songs: songs.map(directory).transpose()?,
        };
        if osu_media::safe_file(root, Path::new(file)).is_none() {
            return Err(Error::Operation(format!(
                "Choose a {kind} installation with a regular, unlinked {file}."
            )));
        }
        Ok(source)
    }
}

/// Pause, continue or cancel an active job.
#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Control {
    /// Suspend at the next safe boundary.
    Pause,
    /// Continue processing.
    Resume,
    /// Stop at the next safe boundary, retaining prior commits.
    Cancel,
}

/// Aggregate of a coordinated scan. Skipped folders do not require a full score projection.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// Number of successfully processed folders, including unchanged ones.
    pub completed: usize,
    /// Per-folder diagnostics for the native caller.
    pub errors: Vec<String>,
    /// True if the operation stopped early on request.
    pub cancelled: bool,
    /// All completed folders skipped decoding because their stamps matched.
    pub skipped: bool,
    /// Previously unseen source records, before cross-source linking.
    pub new_scores: usize,
    /// Results computed during the scan.
    pub calculated: usize,
    /// Cached results used during decoding.
    pub reused: usize,
    /// Records unchanged in decoded folders.
    pub unchanged: usize,
    /// End-to-end scan time excluding background calculator work.
    pub elapsed_ms: u128,
}

const OWNER: &[u8] = b"osu-toolbox/score-explorer/v1\n";
const MARKER: &str = ".toolbox-profile";

fn acquire(home: &Path) -> Result<(PathBuf, File), Error> {
    fs::create_dir_all(home)?;
    let root = osu_media::directory(home)
        .ok_or(Error::Unmanaged)?
        .join("score-explorer-v1");
    let marker = root.join(MARKER);
    let created = match fs::create_dir(&root) {
        Ok(()) => true,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => false,
        Err(e) => return Err(e.into()),
    };
    if osu_media::directory(&root).is_none() {
        return Err(Error::Unmanaged);
    }
    let mut lock = if created {
        File::options()
            .create_new(true)
            .read(true)
            .write(true)
            .open(&marker)?
    } else {
        let check = osu_media::open_file(&marker).map_err(|e| {
            // Another host may already have write access to the ownership marker.
            #[cfg(windows)]
            if e.raw_os_error() == Some(32) {
                return Error::Locked;
            }
            let _ = e;
            Error::Unmanaged
        })?;
        drop(check);
        File::options().read(true).write(true).open(&marker)?
    };
    lock.try_lock().map_err(|e| match e {
        fs::TryLockError::WouldBlock => Error::Locked,
        fs::TryLockError::Error(e) => Error::Storage(e),
    })?;
    if created {
        lock.write_all(OWNER)?;
        lock.sync_all()?;
    } else {
        use io::Read;
        let mut bytes = [0; OWNER.len()];
        if lock.metadata()?.len() != OWNER.len() as u64
            || lock.read_exact(&mut bytes).is_err()
            || bytes != OWNER
        {
            return Err(Error::Unmanaged);
        }
    }
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let name = format!("library.sqlite{suffix}");
        match root.join(&name).symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
            Ok(_) if osu_media::safe_file(&root, Path::new(&name)).is_none() => {
                return Err(Error::Unmanaged);
            }
            _ => (),
        }
    }
    Ok((root.join("library.sqlite"), lock))
}

/// A trusted native session. Share one instance per data home across blocking workers.
/// Opening a profile never starts network requests or scans a game folder.
///
/// ```
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let sandbox = tempfile::tempdir()?;
/// let profile = score_engine::Profile::open(sandbox.path())?;
/// assert!(profile.database().is_file());
/// assert!(profile.sources()?.is_empty());
/// # Ok(()) }
/// ```
pub struct Profile {
    pub(super) path: PathBuf,
    scans: scan::Controller,
    pub(super) calculations: Arc<calculators::Controller>,
    pub(super) downloads: Arc<downloads::Controller>,
    pub(super) online: online_replays::Service,
    pub(super) exports: replay_actions::ReplayActions,
    writer: Mutex<()>,
    // Keep a writable connection open until *after* all background work and
    // read-only projections finish. The last SQLite close must be able to
    // checkpoint WAL and remove its own sidecars before releasing our lock.
    anchor: Mutex<rusqlite::Connection>,
    _lock: File,
}

impl Profile {
    /// Create or reopen Toolbox's dedicated subdirectory in a host-selected private data home.
    /// Never pass a path supplied by web content.
    ///
    /// # Errors
    /// Rejects unclaimed profiles, linked database files, concurrent hosts and storage failures.
    pub fn open(home: &Path) -> Result<Self, Error> {
        let (path, lock) = acquire(home)?;
        let db = library::db(&path)?;
        db.execute(
            "INSERT OR IGNORE INTO metadata VALUES('calculator','lazer')",
            [],
        )
        .map_err(|e| Error::Operation(e.to_string()))?;
        let scans = scan::Controller::default();
        scans.restore(&db)?;
        let downloads = Arc::new(downloads::Controller::default());
        downloads.restore(&path);
        Ok(Self {
            path,
            scans,
            downloads,
            calculations: Arc::default(),
            online: Default::default(),
            exports: Default::default(),
            writer: Mutex::new(()),
            anchor: Mutex::new(db),
            _lock: lock,
        })
    }

    pub(super) fn writer(&self) -> Result<MutexGuard<'_, ()>, Error> {
        self.writer.try_lock().map_err(|_| Error::Busy)
    }

    /// Database for local inspection with the existing closed-library reader after dropping this profile.
    pub fn database(&self) -> &Path {
        &self.path
    }

    /// Count visible plays without materializing a score snapshot.
    ///
    /// # Errors
    /// Fails if the profile is unreadable.
    pub fn play_count(&self) -> Result<i64, Error> {
        let c = self.anchor.lock().map_err(|_| Error::Busy)?;
        c.query_row("SELECT count(*) FROM scores s WHERE NOT EXISTS (SELECT 1 FROM score_links l WHERE l.alias_id=s.id)",[],|r|r.get(0)).map_err(|e|Error::Operation(e.to_string()))
    }

    /// Return configured sources, including currently offline drives.
    ///
    /// # Errors
    /// Returns an error if the profile cannot be read.
    pub fn sources(&self) -> Result<Vec<sources::GameSource>, Error> {
        Ok(sources::list(&library::db(&self.path)?)?)
    }

    /// Add one installation or update the Songs directory of an existing installation.
    ///
    /// # Errors
    /// Rejects unreadable sources and competing writes.
    pub fn add(&self, installation: Installation<'_>) -> Result<(), Error> {
        let _job = self.writer()?;
        let source = installation.source()?;
        let db = library::db(&self.path)?;
        let mut list = sources::list(&db)?;
        let key = |s: &sources::GameSource| sources::key(&s.kind, Path::new(&s.root));
        if let Some(old) = list.iter_mut().find(|s| key(s) == key(&source)) {
            *old = source;
        } else {
            list.push(source);
        }
        sources::save_edits(&db, list)?;
        Ok(())
    }

    /// Remove a folder from future scans, preserving imported history.
    ///
    /// # Errors
    /// Rejects invalid zero-based indices or competing writes.
    pub fn remove(&self, index: usize) -> Result<(), Error> {
        let _job = self.writer()?;
        let db = library::db(&self.path)?;
        let mut list = sources::list(&db)?;
        if index >= list.len() {
            return Err(Error::Operation("Unknown installation".into()));
        }
        list.remove(index);
        sources::save_edits(&db, list)?;
        Ok(())
    }

    /// Scan on a blocking worker. One media index is shared across all folders.
    ///
    /// # Errors
    /// Returns job-level failures. Check the report for cancellation and per-folder errors.
    pub fn scan(&self, mode: Scan) -> Result<Report, Error> {
        let _job = self.writer()?;
        let requested = if matches!(mode, Scan::Resume) {
            None
        } else {
            Some(self.sources()?)
        };
        self.calculations.stop_and_wait();
        let outcome = self
            .scans
            .run_summary(&self.path, requested, matches!(mode, Scan::Force));
        if outcome.is_ok() {
            self.calculations.discard_published_updates();
        }
        self.restart_calculator()?;
        let s = outcome?;
        Ok(Report {
            completed: s.completed,
            errors: s.errors,
            cancelled: s.cancelled,
            elapsed_ms: s.elapsed_ms,
            skipped: s.completed > 0 && s.stats.skipped,
            new_scores: s.stats.new_scores,
            calculated: s.stats.calculated,
            reused: s.stats.reused,
            unchanged: s.stats.unchanged,
        })
    }

    pub(super) fn restart_calculator(&self) -> Result<(), Error> {
        if calculators::selected(&library::db(&self.path)?) == "lazer" {
            self.calculations.start(self.path.clone());
        }
        Ok(())
    }

    /// Get progress without waiting for an active scan.
    ///
    /// # Errors
    /// Fails if a prior worker panicked while publishing progress.
    pub fn progress(&self) -> Result<impl Serialize, Error> {
        Ok(self.scans.status()?)
    }

    /// Signal a running scan from another worker.
    ///
    /// # Errors
    /// Rejects an action that does not match the current state.
    pub fn control(&self, action: Control) -> Result<(), Error> {
        Ok(self.scans.control(match action {
            Control::Pause => scan::Action::Pause,
            Control::Resume => scan::Action::Resume,
            Control::Cancel => scan::Action::Cancel,
        })?)
    }

    /// Forget an interrupted batch without touching any completed folders.
    ///
    /// # Errors
    /// Fails if the profile is busy or cannot be updated.
    pub fn discard_interrupted(&self) -> Result<(), Error> {
        let _job = self.writer()?;
        Ok(self.scans.discard_interrupted(&library::db(&self.path)?)?)
    }

    /// Project the compact native catalog without per-row aliases or artwork.
    ///
    /// # Errors
    /// Returns database, projection or serialization errors.
    pub fn compact(&self) -> Result<Vec<u8>, Error> {
        encode(&library::load_browser_read_only(&self.path)?)
    }

    /// Serialize one full worker snapshot directly to UTF-8.
    ///
    /// # Errors
    /// Returns database, projection or serialization errors.
    pub fn snapshot(&self) -> Result<Vec<u8>, Error> {
        let _job = self.writer()?;
        encode(&library::load(&self.path)?)
    }
}
impl Drop for Profile {
    fn drop(&mut self) {
        self.calculations.stop_and_wait();
    }
}

pub(super) fn encode(value: &impl Serialize) -> Result<Vec<u8>, Error> {
    serde_json::to_vec(value).map_err(|e| Error::Operation(e.to_string()))
}
