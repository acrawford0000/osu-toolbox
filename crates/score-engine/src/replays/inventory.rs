//! Physical occurrences before Replay Viewer search suppression.
mod favorites;
#[cfg(test)]
mod tests;

use super::{ReadBudget, ReplayAttempt, installed_files, loose, search, within};
use crate::{Error, GameSource, Profile, catalog, collections::sql, library::Score, maps, sources};
use rusqlite::Connection;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

const MAX_ROWS: usize = 4096;
const MAX_COPIES: usize = 8192;
const MAX_HISTORY: usize = 50_000;
const RESPONSE_BYTES: usize = 8 << 20;

/// Bounded local snapshot with one row per exact byte sequence.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingInventory {
    /// Verified recordings and their physical locations.
    pub rows: Vec<Recording>,
    /// A bound was reached or some files failed verification.
    pub partial: bool,
    /// Export directory discovery is running. Poll again before replacing the prior snapshot.
    pub indexing: bool,
    /// At least one installation is offline, stale or incomplete.
    pub unavailable: bool,
    /// Recognizable installation labels for disconnected or stale sources.
    pub unavailable_installations: Vec<String>,
    /// Shared favorite version for conditional writes.
    pub revision: String,
    /// Includes favorites whose storage is currently disconnected.
    pub favorite_count: usize,
}

/// One file content identity independent of the source installation and filename.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recording {
    /// SHA-256 of the complete recording including frames and trailers.
    pub key: String,
    /// Display metadata. Use a copy ID and key to open a specific file.
    pub attempt: ReplayAttempt,
    /// All byte-identical occurrences verified during this scan.
    pub copies: Vec<RecordingCopy>,
    /// Live bytes for this exact revision. Unknown when the map budget ran out.
    pub map_available: Option<bool>,
    /// Installation owning the verified map, when the catalog identifies exactly one.
    pub map_installation: Option<String>,
    /// Shared Toolbox favorite, independent of the number of copies.
    pub favorite: bool,
}

/// Provenance without a root, path or filesystem capability supplied by the caller.
#[derive(Debug, Serialize)]
pub struct RecordingCopy {
    /// Opaque installation and file selector.
    pub id: String,
    /// Client storage layout, stable or lazer.
    pub source: String,
    /// Client and one-based installation number in Settings order.
    pub installation: String,
    /// Indexed history or loose exports.
    pub origin: &'static str,
    /// Basename only, when available.
    pub filename: Option<String>,
}

// Native, short-lived selectors. Never reconstruct a path from IPC input.
#[derive(Clone)]
pub(crate) struct Grant {
    installation: String,
    file: PathBuf,
}

pub(crate) type RecordingGrants = HashMap<String, HashMap<String, Grant>>;

