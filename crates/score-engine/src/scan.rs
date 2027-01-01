//! One cancellable import, one shared media index and one final projection.
#[cfg(test)]
use crate::library::Library;
use crate::{
    lazer, library,
    maps::Index,
    sources::{self, GameSource},
};
use rayon::ThreadPool;
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
    time::Instant,
};

pub(crate) const LAST_SCAN: &str = "last_score_scan_v1";

/// A read-only hint for startup and focus. Only a completed import may advance it.
pub(crate) fn stamp(source: &GameSource) -> Option<String> {
    if !source.available() {
        return None;
    }
    let root = Path::new(&source.root);
    let stamp = if source.kind == "lazer" {
        crate::lazer::fingerprint(root).ok()?
    } else if !source.score_destination() {
        // A missing database is normal for a registered Songs-only folder.
        // A newly created scores.db must still invalidate this hint.
        "music-only".to_owned()
    } else {
        let file = osu_media::safe_file(root, Path::new("scores.db"))?;
        library::stamp(&file).ok()?
    };
    // Include the importer identity so an upgrade rechecks old projections.
    Some(format!(
        "{}|{stamp}|{:?}|{}|{}",
        source.id(),
        source.songs,
        library::ENGINE,
        library::IMPORT_SCHEMA
    ))
}

fn collection_stamp(root: &Path) -> String {
    osu_media::safe_file(root, Path::new("collection.db"))
        .and_then(|file| library::stamp(&file).ok())
        .unwrap_or_else(|| "missing".to_owned())
}

pub(crate) fn current(c: &rusqlite::Connection, source: &GameSource) -> bool {
    stamp(source).is_some_and(|stamp| {
        sources::value(c, &format!("auto_stamp:{}", source.id())).as_ref() == Some(&stamp)
            && (source.kind != "stable"
                || sources::value(c, &format!("collection_stamp:{}", source.id())).as_ref()
                    == Some(&collection_stamp(Path::new(&source.root))))
    })
}

pub(crate) fn interrupted(c: &rusqlite::Connection) -> Result<bool, String> {
    Ok(sources::checked_value(c, PENDING)?.is_some())
}

const PENDING: &str = "pending_import_v1";

#[derive(Clone, Copy, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    #[default]
    Idle,
    Running,
    Paused,
    Cancelling,
    Interrupted,
    Publishing,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Pause,
    Resume,
    Cancel,
}

#[derive(Debug, Default, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub phase: Phase,
    pub folder: usize,
    pub folders: usize,
    pub stage: String,
    pub processed: usize,
    pub total: usize,
    pub workers: usize,
}

#[derive(Debug, Default)]
pub struct Controller {
    status: Mutex<Progress>,
    wake: Condvar,
    #[cfg(test)]
    cancel_at: Option<(&'static str, usize)>,
}

/// Progress and cancellation for one media refresh, independent of score imports.
///
/// Create a fresh handle for each [refresh](crate::Profile::refresh_beatmaps_with).
/// A cancellation requested before the worker starts is honored too.
///
/// # Examples
/// ```
/// use score_engine::BeatmapRefresh;
///
/// let refresh = BeatmapRefresh::default();
/// refresh.cancel();
/// assert!(refresh.is_cancelled());
/// ```
#[derive(Debug, Default)]
pub struct BeatmapRefresh(Controller);

impl BeatmapRefresh {
    fn status(&self) -> MutexGuard<'_, Progress> {
        self.0.status.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Stop at the next checkpoint. Once publication begins it runs atomically.
    pub fn cancel(&self) {
        let mut status = self.status();
        if matches!(status.phase, Phase::Idle | Phase::Running) {
            status.phase = Phase::Cancelling;
        }
    }

    /// Whether a cancellation request was accepted before publication.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.status().phase == Phase::Cancelling
    }

    /// Current stage, units processed and total units. Zero means the total is unknown.
    #[must_use]
    pub fn progress(&self) -> (String, usize, usize) {
        let status = self.status();
        (status.stage.clone(), status.processed, status.total)
    }

    pub(super) fn start(&self) -> Result<&Controller, crate::Error> {
        let mut status = self.status();
        match status.phase {
            Phase::Idle => {
                status.phase = Phase::Running;
                status.stage = "Preparing beatmaps".into();
                Ok(&self.0)
            }
            Phase::Cancelling => Err(crate::Error::Operation("import cancelled".into())),
            Phase::Running | Phase::Paused | Phase::Interrupted | Phase::Publishing => {
                Err(crate::Error::Busy)
            }
        }
    }

