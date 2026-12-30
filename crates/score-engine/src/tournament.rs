//! Read-only tournament pool resolution and exact-difficulty export.
//!
//! ```no_run
//! # fn check(profile: &score_engine::Profile, installation: &str) -> Result<(), score_engine::Error> {
//! use score_engine::tournament::PoolStatus;
//! for map in profile.tournament_maps(installation, &[123])? {
//!     if map.status == PoolStatus::Ready {
//!         let bytes = profile.tournament_osz(installation, map.beatmap_id, &map.revision)?;
//!         assert!(!bytes.is_empty());
//!     }
//! }
//! # Ok(()) }
//! ```

mod package;
mod sets;
pub use sets::{PoolExportError, PoolSets};

use crate::{Error, GameSource, Profile, collections::sql, maps::LocalMap, sources};
use osu_db::{CollectionList, collection::Collection};
use rusqlite::{Connection, params};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    io::Read,
    path::{Path, PathBuf},
};

const MAX_POOL: usize = 32;
const READ_LIMIT: usize = 128 << 20;
const REFRESH: &str = "Refresh the beatmap library for this installation and retry.";
const CHANGED: &str = "The selected difficulty is unavailable or changed. Check the pool again.";

/// Availability in one approved installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PoolStatus {
    /// A single exact revision and its local audio are installed.
    Ready,
    /// No verified installed difficulty matched the supplied ID.
    Missing,
    /// The installation contains competing revisions or sets.
    Ambiguous,
    /// The verified difficulty lacks an available audio file.
    MissingAudio,
}

/// A path-free lookup result. Only ready and missing-audio rows carry metadata.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PoolMap {
    /// Requested online difficulty.
    pub beatmap_id: u32,
    /// Installation-specific result.
    pub status: PoolStatus,
    /// Preferred local title.
    pub title: String,
    /// Preferred local artist.
    pub artist: String,
    /// Version of the selected difficulty.
    pub difficulty: String,
    /// Lowercase MD5 of the exact difficulty, empty for unresolved IDs.
    pub revision: String,
    /// Native ruleset from standard (0) to mania (3), zero if unresolved.
    pub ruleset_id: u8,
}

struct Match {
    row: PoolMap,
    set: String,
}

impl Match {
    fn unresolved(beatmap_id: u32, status: PoolStatus) -> Self {
        Self {
            row: PoolMap {
                beatmap_id,
                status,
                title: String::new(),
                artist: String::new(),
                difficulty: String::new(),
                revision: String::new(),
                ruleset_id: 0,
            },
            set: String::new(),
        }
    }
}

fn grant(profile: &Profile, installation: &str) -> Result<GameSource, Error> {
    profile
        .sources()?
        .into_iter()
        .find(|source| source.id() == installation && source.available())
        .ok_or_else(|| Error::Operation("Choose an available game installation.".into()))
}

fn installed_root(source: &GameSource, root: &Path) -> bool {
    let base = Path::new(&source.root);
    if source.kind == "lazer" {
        root == base.join("files") && osu_media::pinned_directory(root)
    } else {
        [
            Some(base.join("Songs")),
            source.songs.as_ref().map(PathBuf::from),
        ]
        .into_iter()
        .flatten()
        .any(|path| {
            osu_media::pinned_directory(&path)
                && osu_media::directory(&path).as_deref() == Some(root)
        })
    }
}

// Check the same signature as the shared player without loading up to 32 tracks.
fn available_audio(root: &Path, file: &Path) -> Option<bool> {
    let path = osu_media::safe_file(root, file)?;
    let mut file = osu_media::open_file(&path).ok()?;
    // The shared mapset reader supplies media up to 16 MiB each.
    if file.metadata().ok()?.len() > 16 << 20 {
        return Some(false);
    }
    let mut header = [0; 12];
    let count = file.read(&mut header).ok()?;
    Some(crate::is_track(&header[..count]))
}

