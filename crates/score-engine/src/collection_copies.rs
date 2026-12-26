//! Ordered, read-only game snapshots and durable Toolbox collections.
//!
//! Each local save retains the preceding immutable version in a dedicated
//! database. Catalog refresh and installation removal cannot erase history.
//!
//! ```
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let sandbox = tempfile::tempdir()?;
//! let profile = score_engine::Profile::open(sandbox.path())?;
//! assert!(profile.collection_copies()?.is_empty());
//! assert!(profile.collection_maps(&[], "")?.is_empty());
//! for list in profile.collections()? {
//!     let page = profile.collection_page(&list.id, &list.revision, 0, 100)?;
//!     assert!(page.hashes.len() <= 100);
//! }
//! # Ok(()) }
//! ```
pub mod exchange;
mod store;

use crate::{
    Error, Profile, catalog,
    collections::{origin, sql},
    sources,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::collections::HashSet;

const MAX_ENTRIES: u32 = 100_000;
const SOURCE_CHANGED: &str = "Collection source changed. Refresh and preview again.";

/// A window onto the exact ordered memberships, including repeats and missing files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    /// Occurrence count before paging.
    pub total: u32,
    /// Original, unabridged game name.
    pub name: String,
    /// Opaque installation ID.
    pub source: String,
    /// Display label at the time of import.
    pub origin: String,
    /// Lowercase MD5s, including duplicate occurrences.
    pub hashes: Vec<String>,
}

/// One exact difficulty in a saved sequence, if installed.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Map {
    /// Metadata from the authorized catalog.
    #[serde(flatten)]
    pub beatmap: catalog::Beatmap,
    /// Opaque installation-scoped set identity, absent for ambiguous or loose files.
    pub set_key: Option<String>,
}

/// A local version's metadata, including the original game reference.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Version {
    /// Stable Toolbox copy ID.
    pub id: String,
    /// Monotonic per-copy sequence number, starting at one.
    pub version: u32,
    /// Local display name at this version.
    pub name: String,
    /// Number of occurrences, including duplicates.
    pub count: u32,
    /// Unix time in milliseconds. Always order history by version.
    pub saved_at: i64,
    /// Original opaque installation ID.
    pub source: String,
    /// Original installation and collection label, retained offline.
    pub origin: String,
    /// Original game collection ID.
    pub collection: String,
    /// Game snapshot revision at creation.
    pub revision: String,
}

/// A verified version and its complete occurrence sequence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Copy {
    /// Version and provenance.
    pub version: Version,
    /// Ordered exact revisions, including repeats and unresolved hashes.
    pub hashes: Vec<String>,
}

fn game_page(
    db: &Connection,
    id: &str,
    revision: &str,
    offset: u32,
    limit: u32,
) -> Result<Page, Error> {
    if osu_source::revision_md5(id).is_none() || osu_source::revision_md5(revision).is_none() {
        return Err(Error::Operation("Invalid collection".into()));
    }
    let (name, source, ordinal, total): (String, String, u32, u32) = db
        .query_row(
            "SELECT name,source,ordinal,(SELECT coalesce(max(position)+1,0) FROM collection_entries WHERE list=?1)
         FROM game_collections WHERE id=?1 AND revision=?2",
            params![id, revision],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()
        .map_err(sql)?
        .ok_or_else(|| Error::Operation(SOURCE_CHANGED.into()))?;
    if total > MAX_ENTRIES || offset > total || name.len() > 16 * 1024 {
        return Err(Error::Operation(
            "Collection exceeds the editor limit or has an invalid offset".into(),
        ));
    }
    let grants = sources::list(db)?;
    let (index, grant) = grants
        .iter()
        .enumerate()
        .find(|(_, grant)| grant.id() == source)
        .ok_or(Error::Unmanaged)?;
    let end = total.min(offset.saturating_add(limit));
    let mut stmt = db
        .prepare(
            "SELECT position,lower(hex(hash)) FROM collection_entries
        WHERE list=?1 AND position>=?2 AND position<?3 ORDER BY position",
        )
        .map_err(sql)?;
    let hashes = stmt
        .query_map(params![id, offset, end], |row| {
            Ok((row.get::<_, u32>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(sql)?
        .zip(offset..end)
        .map(|(row, expected)| {
            let (position, hash) = row.map_err(sql)?;
            if position != expected || osu_source::revision_md5(&hash).is_none() {
                return Err(Error::Unmanaged);
            }
            Ok(hash)
        })
        .collect::<Result<Vec<_>, Error>>()?;
    if hashes.len() != (end - offset) as usize {
        return Err(Error::Unmanaged);
    }
    Ok(Page {
        total,
        name,
        source,
        origin: origin(&grant.kind, index, ordinal),
        hashes,
    })
}

impl Profile {
    /// Page through occurrences in a committed game collection.
    ///
    /// # Errors
    /// Rejects stale revisions, invalid positions, pages outside 1–500 entries,
    /// lists exceeding 100,000 entries, and unavailable or damaged snapshots.
    pub fn collection_page(
        &self,
        id: &str,
        revision: &str,
        offset: u32,
        limit: u32,
    ) -> Result<Page, Error> {
        if !(1..=500).contains(&limit) {
            return Err(Error::Operation("Invalid collection page size".into()));
        }
        self.check_folders()?;
        game_page(&self.read_published(false)?, id, revision, offset, limit)
    }

    /// Resolve distinct installed revisions in first occurrence order.
    /// Prefer the collection's installation when selecting a set. A revision
    /// in several other installations never infers a preferred installation.
    /// Missing references are absent from this metadata response only.
    ///
    /// # Errors
    /// Rejects more than 100 hashes, malformed MD5s and storage errors.
    pub fn collection_maps(
        &self,
        hashes: &[String],
        installation: &str,
    ) -> Result<Vec<Map>, Error> {
        if installation.len() > 128
            || hashes.len() > 100
            || hashes.iter().any(|hash| hash.len() != 32)
        {
            return Err(Error::Operation("Invalid collection lookup".into()));
        }
        self.check_folders()?;
        let db = self.read_published(false)?;
        if hashes.is_empty() || !db.table_exists(None, "catalog_roots").map_err(sql)? {
            return Ok(Vec::new());
        }
        let mut seen = HashSet::with_capacity(hashes.len());
        let mut maps = Vec::with_capacity(hashes.len());
        for hash in hashes {
            let hash = catalog::query::revision(hash)?;
            if !seen.insert(hash.clone()) {
                continue;
            }
            if let Some(beatmap) = catalog::query::lookup(&db, &hash)? {
                let preferred = beatmap
                    .installations
                    .iter()
                    .find(|id| id.as_str() == installation)
                    .or(match beatmap.installations.as_slice() {
                        [only] => Some(only),
                        _ => None,
                    });
                let set_key = if let Some(source) = preferred {
                    catalog::atlas::set_context(&db, &hash, source)?
                        .map(|(id, key)| format!("{id}:{key}"))
                } else {
                    None
                };
                maps.push(Map { beatmap, set_key });
            }
        }
        Ok(maps)
    }
}