    pub(super) fn begin_publish(&self) -> Result<(), crate::Error> {
        // Close cancellation under the same lock as the final check. Do not
        // hold it during the SQLite transaction, so polling stays responsive.
        let mut status = self.status();
        if status.phase == Phase::Cancelling {
            return Err(crate::Error::Operation("import cancelled".into()));
        }
        *status = Progress {
            phase: Phase::Publishing,
            stage: "Publishing beatmaps".into(),
            ..Progress::default()
        };
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct Pending {
    sources: Vec<GameSource>,
    force: bool,
}

#[derive(Default, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Stats {
    pub(crate) calculated: usize,
    pub(crate) reused: usize,
    pub(crate) unchanged: usize,
    pub(crate) new_scores: usize,
    pub(crate) skipped: bool,
    pub(crate) skipped_folders: usize,
}
#[cfg(test)]
impl Stats {
    pub(crate) fn project(self, path: &Path, started: Instant) -> Result<Library, String> {
        let mut result = library::load(path)?;
        result.calculated = self.calculated;
        result.reused = self.reused;
        result.unchanged = self.unchanged;
        result.new_scores = self.new_scores;
        result.source_unchanged = self.skipped;
        if self.skipped {
            result.reused = result.scores.iter().filter(|s| s.pp.is_some()).count();
            result.unchanged = result.scores.len();
        }
        result.scan_ms = started.elapsed().as_millis();
        Ok(result)
    }
}

#[cfg(test)]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub library: Library,
    pub completed: usize,
    pub errors: Vec<String>,
    pub cancelled: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    #[serde(skip)]
    pub(crate) catalog: crate::catalog::Refresh,
    #[serde(skip)]
    pub(crate) collection_stamps: Vec<(String, String)>,
    pub(crate) stats: Stats,
    pub(crate) collections_only: bool,
    pub elapsed_ms: u128,
    pub completed: usize,
    pub errors: Vec<String>,
    pub cancelled: bool,
}

impl Summary {
    pub(crate) fn publish(
        &self,
        profile: &crate::Profile,
        db: &rusqlite::Connection,
    ) -> Result<(), crate::Error> {
        if self.cancelled || self.catalog.incomplete {
            return Ok(());
        }
        let published = profile.publish_catalog(self.collections_only, &self.catalog)?;
        if !published || self.collection_stamps.is_empty() {
            return Ok(());
        }
        let tx = db
            .unchecked_transaction()
            .map_err(crate::collections::sql)?;
        for (key, stamp) in &self.collection_stamps {
            tx.execute(
                "INSERT INTO metadata VALUES(?1,?2)
                 ON CONFLICT(key) DO UPDATE SET data=excluded.data WHERE data<>excluded.data",
                [key, stamp],
            )
            .map_err(crate::collections::sql)?;
        }
        tx.commit().map_err(crate::collections::sql)
    }
}

pub(crate) struct Session<'a> {
    pub(crate) control: &'a Controller,
    pub(crate) pool: ThreadPool,
    pub(crate) index: Option<Index>,
    inventory: Option<(i64, Vec<String>)>,
    changes_since: Option<i64>,
    pub(crate) media_warning: Option<String>,
    catalog: crate::catalog::Refresh,
    pub(crate) scores_only: bool,
    pub(crate) detached: Option<std::path::PathBuf>,
}
impl<'a> Session<'a> {
    pub(crate) fn new(control: &'a Controller) -> Result<Self, String> {
        let workers = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .saturating_sub(2)
            .clamp(1, 6);
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .thread_name(|i| format!("score-import-{i}"))
            .build()
            .map_err(|e| format!("could not start import workers ({e})"))?;
        Ok(Self {
            control,
            pool,
            index: None,
            inventory: None,
            scores_only: false,
            detached: None,
            changes_since: None,
            media_warning: None,
            catalog: crate::catalog::Refresh::default(),
        })
    }
}
impl Session<'_> {
    // A warm score check uses the last published revision journal. Maintenance
    // and repair reconcile the physical inventory once for all installations.
    pub(crate) fn ensure_inventory(
        &mut self,
        c: &mut rusqlite::Connection,
        path: &Path,
        root: &Path,
        songs: &Path,
        force: bool,
    ) -> Result<i64, String> {
        if let Some((generation, _)) = &self.inventory {
            return Ok(*generation);
        }
        if self.scores_only {
            let generation = crate::maps::generation(c);
            self.inventory = Some((generation, Vec::new()));
            return Ok(generation);
        }
        self.control.checkpoint("Checking media libraries", 0, 0)?;
        self.media_warning =
            crate::replays::refresh_lazer_with_control(path, self.control, &mut self.catalog).err();
        let warnings = crate::maps::index_files(c, Some((root, songs)), force, self)?;
        let generation = crate::maps::generation(c);
        self.inventory = Some((generation, warnings));
        Ok(generation)
    }

    pub(crate) fn load_stable_index(
        &mut self,
        c: &rusqlite::Connection,
        since: i64,
    ) -> Result<(), String> {
        let (generation, warnings) = self.inventory.as_ref().ok_or("missing beatmap inventory")?;
        if let Some(index) = &mut self.index {
            if self.changes_since != Some(since) {
                index.changed = crate::maps::changes_since(c, since, *generation)?;
            }
        } else {
            self.index = Some(crate::maps::load_index(c, since, warnings.clone())?);
        }
        self.changes_since = Some(since);
        Ok(())
    }
}