fn live(
    source: &GameSource,
    map: &LocalMap,
    id: u32,
    remaining: &mut usize,
) -> Result<Option<PoolMap>, Error> {
    let root = Path::new(&map.root);
    let path = Path::new(&map.path);
    if !installed_root(source, root) {
        return Ok(None);
    }
    if *remaining < osu_media::MAX_MAP_BYTES {
        return Err(Error::Operation(
            "Pool verification exceeds the chart read limit.".into(),
        ));
    }
    let Ok((bytes, _)) = osu_media::read_indexed_map(root, path) else {
        return Ok(None);
    };
    *remaining -= bytes.len();
    let Ok(meta) = osu_media::parse(&bytes) else {
        return Ok(None);
    };
    if meta.hash != map.hash || meta.beatmap_id != Some(id) {
        return Ok(None);
    }
    let available = meta.audio.as_deref().is_some_and(|name| {
        package::audio_name(name).is_ok()
            && map
                .audio
                .as_deref()
                .and_then(|file| available_audio(root, Path::new(file)))
                == Some(true)
    });
    Ok(Some(PoolMap {
        beatmap_id: id,
        status: if available {
            PoolStatus::Ready
        } else {
            PoolStatus::MissingAudio
        },
        title: meta.title,
        artist: meta.artist,
        difficulty: meta.difficulty,
        revision: meta.hash,
        ruleset_id: meta.mode,
    }))
}

fn find(
    db: &Connection,
    source: &GameSource,
    id: u32,
    remaining: &mut usize,
) -> Result<Match, Error> {
    let installation = source.id();
    let mut q = db
        .prepare_cached(
            "SELECT b.data,b.hash,b.root,b.path,s.set_key
             FROM catalog_online i JOIN beatmap_files b ON b.hash=i.hash AND b.present=1
             JOIN catalog_roots g ON g.root=b.root AND g.installation=i.installation
             LEFT JOIN catalog_sets s ON s.installation=g.installation AND s.hash=i.hash
             WHERE i.beatmap_id=?1 AND i.installation=?2 LIMIT 5",
        )
        .map_err(sql)?;
    let mut rows = q.query(params![id, installation]).map_err(sql)?;
    let mut selected: Option<Match> = None;
    let mut count = 0;
    while let Some(row) = rows.next().map_err(sql)? {
        count += 1;
        if count > 4 {
            return Ok(Match::unresolved(id, PoolStatus::Ambiguous));
        }
        let data: String = row.get(0).map_err(sql)?;
        if data.len() > 128 << 10 {
            return Err(Error::Unmanaged);
        }
        let map: LocalMap = serde_json::from_str(&data).map_err(|_| Error::Unmanaged)?;
        if map.hash != row.get::<_, String>(1).map_err(sql)?
            || map.root != row.get::<_, String>(2).map_err(sql)?
            || map.path != row.get::<_, String>(3).map_err(sql)?
        {
            return Err(Error::Unmanaged);
        }
        let Some(candidate) = live(source, &map, id, remaining)? else {
            continue;
        };
        let key: Option<String> = row.get(4).map_err(sql)?;
        let Some(key) = key else {
            return Ok(Match::unresolved(id, PoolStatus::Ambiguous));
        };
        let set = if source.kind == "lazer" {
            format!("{installation}.{key}")
        } else {
            key
        };
        if let Some(prior) = &selected {
            if prior.row.revision != candidate.revision || prior.set != set {
                return Ok(Match::unresolved(id, PoolStatus::Ambiguous));
            }
        } else {
            selected = Some(Match {
                row: candidate,
                set,
            });
        }
    }
    Ok(selected.unwrap_or_else(|| Match::unresolved(id, PoolStatus::Missing)))
}

impl Profile {
    fn pool_reader(&self, installation: &str) -> Result<(Connection, GameSource), Error> {
        let source = grant(self, installation)?;
        let db = self.read_published(false)?;
        let commit = sources::checked_value(&db, "catalog_commit")?;
        if !db.table_exists(None, "catalog_online").map_err(sql)?
            || commit.is_none()
            || sources::checked_value(&db, "catalog_online_commit")? != commit
        {
            return Err(Error::Operation(REFRESH.into()));
        }
        Ok((db, source))
    }

