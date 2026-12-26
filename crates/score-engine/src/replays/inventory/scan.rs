//! Keep only native traversal state between calls, never a database transaction.
use super::*;
use rusqlite::OptionalExtension;
use std::ops::Bound::{Excluded, Unbounded};

// Only a single bounded candidate may wait for another comparison step.
struct Candidate {
    key: String,
    copy: RecordingCopy,
    grant: Grant,
    bytes: Vec<u8>,
    attempt: ReplayAttempt,
    after: Option<String>,
}

// These labels are untrusted. Keep playback and hashing on the original bytes.
fn display(mut attempt: ReplayAttempt) -> ReplayAttempt {
    for field in [
        &mut attempt.id,
        &mut attempt.source,
        &mut attempt.player,
        &mut attempt.date,
        &mut attempt.title,
        &mut attempt.artist,
        &mut attempt.difficulty,
        &mut attempt.mapper,
        &mut attempt.mods_display,
    ] {
        if field.len() > 1024 {
            *field = format!("{}…", &field[..field.floor_char_boundary(1024)]);
        }
    }
    attempt.difficulty_adjust = None;
    attempt
}

const STEPS: usize = 2048;
const COPIES: usize = 256;
const MAP_BYTES: u64 = 256 << 20;

struct History {
    last: i64,
    score: Option<Score>,
    source: usize,
    files: Vec<PathBuf>,
    active: Vec<usize>,
    locations: bool,
    done: bool,
}

/// Owned continuation scoped to one unchanged profile and installation list.
pub struct RecordingScan {
    database: PathBuf,
    version: i64,
    sources: Vec<GameSource>,
    exports: loose::ExportCursor,
    exporting: bool,
    history: History,
    favorites: HashSet<String>,
    seen: HashSet<PathBuf>,
    grants: RecordingGrants,
    comparing: Option<Candidate>,
    snapshot: RecordingInventory,
    groups: HashMap<String, usize>,
    remaining: usize,
    budget: ReadBudget,
}

impl Profile {
    /// Begin an independent Replay Manager traversal of exports and score history.
    /// Consume [RecordingScan::batch] until indexing ends, then publish once.
    ///
    /// # Errors
    /// Returns an error for unavailable storage, revoked access or cancellation.
    pub fn recording_inventory(&self, cancel: &AtomicBool) -> Result<RecordingScan, Error> {
        check_cancel(cancel)?;
        self.check_folders()?;
        let version = self.revision()?;
        let db = self.music_reader()?;
        let sources = sources::list(&db)?;
        let (exports, offline) = loose::ExportCursor::start(&sources);
        let (favorites, revision) = favorites::read(self)?;
        let mut unavailable_installations = Vec::new();
        let mut active = Vec::new();
        for (index, source) in sources.iter().enumerate() {
            check_cancel(cancel)?;
            if offline.contains(&index) || search::stale_source(&db, source) {
                unavailable_installations.push(label(source, index));
            }
            if source.available() {
                active.push(index);
            }
        }
        let locations=db.query_row(
            "SELECT count(*)=2 FROM sqlite_schema WHERE type='table' AND name IN ('replay_files','replay_locations')",
            [], |row| row.get(0)
        ).map_err(sql)?;
        let history = History {
            last: i64::MIN,
            score: None,
            source: 0,
            files: Vec::new(),
            done: active.is_empty(),
            active,
            locations,
        };
        let snapshot = RecordingInventory {
            rows: Vec::new(),
            partial: false,
            indexing: true,
            unavailable: !unavailable_installations.is_empty(),
            unavailable_installations,
            revision,
            favorite_count: favorites.len(),
        };
        Ok(RecordingScan {
            database: self.database().to_owned(),
            version,
            sources,
            exports,
            exporting: true,
            history,
            favorites,
            seen: HashSet::new(),
            grants: HashMap::new(),
            comparing: None,
            snapshot,
            groups: HashMap::new(),
            remaining: 0,
            budget: ReadBudget::default(),
        })
    }
}

impl RecordingScan {
    fn current(&self, profile: &Profile, cancel: &AtomicBool) -> Result<(), Error> {
        check_cancel(cancel)?;
        profile.check_folders()?;
        if profile.database() != self.database
            || profile.revision()? != self.version
            || profile.sources()? != self.sources
            || !self.exports.unchanged(&self.sources)
        {
            return Err(Error::Busy);
        }
        Ok(())
    }

    /// Consume a bounded amount of directory, history and verification work.
    ///
    /// # Errors
    /// Discard the cursor and staged rows on cancellation, storage changes or read errors.
    pub fn batch(
        &mut self,
        profile: &Profile,
        cancel: &AtomicBool,
    ) -> Result<RecordingInventory, Error> {
        self.batch_steps(profile, cancel, STEPS)
    }