impl Controller {
    pub(crate) fn detached(&self, db: &Path, file: &Path) -> Result<Stats, String> {
        // A private empty root keeps the catalog fallback confined. No file
        // beside the explicitly selected database is granted or consulted.
        let isolated = tempfile::tempdir().map_err(|e| e.to_string())?;
        let mut session = Session::new(self)?;
        session.scores_only = true;
        session.detached = Some(file.to_owned());
        {
            let mut state = self.status.lock().map_err(|e| e.to_string())?;
            if state.phase != Phase::Idle {
                return Err("Another score import is pending".into());
            }
            *state = Progress {
                phase: Phase::Running,
                folder: 1,
                folders: 1,
                workers: session.pool.current_num_threads(),
                ..Progress::default()
            };
        }
        let result = library::scan_into(db, isolated.path(), None, false, &mut session);
        *self.status.lock().map_err(|e| e.to_string())? = Progress::default();
        result
    }

    pub fn status(&self) -> Result<Progress, String> {
        self.status
            .lock()
            .map(|p| p.clone())
            .map_err(|e| e.to_string())
    }
    pub fn restore(&self, c: &rusqlite::Connection) -> Result<(), String> {
        {
            let mut state = self.status.lock().map_err(|e| e.to_string())?;
            if state.phase == Phase::Interrupted {
                *state = Progress::default();
            }
        }
        if let Some(raw) = sources::value(c, PENDING) {
            // A damaged checkpoint must never prevent access to the library.
            let Ok(saved) = serde_json::from_str::<Pending>(&raw) else {
                return Ok(());
            };
            if !saved.sources.is_empty() {
                let mut state = self.status.lock().map_err(|e| e.to_string())?;
                state.phase = Phase::Interrupted;
                state.folders = saved.sources.len();
            }
        }
        Ok(())
    }
    pub fn discard_interrupted(&self, c: &rusqlite::Connection) -> Result<(), String> {
        let mut state = self.status.lock().map_err(|e| e.to_string())?;
        if state.phase != Phase::Interrupted {
            return Err("the interrupted import is no longer pending".into());
        }
        c.execute("DELETE FROM metadata WHERE key=?1", [PENDING])
            .map_err(|e| e.to_string())?;
        *state = Progress::default();
        Ok(())
    }
    pub fn control(&self, action: Action) -> Result<(), String> {
        let mut state = self.status.lock().map_err(|e| e.to_string())?;
        state.phase = match (state.phase, action) {
            (Phase::Running, Action::Pause) => Phase::Paused,
            (Phase::Paused, Action::Resume) => Phase::Running,
            (Phase::Running | Phase::Paused, Action::Cancel) => Phase::Cancelling,
            _ => return Err("this import no longer supports that action".into()),
        };
        self.wake.notify_all();
        Ok(())
    }
    pub(crate) fn checkpoint(
        &self,
        stage: &str,
        processed: usize,
        total: usize,
    ) -> Result<(), String> {
        let mut p = self.status.lock().map_err(|e| e.to_string())?;
        if p.phase == Phase::Idle {
            return Ok(());
        }
        if p.stage != stage {
            p.stage = stage.into();
        }
        p.processed = processed;
        p.total = total;
        #[cfg(test)]
        if self.cancel_at == Some((stage, processed)) {
            p.phase = Phase::Cancelling;
        }
        while p.phase == Phase::Paused {
            p = self.wake.wait(p).map_err(|e| e.to_string())?;
        }
        if p.phase == Phase::Cancelling {
            return Err("import cancelled".into());
        }
        Ok(())
    }
    /// Resume uncommitted folders after a restart, or start a new selection.
    #[cfg(test)]
    pub fn run(
        &self,
        path: &Path,
        requested: Option<Vec<GameSource>>,
        force: bool,
    ) -> Result<Outcome, String> {
        let (library, summary) =
            self.run_with(path, requested, force, false, |stats, started, warning| {
                let mut library = stats.project(path, started)?;
                if let Some(warning) = warning
                    && !library.warnings.contains(&warning)
                {
                    library.warnings.push(warning);
                }
                Ok(library)
            })?;
        Ok(Outcome {
            library,
            completed: summary.completed,
            errors: summary.errors,
            cancelled: summary.cancelled,
        })
    }