    /// Resolve up to 32 online IDs in order, preserving repeated slots.
    /// Refresh the shared library with [Profile::refresh_beatmaps] after an upgrade.
    ///
    /// # Errors
    /// Rejects invalid IDs, stale catalogs, unknown grants and excessive reads.
    pub fn tournament_maps(&self, installation: &str, ids: &[u32]) -> Result<Vec<PoolMap>, Error> {
        if ids.is_empty() || ids.len() > MAX_POOL || ids.contains(&0) {
            return Err(Error::Operation(
                "Choose 1–32 positive difficulty IDs.".into(),
            ));
        }
        let (db, source) = self.pool_reader(installation)?;
        let mut results = HashMap::new();
        let mut remaining = READ_LIMIT;
        let mut maps = Vec::with_capacity(ids.len());
        for &id in ids {
            let item = match results.entry(id) {
                Entry::Occupied(known) => known.into_mut(),
                Entry::Vacant(entry) => entry.insert(find(&db, &source, id, &mut remaining)?.row),
            };
            maps.push(item.clone());
        }
        if source != grant(self, installation)? {
            return Err(Error::Operation(REFRESH.into()));
        }
        Ok(maps)
    }

    /// Revalidate one selected revision and package its original file with local media.
    /// The returned bytes are for a native archive writer only.
    ///
    /// # Errors
    /// Rejects changed or ambiguous revisions, unavailable sets, missing audio,
    /// unsafe references and oversized exports.
    pub fn tournament_osz(
        &self,
        installation: &str,
        id: u32,
        revision: &str,
    ) -> Result<Vec<u8>, Error> {
        let set = self.tournament_files(installation, id, revision)?;
        selected_osz(&set.files, id, revision)
    }

    fn tournament_files(
        &self,
        installation: &str,
        id: u32,
        revision: &str,
    ) -> Result<crate::mapsets::Mapset, Error> {
        if id == 0 {
            return Err(Error::Operation(CHANGED.into()));
        }
        let hash = crate::catalog::query::revision(revision)?;
        let (db, source) = self.pool_reader(installation)?;
        let mut remaining = READ_LIMIT;
        let selected = find(&db, &source, id, &mut remaining)?;
        drop(db);
        if selected.row.status != PoolStatus::Ready || selected.row.revision != hash {
            return Err(Error::Operation(CHANGED.into()));
        }
        let set = crate::mapsets::load(self, installation, &selected.set, || false)
            .map_err(|e| Error::Operation(e.to_string()))?;
        if source != grant(self, installation)? {
            return Err(Error::Operation(REFRESH.into()));
        }
        Ok(set)
    }
}

/// Repackage a single pinned difficulty from a native, bounded mapset snapshot.
/// File names are logical archive entries only. No filesystem or network access.
///
/// # Errors
/// Rejects invalid identities, oversized manifests, unavailable charts or audio,
/// unsafe paths and conflicting filenames.
pub fn selected_osz(
    files: &[crate::mapsets::Asset],
    id: u32,
    revision: &str,
) -> Result<Vec<u8>, Error> {
    let selection = package::select(files, id, revision)?;
    let entries = selection
        .members
        .iter()
        .map(|(name, data)| (name.as_str(), *data));
    Ok(crate::write_osz(std::io::Cursor::new(Vec::new()), entries)?.into_inner())
}

/// Encode a standalone stable collection for the exported revisions in pool order.
///
/// # Errors
/// Rejects invalid names, non-MD5 revisions, empty or oversized pools and encoding errors.
pub fn collection_db(name: &str, hashes: &[String]) -> Result<Vec<u8>, Error> {
    if name.trim().is_empty()
        || name.len() > 256
        || name.contains(char::is_control)
        || hashes.is_empty()
        || hashes.len() > MAX_POOL
    {
        return Err(Error::Operation(
            "Choose a collection name and 1–32 maps.".into(),
        ));
    }
    let mut seen = HashSet::new();
    let mut beatmap_hashes = Vec::new();
    for hash in hashes {
        let revision = crate::catalog::query::revision(hash)?;
        if seen.insert(revision.clone()) {
            beatmap_hashes.push(Some(revision));
        }
    }
    let mut bytes = Vec::new();
    CollectionList {
        version: 20250107,
        collections: vec![Collection {
            name: Some(name.to_owned()),
            beatmap_hashes,
        }],
    }
    .to_writer(&mut bytes)?;
    Ok(bytes)
}
