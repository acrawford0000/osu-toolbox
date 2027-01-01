//! Single-writer, shared Score Explorer storage and job coordination.
mod suite;
use crate::{calculators, downloads, library, online_replays, replay_actions, scan, sources};
use serde::Serialize;
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};
pub use suite::{HistoryChoice, HistoryStatus};

/// A failure before a job starts, or a failure affecting the entire profile.
/// Folder-specific failures are returned in the scan report instead.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The target is unowned, linked or otherwise unsafe to open.
    #[error(
        "Choose a private Toolbox data directory. This profile is not owned by Toolbox or contains linked files."
    )]
    Unmanaged,
    /// A selected game installation cannot be registered.
    #[error(transparent)]
    Folder(#[from] crate::FolderError),
    /// File access or storage failed.
    #[error("Profile I/O failed: {0}")]
    Storage(#[from] io::Error),
    /// Another host holds the profile lock.
    #[error("Close the other Score Explorer host before opening this profile.")]
    Locked,
    /// A previous installation has history to copy before the first shared scan.
    #[error("Choose your saved history to continue.")]
    Choice,
    /// Opening this store would risk writing an unknown format.
    #[error("Update this app before opening this library.")]
    Version,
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
#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Scan {
    /// Reuse cached data when the inputs are unchanged.
    Incremental,
    /// Check for newly saved plays on startup and focus, preserving interrupted imports.
    Automatic,
    /// Reconcile the media inventory and apply changed revisions in the background.
    Maintenance,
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
    /// Successfully checked folders whose score records required no decoding.
    pub skipped_folders: usize,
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

// Persist only bounded counters. Raw native diagnostics can contain private paths.
#[derive(Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ScanTotals {
    completed: usize,
    skipped_folders: usize,
    elapsed_ms: u128,
    new_scores: usize,
    unchanged: usize,
    calculated: usize,
    errors: usize,
    cancelled: bool,
    finished_at: i64,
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
    pub(super) shared_folders: Option<crate::installations::SharedFolders>,
    scans: scan::Controller,
    pub(super) calculations: Arc<calculators::Controller>,
    pub(super) downloads: Arc<downloads::Controller>,
    pub(super) online: online_replays::Service,
    pub(super) exports: replay_actions::ReplayActions,
    pub(super) replay_folders: Arc<Mutex<crate::replays::ReplayFolders>>,
    pub(super) recording_grants: Mutex<crate::replays::RecordingGrants>,
    pub(super) replay_text: std::sync::Arc<Mutex<crate::replays::TextIndex>>,
    pub(super) replay_rank: Mutex<Option<crate::replays::RankCache>>,
    pub(super) replay_players: Mutex<Option<crate::replays::PlayerCache>>,
    writer: Mutex<()>,
    // Keep a writable connection open until *after* all background work and
    // read-only projections finish. The last SQLite close must be able to
    // checkpoint WAL and remove its own sidecars before releasing our lock.
    anchor: Mutex<rusqlite::Connection>,
    private_lock: Option<File>,
    observed: std::sync::atomic::AtomicI64,
}

pub(super) struct Job<'a> {
    _local: MutexGuard<'a, ()>,
    _lease: Option<Arc<File>>,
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
            "INSERT OR IGNORE INTO metadata VALUES('catalog_epoch',lower(hex(randomblob(16))))",
            [],
        )
        .map_err(crate::collections::sql)?;
        db.execute(
            "INSERT OR IGNORE INTO metadata VALUES('calculator','lazer')",
            [],
        )
        .map_err(|e| Error::Operation(e.to_string()))?;
        Self::session(path, db, Some(lock))
    }

    fn session(path: PathBuf, db: rusqlite::Connection, lock: Option<File>) -> Result<Self, Error> {
        let scans = scan::Controller::default();

        let downloads = Arc::new(downloads::Controller::default());
        if lock.is_some() {
            scans.restore(&db)?;
            downloads.restore(&path);
        }
        let revision = suite::version(&db)?;
        Ok(Self {
            path,
            scans,
            shared_folders: None,
            downloads,
            calculations: Arc::default(),
            online: Default::default(),
            exports: Default::default(),
            replay_folders: Arc::default(),
            recording_grants: Mutex::default(),
            replay_text: Default::default(),
            replay_rank: Mutex::default(),
            replay_players: Mutex::default(),
            writer: Mutex::new(()),
            anchor: Mutex::new(db),
            private_lock: lock,
            observed: revision.into(),
        })
    }

    pub(super) fn writer(&self) -> Result<Job<'_>, Error> {
        let local = self.writer.try_lock().map_err(|_| Error::Busy)?;
        let lease = self.acquire_job()?;
        Ok(Job {
            _local: local,
            _lease: lease,
        })
    }

    // Long index replacements need exclusive access to SQLite's writer. Resume only
    // a worker we actually interrupted. Starting the player must never schedule PP.
    pub(super) fn edit_media<T>(
        &self,
        edit: impl FnOnce() -> Result<T, Error>,
    ) -> Result<T, Error> {
        let _job = self.writer()?;
        self.sync_folders_locked()?;
        self.with_calculator_stopped(edit)
    }

    pub(super) fn with_calculator_stopped<T>(
        &self,
        edit: impl FnOnce() -> Result<T, Error>,
    ) -> Result<T, Error> {
        let resume = self.calculating();
        if resume {
            self.calculations.stop_and_wait();
        }
        let result = edit();
        if resume {
            self.calculations.start(self.path.clone());
        }
        result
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

    /// Import a single native-picked stable database, including renamed copies.
    ///
    /// No containing folder is registered. Existing plays retain their installation links.
    ///
    /// # Errors
    /// Returns an error on a competing operation, an interrupted scan, an unsafe,
    /// changing or unsupported database, or a failure to save the projection.
    pub fn import_score_file(&self, file: &Path) -> Result<Report, Error> {
        let started = std::time::Instant::now();
        let _job = self.writer()?;
        let c = library::db(self.database())?;
        if !file.is_absolute() {
            return Err(Error::Unmanaged);
        }
        if scan::interrupted(&c)? {
            return Err(Error::Busy);
        }
        self.calculations.stop_and_wait();
        let result = self.scans.detached(self.database(), file);
        self.restart_calculator()?;
        let stats = result?;
        let report = Report {
            completed: 1,
            skipped_folders: 0,
            errors: Vec::new(),
            cancelled: false,
            skipped: false,
            elapsed_ms: started.elapsed().as_millis(),
            new_scores: stats.new_scores,
            calculated: stats.calculated,
            reused: stats.reused,
            unchanged: stats.unchanged,
        };
        Self::save_totals(&c, &report)?;
        Ok(report)
    }

    /// Scan on a blocking worker. One media index is shared across all folders.
    ///
    /// # Errors
    /// Returns job-level failures. Check the report for cancellation and per-folder errors.
    pub fn scan(&self, mode: Scan) -> Result<Report, Error> {
        let started = std::time::Instant::now();
        let _job = self.writer()?;
        self.sync_folders_locked()?;
        let c = library::db(&self.path)?;
        let background = matches!(mode, Scan::Automatic | Scan::Maintenance);
        let requested = if matches!(mode, Scan::Resume) {
            None
        } else {
            Some(sources::list(&c)?)
        };
        let folders = requested.as_deref().unwrap_or_default();
        if background && (scan::interrupted(&c)? || folders.is_empty()) {
            return Err(Error::Busy);
        }
        // Neither a no-op check nor a game focus event should interrupt a
        // calculator, reserve the catalog, or create a recovery checkpoint.
        let detached = crate::catalog::overlay::detached(&c)?;
        let initialized = !detached && sources::checked_value(&c, "music_revision")?.is_some();
        if initialized
            && matches!(mode, Scan::Automatic)
            && folders.iter().all(|s| scan::current(&c, s))
        {
            return Ok(Report {
                completed: folders.len(),
                skipped_folders: folders.len(),
                skipped: true,
                elapsed_ms: started.elapsed().as_millis(),
                cancelled: false,
                errors: Vec::new(),
                new_scores: 0,
                calculated: 0,
                reused: 0,
                unchanged: 0,
            });
        }
        let scores_only = initialized && matches!(mode, Scan::Incremental | Scan::Automatic);
        let _publisher = self.catalog_writer()?;
        if !scores_only && !matches!(mode, Scan::Force) {
            self.seed_catalog()?;
        }
        self.calculations.stop_and_wait();
        let mut outcome = self.scans.run_summary(
            &self.path,
            requested,
            matches!(mode, Scan::Force),
            scores_only,
        );
        if let Ok(s) = &mut outcome {
            self.calculations.discard_published_updates();
            if let Err(e) = s.publish(self, &c) {
                s.errors.push(format!("Shared beatmap catalog: {e}"));
            }
        }
        self.restart_calculator()?;
        let s = outcome?;
        let report = Report {
            completed: s.completed,
            skipped_folders: s.stats.skipped_folders,
            errors: s.errors,
            cancelled: s.cancelled,
            elapsed_ms: started.elapsed().as_millis(),
            skipped: s.completed > 0 && s.stats.skipped,
            new_scores: s.stats.new_scores,
            calculated: s.stats.calculated,
            reused: s.stats.reused,
            unchanged: s.stats.unchanged,
        };
        if !matches!(mode, Scan::Maintenance) || !report.skipped || !report.errors.is_empty() {
            Self::save_totals(&c, &report)?;
        }
        Ok(report)
    }

    fn save_totals(c: &rusqlite::Connection, report: &Report) -> Result<(), Error> {
        let totals = ScanTotals {
            completed: report.completed,
            skipped_folders: report.skipped_folders,
            elapsed_ms: report.elapsed_ms,
            new_scores: report.new_scores,
            unchanged: report.unchanged,
            calculated: report.calculated,
            errors: report.errors.len(),
            cancelled: report.cancelled,
            finished_at: chrono::Utc::now().timestamp_millis(),
        };
        c.execute(
            "INSERT OR REPLACE INTO metadata VALUES(?1,?2)",
            rusqlite::params![
                scan::LAST_SCAN,
                serde_json::to_string(&totals).map_err(|e| e.to_string())?
            ],
        )
        .map_err(crate::collections::sql)?;
        Ok(())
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

    /// Serialize a trusted native snapshot, including source paths and diagnostics.
    /// Use [Self::worker_snapshot] for a webview.
    ///
    /// # Errors
    /// Returns database, projection or serialization errors.
    pub fn snapshot(&self) -> Result<Vec<u8>, Error> {
        let _job = self.writer()?;
        encode(&library::load(&self.path)?)
    }

    /// Return the worker history without local directories or native diagnostics.
    ///
    /// # Errors
    /// Rejects unreadable profiles and responses above 64 MiB.
    pub fn worker_snapshot(&self) -> Result<Vec<u8>, Error> {
        // Sample the persistent observer before pinning the WAL snapshot. A racing
        // commit can cause one extra refresh, never a missed one.
        let revision = self.revision()?;
        let mut reader = self.music_reader()?;
        let bytes = Self::read_worker_history(&mut reader, self.private_lock.is_none())?;
        self.observed
            .store(revision, std::sync::atomic::Ordering::Release);
        Ok(bytes)
    }

    /// Read an existing shared history without adopting, creating, or upgrading it.
    /// The same size limit and path redaction as [Self::worker_snapshot] apply.
    ///
    /// # Errors
    /// Rejects inaccessible, incompatible or oversized histories.
    pub fn shared_worker_snapshot(shared: &std::path::Path) -> Result<Option<Vec<u8>>, Error> {
        Self::suite_reader(shared)?
            .map(|mut db| Self::read_worker_history(&mut db, true))
            .transpose()
    }

    fn read_worker_history(
        reader: &mut rusqlite::Connection,
        suite_db: bool,
    ) -> Result<Vec<u8>, Error> {
        let mut history = {
            let tx = reader.transaction().map_err(crate::collections::sql)?;
            if suite_db {
                suite::validate(&tx, suite::SCHEMA)?;
            }
            let mut history = library::project_library::<false>(&tx)?;
            Self::project_revisions(&tx, &mut history.scores)?;
            history
        };
        history.game_sources.clear();
        history.lazer_root = None;
        if !history.warnings.is_empty() {
            history.warnings = vec![
                "Some local data was unavailable. Check the configured folders and rescan.".into(),
            ];
        }
        // One alias per distinct title, never one extra copy per attempt.
        #[derive(Serialize)]
        struct Display<'a> {
            #[serde(flatten)]
            history: &'a library::Library,
            #[serde(rename = "titleReadings")]
            readings: std::collections::BTreeMap<&'a str, String>,
        }
        let mut readings = std::collections::BTreeMap::new();
        let mut budget = 4_usize << 20;
        for score in &history.scores {
            let title = score.title.as_str();
            if !readings.contains_key(title)
                && let Some(alias) = crate::readings::reading(title)
            {
                let size = title.len() + alias.len();
                if size > budget || readings.len() >= 65_536 {
                    break;
                }
                budget -= size;
                readings.insert(title, alias);
            }
        }
        if !readings.is_empty() {
            match worker_json(
                &Display {
                    history: &history,
                    readings,
                },
                MAX_WORKER_BYTES,
            ) {
                Err(Error::Storage(e)) if e.kind() == io::ErrorKind::FileTooLarge => {}
                result => return result,
            }
        }
        worker_json(&history, MAX_WORKER_BYTES)
    }

    /// Return import progress and consume at most 1,000 committed calculator updates.
    ///
    /// # Errors
    /// Rejects inaccessible progress or an oversized response.
    pub fn worker_progress(&self) -> Result<Vec<u8>, Error> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct Progress {
            changed: bool,
            peer_busy: bool,
            last_scan: Option<ScanTotals>,
            scan: scan::Progress,
            calculation: calculators::Status,
        }
        let (changed, peer_busy) = self.observe_changes()?;
        let scan = self.scans.status()?;
        let mut calculation = self.calculations.status();
        // A failed background task can include private database diagnostics.
        calculation.message.clear();
        self.resolve_revisions(&mut calculation.updates)?;
        worker_json(
            &Progress {
                changed,
                peer_busy,
                last_scan: sources::checked_value(&self.music_reader()?, scan::LAST_SCAN)?
                    .and_then(|json| serde_json::from_str(&json).ok()),
                scan,
                calculation,
            },
            MAX_WORKER_BYTES,
        )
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

const MAX_WORKER_BYTES: usize = 64 << 20;

// Limit the output while serializing, before handing ownership to the IPC layer.
fn worker_json(value: &impl Serialize, limit: usize) -> Result<Vec<u8>, Error> {
    struct Buffer {
        bytes: Vec<u8>,
        limit: usize,
    }
    impl Write for Buffer {
        fn write(&mut self, part: &[u8]) -> io::Result<usize> {
            if part.len() > self.limit - self.bytes.len() {
                return Err(io::ErrorKind::FileTooLarge.into());
            }
            self.bytes.extend_from_slice(part);
            Ok(part.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut output = Buffer {
        bytes: Vec::with_capacity(limit.min(1024)),
        limit,
    };
    serde_json::to_writer(&mut output, value).map_err(|e| {
        if e.io_error_kind() == Some(io::ErrorKind::FileTooLarge) {
            Error::Storage(io::ErrorKind::FileTooLarge.into())
        } else {
            Error::Operation(e.to_string())
        }
    })?;
    Ok(output.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_warnings_and_last_lazer_path_stay_in_the_profile()
    -> Result<(), Box<dyn std::error::Error>> {
        let home = tempfile::tempdir()?;
        let profile = Profile::open(home.path())?;
        let db = library::db(profile.database())?;
        db.execute_batch(
            "INSERT INTO metadata VALUES ('lazer_root','private/game'), ('warnings','[\"private/source\"]')",
        )?;
        let trusted = String::from_utf8(profile.snapshot()?)?;
        assert!(trusted.contains("private/game") && trusted.contains("private/source"));
        let public = String::from_utf8(profile.worker_snapshot()?)?;
        assert!(!public.contains("private/"));
        assert!(public.contains("Some local data was unavailable"));
        Ok(())
    }

    #[test]
    fn worker_budget_includes_json_escaping_and_utf8() -> Result<(), Error> {
        let text = "雪\n";
        assert_eq!(worker_json(&text, 7)?, b"\"\xe9\x9b\xaa\\n\"");
        assert!(matches!(
            worker_json(&text, 6),
            Err(Error::Storage(e)) if e.kind() == io::ErrorKind::FileTooLarge
        ));
        Ok(())
    }
}
