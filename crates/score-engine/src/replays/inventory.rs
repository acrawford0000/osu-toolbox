//! Physical occurrences before Replay Viewer search suppression.
mod favorites;
mod lists;
pub use lists::{RecordingListEdit, RecordingLists};
#[cfg(test)]
mod tests;

use super::{ReadBudget, ReplayAttempt, installed_files, loose, search, within};
use crate::{Error, GameSource, Profile, catalog, collections::sql, library::Score, maps, sources};
use rusqlite::Connection;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

mod scan;
pub use scan::RecordingScan;

/// A bounded batch. Merge matching keys across batches before paging.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingInventory {
    /// Verified recordings and their physical locations.
    pub rows: Vec<Recording>,
    /// Some files could not be verified.
    pub partial: bool,
    /// More discovery or map verification remains, even if this batch is empty.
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
    /// Byte-identical occurrences verified in this batch.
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

pub(crate) type RecordingGrants = HashMap<String, BTreeMap<String, Grant>>;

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
        let mut budget = ReadBudget::default();
        let copies: Vec<_> = self
            .recording_grants
            .lock()
            .map_err(|_| Error::Busy)?
            .get(key)
            .into_iter()
            .flat_map(|group| group.values())
            .take(budget.checks)
            .cloned()
            .collect();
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

impl RecordingInventory {
    fn maps(
        &mut self,
        db: &Connection,
        favorites: &HashSet<String>,
        mut remaining: u64,
        cancel: &AtomicBool,
    ) -> Result<usize, Error> {
        let mut maps: HashMap<&str, (bool, Option<String>)> = HashMap::new();
        let roots = maps::media_roots(db)?;
        let owners = map_labels(&sources::list(db)?);
        let mut origins = db
            .prepare_cached(
                "SELECT DISTINCT root FROM beatmap_files WHERE hash=?1 AND present=1 LIMIT 2",
            )
            .map_err(sql)?;
        for (i, row) in self.rows.iter_mut().enumerate() {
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
                    Err(_) if remaining == 0 && i > 0 => return Ok(i),
                    Err(_) if remaining == 0 => self.partial = true,
                    Err(error) => return Err(error.into()),
                }
            } else if i > 0 {
                return Ok(i);
            } else {
                self.partial = true;
            }
        }
        Ok(self.rows.len())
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