    /// Run the same import without projecting every score into a second library.
    /// The native browser reloads its compact catalog once after receiving this summary.
    pub fn run_summary(
        &self,
        path: &Path,
        requested: Option<Vec<GameSource>>,
        force: bool,
        scores_only: bool,
    ) -> Result<Summary, String> {
        let (warning, mut summary) =
            self.run_with(path, requested, force, scores_only, |_, _, warning| {
                Ok(warning)
            })?;
        summary.errors.extend(warning);
        Ok(summary)
    }

    fn run_with<T>(
        &self,
        path: &Path,
        requested: Option<Vec<GameSource>>,
        force: bool,
        scores_only: bool,
        project: impl FnOnce(Stats, Instant, Option<String>) -> Result<T, String>,
    ) -> Result<(T, Summary), String> {
        let c = library::db(path)?;
        let mut pending = if let Some(sources) = requested {
            Pending { sources, force }
        } else {
            serde_json::from_str(&sources::value(&c, PENDING).ok_or("no interrupted import")?)
                .map_err(|e| e.to_string())?
        };
        if pending.sources.is_empty() {
            return Err("choose at least one configured folder".into());
        }
        let started = Instant::now();
        let mut session = Session::new(self)?;
        session.scores_only = scores_only && !pending.force;
        let folders = pending.sources.len();
        let configured = sources::list(&c)?;
        if pending.sources.iter().any(|s| {
            !configured
                .iter()
                .any(|orig| orig.root == s.root && orig.kind == s.kind && orig.songs == s.songs)
        }) {
            return Err(
                "source settings changed. Start a new scan of the configured folders".into(),
            );
        }
        {
            let mut state = self.status.lock().map_err(|e| e.to_string())?;
            if !matches!(state.phase, Phase::Idle | Phase::Interrupted) {
                return Err("another scan is already running".into());
            }
            *state = Progress {
                phase: Phase::Running,
                folders,
                workers: session.pool.current_num_threads(),
                ..Progress::default()
            };
        }
        let result = (|| {
            let mut completed = 0;
            let mut errors = Vec::new();
            let mut stats = Stats {
                skipped: true,
                ..Stats::default()
            };
            let mut cancelled = false;
            let mut collection_stamps = Vec::new();
            while let Some(source) = pending.sources.first() {
                c.execute(
                    "INSERT OR REPLACE INTO metadata VALUES(?1,?2)",
                    rusqlite::params![
                        PENDING,
                        serde_json::to_string(&pending).map_err(|e| e.to_string())?
                    ],
                )
                .map_err(|e| e.to_string())?;
                let folder = folders - pending.sources.len() + 1;
                self.status.lock().map_err(|e| e.to_string())?.folder = folder;
                if self.checkpoint("Reading source", 0, 0).is_err() {
                    cancelled = true;
                    break;
                }
                if !source.available() {
                    session.catalog.keep_collections.push(source.id());
                    errors.push(format!(
                        "{} folder {folder} — Installation moved or unavailable",
                        source.kind
                    ));
                    pending.sources.remove(0);
                    continue;
                }
                let root = Path::new(&source.root);
                let collections = collection_stamp(root);
                let collection_key = format!("collection_stamp:{}", source.id());
                let refresh = source.kind == "stable"
                    && (!session.scores_only
                        || sources::checked_value(&c, &collection_key)?.as_ref()
                            != Some(&collections));
                if refresh
                    && crate::collections::stable(&c, root, self, &mut session.catalog).is_err()
                {
                    if self.status()?.phase == Phase::Cancelling {
                        cancelled = true;
                        break;
                    }
                    session.catalog.keep_collections.push(source.id());
                    errors.push(format!(
                        "stable folder {folder} — Could not refresh collections"
                    ));
                } else if refresh {
                    // Only acknowledge the stamp after the shared transaction commits.
                    collection_stamps.push((collection_key, collections));
                } else if session.scores_only {
                    // A peer may have published a newer list than our staging copy.
                    session.catalog.keep_collections.push(source.id());
                }
                let before = stamp(source);
                let part = match source.kind.as_str() {
                    "stable" => library::scan_into(
                        path,
                        root,
                        source.songs.as_deref().map(Path::new),
                        pending.force,
                        &mut session,
                    ),
                    "lazer" => lazer::scan_into(path, root, pending.force, &mut session),
                    _ => Err("unknown game client".into()),
                };
                match part {
                    Ok(s) => {
                        if let Some(before) = before
                            && stamp(source).as_ref() == Some(&before)
                        {
                            c.execute(
                                "INSERT OR REPLACE INTO metadata VALUES(?1,?2)",
                                rusqlite::params![format!("auto_stamp:{}", source.id()), before],
                            )
                            .map_err(|e| e.to_string())?;
                        }
                        completed += 1;
                        stats.skipped &= s.skipped;
                        stats.skipped_folders += usize::from(s.skipped);
                        stats.unchanged += s.unchanged;
                        stats.calculated += s.calculated;
                        stats.new_scores += s.new_scores;
                        stats.reused += s.reused;
                    }
                    Err(_) if self.status()?.phase == Phase::Cancelling => {
                        cancelled = true;
                        break;
                    }
                    Err(error) => {
                        // A failed score decode doesn't invalidate a completed
                        // media inventory. Failed media reads remain blocking.
                        session.catalog.incomplete |= session.inventory.is_none();
                        errors.push(format!("{} folder {folder} — {error}", source.kind));
                    }
                }
                pending.sources.remove(0);
            }
            let media_warning = session.media_warning.take();
            let mut catalog = std::mem::take(&mut session.catalog);
            let collections_only = session.scores_only && !collection_stamps.is_empty();
            catalog.incomplete |=
                session.inventory.is_none() || (session.scores_only && !collections_only);
            drop(session);
            if self.checkpoint("Loading scores", 0, 0).is_err() {
                cancelled = true;
            }
            let data = project(stats, started, media_warning)?;
            c.execute("DELETE FROM metadata WHERE key=?1", [PENDING])
                .map_err(|e| e.to_string())?;
            Ok((
                data,
                Summary {
                    collections_only,
                    collection_stamps,
                    catalog,
                    stats,
                    elapsed_ms: started.elapsed().as_millis(),
                    completed,
                    errors,
                    cancelled,
                },
            ))
        })();
        *self.status.lock().map_err(|e| e.to_string())? = Progress::default();
        if result.is_err() {
            self.restore(&c)?;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, sync::mpsc, thread, time::Duration};

    #[test]
    fn beatmap_refresh_cancellation_is_observed_until_publication_starts() {
        let job = BeatmapRefresh::default();
        let controller = job.start().unwrap();
        controller
            .checkpoint("Checking map revisions", 2, 5)
            .unwrap();
        thread::scope(|scope| {
            scope.spawn(|| {
                assert_eq!(job.progress(), ("Checking map revisions".into(), 2, 5));
                job.cancel();
            });
        });
        assert!(job.begin_publish().is_err());
        assert!(job.is_cancelled());

        let next = BeatmapRefresh::default();
        next.start().unwrap();
        next.begin_publish().unwrap();
        next.cancel();
        assert!(!next.is_cancelled());
        assert_eq!(next.progress().0, "Publishing beatmaps");
        assert!(matches!(next.start(), Err(crate::Error::Busy)));
    }

    #[test]
    fn cancelled_media_refresh_preserves_the_published_catalog_and_allows_retry()
    -> Result<(), Box<dyn std::error::Error>> {
        use crate::{Installation, Profile, catalog::Query};
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let stable = root.join("game");
        let songs = stable.join("Songs");
        fs::create_dir_all(&songs)?;
        let add = |title: &str| {
            fs::write(
                songs.join(format!("{title}.osu")),
                format!("osu file format v14\n[Metadata]\nTitle:{title}\n"),
            )
        };
        add("Original")?;
        let shared = root.join("folders");
        let host = Profile::open_shared(&root.join("host"), &shared)?;
        let reader = Profile::open_shared(&root.join("reader"), &shared)?;
        host.add(Installation::Stable(&stable, None))?;
        host.refresh_music()?;
        let query = Query::default();
        assert_eq!(reader.beatmaps(&query)?.total, 1);
        add("Second")?;

        let queued = BeatmapRefresh::default();
        queued.cancel();
        assert!(host.refresh_beatmaps_with(&queued).is_err());
        assert!(queued.is_cancelled());
        assert_eq!(reader.beatmaps(&query)?.total, 1);

        // Both maps have been staged by the time audio indexing completes.
        let active = BeatmapRefresh(Controller {
            cancel_at: Some(("Indexing music", 2)),
            ..Controller::default()
        });
        assert!(host.refresh_beatmaps_with(&active).is_err());
        assert!(active.is_cancelled());
        assert_eq!(active.progress().1, 2);
        assert_eq!(host.beatmaps(&query)?.total, 1);
        assert_eq!(reader.beatmaps(&query)?.total, 1);

        let retry = BeatmapRefresh::default();
        assert_eq!(host.refresh_beatmaps_with(&retry)?.warnings, 0);
        assert_eq!(reader.beatmaps(&query)?.total, 2);
        assert_eq!(host.play_count()?, 0);
        Ok(())
    }

    #[test]
    fn pause_blocks_at_a_checkpoint_and_cancel_also_wakes_the_waiter() {
        for action in [Action::Resume, Action::Cancel] {
            let controller = Controller::default();
            controller.status.lock().unwrap().phase = Phase::Running;
            controller.control(Action::Pause).unwrap();
            let (tx, rx) = mpsc::channel();
            thread::scope(|scope| {
                scope.spawn(|| {
                    tx.send(controller.checkpoint("Reading scores", 3, 10))
                        .unwrap()
                });
                assert!(rx.recv_timeout(Duration::from_millis(20)).is_err());
                let cancelled = matches!(action, Action::Cancel);
                controller.control(action).unwrap();
                assert_eq!(
                    rx.recv_timeout(Duration::from_secs(3)).unwrap().is_err(),
                    cancelled
                );
            });
            let snapshot = controller.status().unwrap();
            assert_eq!((snapshot.processed, snapshot.total), (3, 10));
        }
    }

    #[test]
    fn map_batches_discard_prefetch_on_write_failure_and_cancellation()
    -> Result<(), Box<dyn std::error::Error>> {
        use crate::maps;
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let songs = root.join("Songs");
        fs::create_dir(&songs)?;
        for n in 0..2050 {
            fs::write(
                songs.join(format!("{n:04}.osu")),
                format!("osu file format v14\n[Metadata]\nTitle:Song {n}\n"),
            )?;
        }
        let mut db = library::db(&root.join("index.sqlite"))?;
        let run = |db: &mut rusqlite::Connection, control: &Controller| {
            maps::index_files(db, Some((root, &songs)), false, &Session::new(control)?)
        };
        let present = |db: &rusqlite::Connection| {
            db.query_row(
                "SELECT count(*) FROM beatmap_files WHERE present=1",
                [],
                |r| r.get::<_, i64>(0),
            )
        };
        let idle = Controller::default();
        db.execute_batch(
            "CREATE TEMP TRIGGER fail_batch BEFORE INSERT ON beatmap_files
            WHEN NEW.path LIKE '%0512.osu' BEGIN SELECT RAISE(ABORT,'batch rejected'); END;",
        )?;
        assert!(run(&mut db, &idle).is_err_and(|e| e.contains("batch rejected")));
        assert_eq!(present(&db)?, 0);
        assert_eq!(maps::generation(&db), 0);
        db.execute_batch("DROP TRIGGER fail_batch")?;

        // Batch one committed while two was read. Cancel before committing two.
        let cancel = Controller {
            cancel_at: Some(("Checking map revisions", 2048)),
            ..Controller::default()
        };
        cancel.status.lock().unwrap().phase = Phase::Running;
        assert_eq!(run(&mut db, &cancel).unwrap_err(), "import cancelled");
        assert_eq!(present(&db)?, 1024);
        assert_eq!(maps::generation(&db), 1);
        assert!(sources::value(&db, "music_generation").is_none());

        fs::write(
            songs.join("1024.osu"),
            b"osu file format v14\n[Metadata]\nTitle:Replaced\n",
        )?;
        fs::remove_file(songs.join("1025.osu"))?;
        assert!(run(&mut db, &idle)?.is_empty());
        assert_eq!(present(&db)?, 2049);
        assert_eq!(maps::generation(&db), 2);
        let index = |db: &rusqlite::Connection| -> rusqlite::Result<Vec<(String, String)>> {
            let mut query =
                db.prepare("SELECT hash,data FROM beatmap_files WHERE present=1 ORDER BY path")?;
            query
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect()
        };
        let mut clean = library::db(&root.join("clean.sqlite"))?;
        assert!(run(&mut clean, &idle)?.is_empty());
        assert_eq!(index(&db)?, index(&clean)?);
        assert!(run(&mut db, &idle)?.is_empty());
        assert_eq!(maps::generation(&db), 2);
        Ok(())
    }

    #[test]
    fn music_batches_keep_the_first_playable_copy_and_rollback_cancellation() {
        let dir = tempfile::tempdir().unwrap();
        let songs = dir.path().join("Songs");
        fs::create_dir_all(&songs).unwrap();
        fs::write(songs.join("first.ogg"), b"OggSfirst").unwrap();
        fs::write(songs.join("last.ogg"), b"OggSlast").unwrap();
        let mut db = library::db(&dir.path().join("index.sqlite")).unwrap();
        sources::save(
            &db,
            vec![GameSource {
                kind: "stable".into(),
                root: dir.path().to_string_lossy().into(),
                songs: None,
            }],
        )
        .unwrap();
        let root = songs.canonicalize().unwrap();
        let tx = db.transaction().unwrap();
        // Copies of one revision straddle a 512-row boundary. Its first
        // playable copy also shares a track with a different difficulty.
        for n in 0..514 {
            let (key, audio) = match n {
                510 => (2, "missing.ogg"),
                511 => (2, "first.ogg"),
                512 => (2, "last.ogg"),
                513 => (3, "first.ogg"),
                _ => (1, "../outside.ogg"),
            };
            let hash = format!("{key:032x}");
            let path = format!("map-{n:04}");
            let data = serde_json::json!({
                "title":path, "artist":"Artist", "difficulty":"Hard", "mapper":"Mapper",
                "path":path, "root":root, "hash":hash, "audio":audio
            });
            tx.execute(
                "INSERT INTO beatmap_files(stamp,data,present) VALUES('stamp',?1,1)",
                [data.to_string()],
            )
            .unwrap();
        }
        tx.commit().unwrap();
        let rebuild = |db: &mut rusqlite::Connection, ctl: &Controller| -> Result<(), String> {
            let tx = db.transaction().unwrap();
            crate::music::rebuild(&tx, &Session::new(ctl)?)?;
            tx.commit().unwrap();
            Ok(())
        };
        let selected = |db: &rusqlite::Connection| {
            db.query_row(
                "SELECT min(title), count(*) FROM music_maps JOIN music_songs USING(asset)
                 HAVING count(DISTINCT asset)=1",
                [],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
            )
            .unwrap()
        };
        rebuild(&mut db, &Controller::default()).unwrap();
        assert_eq!(selected(&db), ("map-0511".into(), 2));
        let before = sources::value(&db, "music_revision").unwrap();
        rebuild(&mut db, &Controller::default()).unwrap();
        assert_eq!(sources::value(&db, "music_revision").unwrap(), before);
        fs::remove_file(songs.join("first.ogg")).unwrap();
        let cancel = Controller {
            cancel_at: Some(("Indexing music", 512)),
            ..Controller::default()
        };
        cancel.status.lock().unwrap().phase = Phase::Running;
        assert_eq!(rebuild(&mut db, &cancel).unwrap_err(), "import cancelled");
        assert_eq!(selected(&db), ("map-0511".into(), 2));
        rebuild(&mut db, &Controller::default()).unwrap();
        assert_eq!(selected(&db), ("map-0512".into(), 1));
    }

    #[test]
    fn cancelling_a_collection_write_rolls_back_and_clears_the_checkpoint() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("app.sqlite");
        let root = dir.path().join("stable");
        fs::create_dir_all(root.join("Songs")).unwrap();
        let source = GameSource {
            kind: "stable".into(),
            root: root.to_string_lossy().into(),
            songs: None,
        };
        let db = library::db(&cache).unwrap();
        sources::save(&db, vec![source.clone()]).unwrap();
        osu_db::CollectionList {
            version: 20250107,
            collections: vec![osu_db::collection::Collection {
                name: Some("Practice".into()),
                beatmap_hashes: vec![Some("a".repeat(32)); 2050],
            }],
        }
        .to_file(root.join("collection.db"))
        .unwrap();
        let ctl = Controller {
            cancel_at: Some(("Saving collection members", 2048)),
            ..Controller::default()
        };
        let outcome = ctl.run(&cache, Some(vec![source]), false).unwrap();
        assert!(outcome.cancelled);
        assert!(outcome.errors.is_empty());
        assert_eq!(ctl.status().unwrap().phase, Phase::Idle);
        assert!(sources::value(&db, PENDING).is_none());
        assert_eq!(
            db.query_row("SELECT count(*) FROM collection_entries", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }

    #[test]
    fn recover_a_batch_reusing_committed_indexes_and_reject_replaced_sources() {
        let dir = std::env::temp_dir().join(format!("sx-recover-import-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let cache = dir.join("app.sqlite");
        let c = library::db(&cache).unwrap();
        let roots = [dir.join("one"), dir.join("two")];
        let mut sources = Vec::new();
        for root in &roots {
            fs::create_dir_all(root.join("Songs")).unwrap();
            osu_db::ScoreList {
                version: 20171101,
                beatmaps: Vec::new(),
            }
            .save(root.join("scores.db"))
            .unwrap();
            sources.push(GameSource {
                kind: "stable".into(),
                root: root.to_string_lossy().into(),
                songs: None,
            });
        }
        let file = roots[0].join("Songs/map.osu");
        fs::write(&file, "osu file format v14\n[Metadata]\nTitle:First\n").unwrap();
        sources::save(&c, sources.clone()).unwrap();
        let ctl = Controller::default();
        let first = ctl.run(&cache, Some(sources.clone()), false).unwrap();
        assert!(first.errors.is_empty(), "{:?}", first.errors);
        assert_eq!(first.completed, 2);
        let first_generation = sources::value(&c, "map_index_generation").unwrap();
        assert!(
            ctl.run(&cache, Some(sources.clone()), false)
                .unwrap()
                .library
                .source_unchanged
        );
        assert_eq!(
            sources::value(&c, "map_index_generation").unwrap(),
            first_generation
        );
        fs::write(file, "osu file format v14\n[Metadata]\nTitle:Revised\n").unwrap();
        ctl.run(&cache, Some(vec![sources[0].clone()]), false)
            .unwrap();
        let new_generation = sources::value(&c, "map_index_generation").unwrap();
        assert_ne!(new_generation, first_generation);
        let saved = serde_json::to_string(&Pending {
            sources: vec![sources[1].clone()],
            force: false,
        })
        .unwrap();
        c.execute(
            "INSERT OR REPLACE INTO metadata VALUES(?1,?2)",
            [PENDING, &saved],
        )
        .unwrap();
        let recovered = Controller::default();
        recovered.restore(&c).unwrap();
        assert_eq!(recovered.status().unwrap().phase, Phase::Interrupted);
        let resumed = recovered.run(&cache, None, false).unwrap();
        assert!(resumed.errors.is_empty(), "{:?}", resumed.errors);
        assert_eq!(resumed.completed, 1);
        assert!(!resumed.library.source_unchanged);
        assert_eq!(
            sources::value(
                &c,
                &format!(
                    "stable_map_generation:{}",
                    sources::key("stable", &roots[1])
                )
            )
            .unwrap(),
            new_generation
        );
        assert!(sources::value(&c, PENDING).is_none());
        c.execute(
            "INSERT OR REPLACE INTO metadata VALUES(?1,?2)",
            [PENDING, &saved],
        )
        .unwrap();
        sources::save(&c, vec![sources[0].clone()]).unwrap();
        assert!(recovered.run(&cache, None, false).is_err());
        recovered.restore(&c).unwrap();
        recovered.discard_interrupted(&c).unwrap();
        assert!(sources::value(&c, PENDING).is_none());
        assert_eq!(recovered.status().unwrap().phase, Phase::Idle);
        assert!(recovered.discard_interrupted(&c).is_err());
        drop(c);
        fs::remove_dir_all(dir).unwrap();
    }
}