fn valid_digest(key: &str) -> bool {
    key.len() == 64
        && key
            .bytes()
            .all(|ch| ch.is_ascii_hexdigit() && !ch.is_ascii_uppercase())
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn label(source: &GameSource, index: usize) -> String {
    let client = if source.kind == "stable" {
        "Stable"
    } else {
        "Lazer"
    };
    format!("{client} {}", index + 1)
}

impl Grant {
    fn path(&self, sources: &[GameSource]) -> Option<PathBuf> {
        let source = sources
            .iter()
            .find(|source| source.id() == self.installation)?;
        let root = Path::new(&source.root);
        if !source.available() {
            return None;
        }
        within(root, &self.file)
    }

    fn read(
        &self,
        profile: &Profile,
        sources: &[GameSource],
        key: &str,
        budget: &mut ReadBudget,
    ) -> Result<Option<Vec<u8>>, Error> {
        let Some(path) = self.path(sources) else {
            return Ok(None);
        };
        let Ok(bytes) = budget.read(&path) else {
            return Ok(None);
        };
        if digest(&bytes) != key || self.path(&profile.sources()?).as_ref() != Some(&path) {
            return Ok(None);
        }
        Ok(Some(bytes))
    }
}

impl Profile {
    /// Inventory registered exports and indexed stable and lazer recordings.
    /// Call [Profile::refresh_replay_search] before an explicit folder refresh.
    ///
    /// # Examples
    /// ```
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let home = tempfile::tempdir()?;
    /// let profile = score_engine::Profile::open(home.path())?;
    /// let page = profile.recording_inventory(&false.into())?;
    /// assert!(page.rows.is_empty());
    /// # Ok(()) }
    /// ```
    ///
    /// # Errors
    /// Returns an error for invalid grants, unreadable local stores or cancellation.
    pub fn recording_inventory(&self, cancel: &AtomicBool) -> Result<RecordingInventory, Error> {
        check_cancel(cancel)?;
        self.check_folders()?;
        let mut reader = self.music_reader()?;
        let db = reader.transaction().map_err(sql)?;
        let sources = sources::list(&db)?;
        let exports = self.replay_exports(&sources)?;
        let (favorites, revision) = favorites::read(self)?;
        let snapshot = RecordingInventory {
            rows: Vec::new(),
            partial: exports.incomplete,
            indexing: exports.indexing,
            unavailable: exports.unavailable,
            unavailable_installations: exports
                .offline
                .iter()
                .map(|&index| label(&sources[index], index))
                .collect(),
            revision,
            favorite_count: favorites.len(),
        };
        if snapshot.indexing {
            return Ok(snapshot);
        }
        let mut scan = Scan {
            sources: &sources,
            cancel,
            budget: ReadBudget {
                bytes: 512 << 20,
                checks: MAX_COPIES * 2,
            },
            remaining: RESPONSE_BYTES,
            seen: HashSet::new(),
            groups: HashMap::new(),
            grants: HashMap::new(),
            snapshot,
        };
        let lazer = crate::calculators::selected(&db) == "lazer";
        scan.exports(&db, &exports.rows, lazer)?;
        scan.history(&db, lazer)?;
        scan.snapshot
            .maps(&self.read_published(false)?, &favorites, 256 << 20, cancel)?;
        check_cancel(cancel)?;
        self.check_folders()?;
        if self.sources()? != sources {
            return Err(Error::Busy);
        }
        *self.recording_grants.lock().map_err(|_| Error::Busy)? = scan.grants;
        Ok(scan.snapshot)
    }

    /// Recheck the installation grant and content of just the selected occurrence.
    /// Missing, replaced and revoked copies return `None` even if a sibling survives.
    ///
    /// # Errors
    /// Returns an error for a busy profile or an unreadable grant registry.
    pub fn open_recording(&self, key: &str, id: &str) -> Result<Option<Vec<u8>>, Error> {
        if !valid_digest(key) || !valid_digest(id) {
            return Ok(None);
        }
        let grant = self
            .recording_grants
            .lock()
            .map_err(|_| Error::Busy)?
            .get(key)
            .and_then(|group| group.get(id))
            .cloned();
        let Some(grant) = grant else { return Ok(None) };
        grant.read(self, &self.sources()?, key, &mut ReadBudget::default())
    }

    fn has_recording(&self, key: &str) -> Result<bool, Error> {
        let sources = self.sources()?;
        let copies: Vec<_> = self
            .recording_grants
            .lock()
            .map_err(|_| Error::Busy)?
            .get(key)
            .into_iter()
            .flat_map(|group| group.values().cloned())
            .collect();
        let mut budget = ReadBudget::default();
        for copy in copies {
            if budget.exhausted() {
                break;
            }
            if copy.read(self, &sources, key, &mut budget)?.is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

fn check_cancel(cancel: &AtomicBool) -> Result<(), Error> {
    if cancel.load(Ordering::Relaxed) {
        return Err(Error::Operation("Recording scan cancelled".into()));
    }
    Ok(())
}

struct Scan<'a> {
    sources: &'a [GameSource],
    cancel: &'a AtomicBool,
    budget: ReadBudget,
    remaining: usize,
    seen: HashSet<PathBuf>,
    groups: HashMap<String, usize>,
    grants: RecordingGrants,
    snapshot: RecordingInventory,
}

impl Scan<'_> {
    fn full(&mut self) -> Result<bool, Error> {
        check_cancel(self.cancel)?;
        let full = self.snapshot.rows.len() == MAX_ROWS
            || self.seen.len() == MAX_COPIES
            || self.remaining == 0
            || self.budget.exhausted();
        self.snapshot.partial |= full;
        Ok(full)
    }

    fn exports(
        &mut self,
        db: &Connection,
        rows: &[loose::Export],
        lazer: bool,
    ) -> Result<(), Error> {
        for export in rows {
            if self.full()? {
                break;
            }
            let Some(index) = self.sources.iter().position(|s| {
                s.kind == export.attempt.source
                    && Path::new(&s.root) == export.root
                    && s.available()
            }) else {
                self.snapshot.unavailable = true;
                continue;
            };
            let Some((path, bytes)) = export.open_verified(&mut self.budget) else {
                self.snapshot.partial = true;
                continue;
            };
            self.record(index, path, &bytes, "exports", || {
                search::project_export(db, &export.attempt, lazer)
            })?;
        }
        Ok(())
    }

    fn history(&mut self, db: &Connection, lazer: bool) -> Result<(), Error> {
        let mut active = Vec::new();
        for (index, source) in self.sources.iter().enumerate() {
            check_cancel(self.cancel)?;
            if search::stale_source(db, source) {
                self.snapshot.unavailable = true;
                let name = label(source, index);
                if !self.snapshot.unavailable_installations.contains(&name) {
                    self.snapshot.unavailable_installations.push(name);
                }
            }
            if source.available() {
                active.push((index, source));
            }
        }
        if active.is_empty() || self.full()? {
            return Ok(());
        }
        // Include aliases. Two clients can have different frame payloads for
        // the same play and one history entry can exist on several installs.
        let have_locations: bool = db.query_row(
            "SELECT count(*)=2 FROM sqlite_schema WHERE type='table' AND name IN ('replay_files','replay_locations')",
            [], |row| row.get(0)
        ).map_err(sql)?;
        let mut statement = db.prepare(
            "SELECT data FROM scores ORDER BY json_extract(data,'$.date') COLLATE BINARY DESC,id LIMIT ?1"
        ).map_err(sql)?;
        let mut rows = statement.query([MAX_HISTORY as i64 + 1]).map_err(sql)?;
        let mut probes = MAX_HISTORY;
        let mut records = 0;
        while let Some(row) = rows.next().map_err(sql)? {
            if self.full()? || probes == 0 || records == MAX_HISTORY {
                self.snapshot.partial = true;
                break;
            }
            records += 1;
            let mut score: Score = serde_json::from_str(
                row.get_ref(0)
                    .map_err(sql)?
                    .as_str()
                    .map_err(|_| Error::Operation("Invalid score history".into()))?,
            )
            .map_err(|_| Error::Operation("Invalid score history".into()))?;
            if score.source == "lazer" && !have_locations {
                self.snapshot.unavailable = true;
                continue;
            }
            if score.map_hash.len() == 64 {
                Profile::project_revisions(db, std::slice::from_mut(&mut score))?;
            }
            if score.mode > 3 || osu_source::revision_md5(&score.map_hash).is_none() {
                continue;
            }
            for &(index, source) in active.iter().filter(|(_, s)| s.kind == score.source) {
                if probes == 0 {
                    self.snapshot.partial = true;
                    return Ok(());
                }
                probes -= 1;
                for file in installed_files(db, &score, source).map_err(sql)? {
                    if self.full()? {
                        return Ok(());
                    }
                    if self.seen.contains(&file) {
                        continue;
                    }
                    let Ok(bytes) = self.budget.read(&file) else {
                        self.snapshot.partial = true;
                        continue;
                    };
                    if osu_replay::sections(&bytes).is_ok_and(|s| {
                        s.frames.len() >= 13 && search::matches_header(s.header, &score)
                    }) {
                        self.record(index, file, &bytes, "history", || {
                            ReplayAttempt::from_score(db, score.clone(), lazer)
                        })?;
                    } else {
                        self.snapshot.partial = true;
                    }
                }
            }
        }
        Ok(())
    }

    fn record(
        &mut self,
        index: usize,
        path: PathBuf,
        bytes: &[u8],
        origin: &'static str,
        attempt: impl FnOnce() -> Result<ReplayAttempt, Error>,
    ) -> Result<(), Error> {
        let source = &self.sources[index];
        let installation = source.id();
        let mut hasher = Sha256::new();
        hasher.update(installation.as_bytes());
        hasher.update(path.as_os_str().as_encoded_bytes());
        let id = format!("{:x}", hasher.finalize());
        let key = digest(bytes);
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
        let size = serde_json::to_vec(&copy)
            .map_err(|_| Error::Unmanaged)?
            .len();
        if let Some(&row) = self.groups.get(&key) {
            // Digest equality only nominates candidates. Reopen an authorized
            // representative to compare full payloads without keeping them all in RAM.
            let same = self.grants[&key]
                .values()
                .filter_map(|grant| grant.path(self.sources))
                .find_map(|path| self.budget.read(&path).ok())
                .is_some_and(|other| other == bytes);
            if !same {
                self.snapshot.partial = true;
                return Ok(());
            }
            if !self.reserve(size + 1) {
                return Ok(());
            }
            self.snapshot.rows[row].copies.push(copy);
        } else {
            let recording = Recording {
                key: key.clone(),
                attempt: attempt()?,
                copies: vec![copy],
                map_available: None,
                map_installation: None,
                favorite: false,
            };
            let size = serde_json::to_vec(&recording)
                .map_err(|_| Error::Unmanaged)?
                .len();
            if !self.reserve(size + 1) {
                return Ok(());
            }
            self.groups.insert(key.clone(), self.snapshot.rows.len());
            self.snapshot.rows.push(recording);
        }
        self.seen.insert(path.clone());
        self.grants.entry(key).or_default().insert(
            id,
            Grant {
                installation,
                file: path,
            },
        );
        Ok(())
    }

    fn reserve(&mut self, size: usize) -> bool {
        if let Some(left) = self.remaining.checked_sub(size) {
            self.remaining = left;
            true
        } else {
            self.snapshot.partial = true;
            self.remaining = 0;
            false
        }
    }
}

impl RecordingInventory {
    fn maps(
        &mut self,
        db: &Connection,
        favorites: &HashSet<String>,
        mut remaining: u64,
        cancel: &AtomicBool,
    ) -> Result<(), Error> {
        let mut maps: HashMap<&str, (bool, Option<String>)> = HashMap::new();
        let roots = maps::media_roots(db)?;
        let owners = map_labels(&sources::list(db)?);
        let mut origins = db
            .prepare_cached(
                "SELECT DISTINCT root FROM beatmap_files WHERE hash=?1 AND present=1 LIMIT 2",
            )
            .map_err(sql)?;
        for row in &mut self.rows {
            check_cancel(cancel)?;
            row.favorite = favorites.contains(&row.key);
            row.map_available = None;
            row.map_installation = None;
            let hash = &row.attempt.hash;
            if let Some((available, installation)) = maps.get(hash.as_str()) {
                row.map_available = Some(*available);
                row.map_installation.clone_from(installation);
            } else if remaining > 0 {
                match catalog::query::read_md5(db, &roots, hash, Some(&mut remaining)) {
                    Ok(bytes) => {
                        row.map_available = Some(bytes.is_some());
                        if bytes.is_some() {
                            // A root is attributable only when every indexed copy shares it.
                            // Multiple catalog roots can include stale files. Avoid implying
                            // that a recording's installation supplied the verified map.
                            let mut candidates = origins.query([hash]).map_err(sql)?;
                            if let Some(root) = candidates.next().map_err(sql)? {
                                let root: String = root.get(0).map_err(sql)?;
                                if candidates.next().map_err(sql)?.is_none() {
                                    row.map_installation =
                                        owners.get(Path::new(&root)).cloned().flatten();
                                }
                            }
                        }
                        maps.insert(hash, (bytes.is_some(), row.map_installation.clone()));
                    }
                    Err(_) if remaining == 0 => self.partial = true,
                    Err(error) => return Err(error.into()),
                }
            } else {
                self.partial = true;
            }
        }
        Ok(())
    }
}

fn map_labels(sources: &[GameSource]) -> HashMap<PathBuf, Option<String>> {
    let mut owners = HashMap::new();
    for (index, source) in sources
        .iter()
        .enumerate()
        .filter(|(_, source)| source.available())
    {
        let folder = if source.kind == "stable" {
            "Songs"
        } else {
            "files"
        };
        let root = Path::new(&source.root).join(folder);
        let name = label(source, index);
        let roots = std::iter::once(root).chain(source.songs.as_deref().map(PathBuf::from));
        for root in roots {
            // Bind both registry and canonical spellings once per installation.
            // Shared Songs folders cannot be attributed to one installation.
            for path in osu_media::directory(&root).into_iter().chain([root]) {
                let owner = owners.entry(path).or_insert_with(|| Some(name.clone()));
                if owner.as_ref() != Some(&name) {
                    *owner = None;
                }
            }
        }
    }
    owners
}