    pub(super) fn batch_steps(
        &mut self,
        profile: &Profile,
        cancel: &AtomicBool,
        steps: usize,
    ) -> Result<RecordingInventory, Error> {
        self.current(profile, cancel)?;
        let catalog = profile.read_published(false)?;
        // A map that did not fit in the last batch gets a fresh budget first.
        if self.snapshot.rows.is_empty() {
            let mut reader = profile.music_reader()?;
            let db = reader.transaction().map_err(sql)?;
            let lazer = crate::calculators::selected(&db) == "lazer";
            self.budget = ReadBudget {
                bytes: 192 << 20,
                checks: COPIES * 2,
            };
            let mut headers = 32 << 20;
            self.remaining = 2 << 20;
            self.groups.clear();
            let initial = self.seen.len();
            for _ in 0..steps {
                check_cancel(cancel)?;
                // Reserve a whole file and a full byte comparison BEFORE advancing
                // either cursor. A short remaining budget is never a bad file.
                if self.remaining == 0
                    || self.seen.len() - initial >= COPIES
                    || self.budget.checks < 2
                    || self.budget.bytes < 2 * osu_stable::MAX_REPLAY_BYTES
                    || headers < loose::MAX_HEADER
                {
                    break;
                }
                if let Some(candidate) = self.comparing.take() {
                    self.compare(candidate)?;
                } else if self.exporting {
                    match self.exports.step(&catalog, &mut headers) {
                        loose::Entry::File(export) => self.export(&db, &export, lazer)?,
                        loose::Entry::Failed => self.snapshot.partial = true,
                        loose::Entry::Skipped => (),
                        loose::Entry::End => self.exporting = false,
                    }
                } else if self.history.done {
                    break;
                } else {
                    self.history_step(&db, lazer)?;
                }
            }
        }
        let ready = self
            .snapshot
            .maps(&catalog, &self.favorites, MAP_BYTES, cancel)?;
        let pending = self.snapshot.rows.split_off(ready);
        let rows = std::mem::replace(&mut self.snapshot.rows, pending);
        self.snapshot.indexing = self.comparing.is_some()
            || self.exporting
            || !self.history.done
            || !self.snapshot.rows.is_empty();
        check_cancel(cancel)?;
        Ok(RecordingInventory {
            rows,
            indexing: self.snapshot.indexing,
            partial: self.snapshot.partial,
            unavailable: self.snapshot.unavailable,
            unavailable_installations: self.snapshot.unavailable_installations.clone(),
            revision: self.snapshot.revision.clone(),
            favorite_count: self.snapshot.favorite_count,
        })
    }

    /// Atomically replace playback grants after successful delivery preparation.
    ///
    /// # Errors
    /// Incomplete, cancelled or stale traversals cannot replace current permissions.
    pub fn publish(self, profile: &Profile, cancel: &AtomicBool) -> Result<(), Error> {
        if self.snapshot.indexing {
            return Err(Error::Busy);
        }
        self.current(profile, cancel)?;
        let mut grants = profile.recording_grants.lock().map_err(|_| Error::Busy)?;
        check_cancel(cancel)?;
        let old = std::mem::replace(&mut *grants, self.grants);
        drop(grants);
        drop(old);
        Ok(())
    }

    fn export(
        &mut self,
        db: &Connection,
        export: &loose::Export,
        lazer: bool,
    ) -> Result<(), Error> {
        let Some(index) = self.sources.iter().position(|s| {
            s.kind == export.attempt.source && Path::new(&s.root) == export.root && s.available()
        }) else {
            self.snapshot.unavailable = true;
            return Ok(());
        };
        let Some((path, bytes)) = export.open_verified(&mut self.budget) else {
            self.snapshot.partial = true;
            return Ok(());
        };
        if self.seen.contains(&path) {
            return Ok(());
        }
        self.record(index, path, bytes, "exports", || {
            search::project_export(db, &export.attempt, lazer)
        })
    }

    // One keyset read, source probe or file per step. Preserve aliases and all
    // remaining locations even when a batch ends in the middle of one score.
    fn history_step(&mut self, db: &Connection, lazer: bool) -> Result<(), Error> {
        let h = &mut self.history;
        let Some(score) = &h.score else {
            let next: Option<(i64, String)> = db
                .prepare_cached(
                    "SELECT rowid,data FROM scores WHERE rowid>?1 ORDER BY rowid LIMIT 1",
                )
                .map_err(sql)?
                .query_row([h.last], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()
                .map_err(sql)?;
            let Some((id, data)) = next else {
                h.done = true;
                return Ok(());
            };
            h.last = id;
            let mut score: Score = serde_json::from_str(&data)
                .map_err(|_| Error::Operation("Invalid score history".into()))?;
            if score.source == "lazer" && !h.locations {
                self.snapshot.unavailable = true;
                return Ok(());
            }
            if score.map_hash.len() == 64 {
                Profile::project_revisions(db, std::slice::from_mut(&mut score))?;
            }
            if score.mode <= 3 && osu_source::revision_md5(&score.map_hash).is_some() {
                h.score = Some(score);
                h.source = 0;
            }
            return Ok(());
        };
        if let Some(file) = h.files.pop() {
            if self.seen.contains(&file) {
                return Ok(());
            }
            let Ok(bytes) = self.budget.read(&file) else {
                self.snapshot.partial = true;
                return Ok(());
            };
            if osu_replay::sections(&bytes)
                .is_ok_and(|s| s.frames.len() >= 13 && search::matches_header(s.header, score))
            {
                let score = score.clone();
                let index = h.active[h.source - 1];
                self.record(index, file, bytes, "history", || {
                    ReplayAttempt::from_score(db, score, lazer)
                })?;
            } else {
                self.snapshot.partial = true;
            }
        } else if let Some(&index) = h.active.get(h.source) {
            h.source += 1;
            let source = &self.sources[index];
            if source.kind == score.source {
                h.files = installed_files(db, score, source).map_err(sql)?;
            }
        } else {
            h.score = None;
        }
        Ok(())
    }

    fn record(
        &mut self,
        index: usize,
        path: PathBuf,
        bytes: Vec<u8>,
        origin: &'static str,
        attempt: impl FnOnce() -> Result<ReplayAttempt, Error>,
    ) -> Result<(), Error> {
        let source = &self.sources[index];
        let installation = source.id();
        let mut hasher = Sha256::new();
        hasher.update(installation.as_bytes());
        hasher.update(path.as_os_str().as_encoded_bytes());
        let id = format!("{:x}", hasher.finalize());
        let key = digest(&bytes);
        let copy = RecordingCopy {
            id: id.clone(),
            source: source.kind.clone(),
            installation: label(source, index),
            origin,
            filename: path
                .file_name()
                .and_then(|name| name.to_str())
                .map(str::to_owned),
        };
        let candidate = Candidate {
            key,
            copy,
            grant: Grant {
                installation,
                file: path,
            },
            bytes,
            attempt: display(attempt()?),
            after: None,
        };
        if self.grants.contains_key(&candidate.key) {
            self.comparing = Some(candidate);
            Ok(())
        } else {
            self.accept(candidate)
        }
    }

    // A changed sibling does not disqualify the next representative. Resume
    // from its opaque ID on the next step, including across read budgets.
    fn compare(&mut self, mut candidate: Candidate) -> Result<(), Error> {
        let start = candidate.after.as_ref().map_or(Unbounded, Excluded);
        let group = &self.grants[&candidate.key];
        let Some((id, grant)) = group.range::<String, _>((start, Unbounded)).next() else {
            self.snapshot.partial = true;
            return Ok(());
        };
        if grant
            .path(&self.sources)
            .and_then(|path| self.budget.read(&path).ok())
            .is_some_and(|bytes| bytes == candidate.bytes)
        {
            return self.accept(candidate);
        }
        self.snapshot.partial = true;
        candidate.after = Some(id.clone());
        self.comparing = Some(candidate);
        Ok(())
    }

    fn accept(&mut self, candidate: Candidate) -> Result<(), Error> {
        let Candidate {
            key,
            copy,
            grant,
            attempt,
            ..
        } = candidate;
        let id = copy.id.clone();
        let size = serde_json::to_vec(&copy)
            .map_err(|_| Error::Unmanaged)?
            .len();
        if let Some(&row) = self.groups.get(&key) {
            self.remaining = self.remaining.saturating_sub(size + 1);
            self.snapshot.rows[row].copies.push(copy);
        } else {
            let recording = Recording {
                key: key.clone(),
                attempt,
                copies: vec![copy],
                map_available: None,
                map_installation: None,
                favorite: false,
            };
            let size = serde_json::to_vec(&recording)
                .map_err(|_| Error::Unmanaged)?
                .len();
            self.remaining = self.remaining.saturating_sub(size + 1);
            self.groups.insert(key.clone(), self.snapshot.rows.len());
            self.snapshot.rows.push(recording);
        }
        self.seen.insert(grant.file.clone());
        self.grants.entry(key).or_default().insert(id, grant);
        Ok(())
    }
}
