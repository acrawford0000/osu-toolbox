//! Persist incremental map revisions. All .osu metadata and path validation live in osu-media.

use crate::{library, scan::Session, sources};
pub(crate) use osu_media::safe_file;
use rayon::prelude::*;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct LocalMap {
    pub path: String,
    pub root: String,
    pub hash: String,
    /// Online difficulty ID from the exact file, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beatmap_id: Option<u32>,
    /// Absent on older cached revisions until they are read again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<u8>,
    /// Active Realm set of this verified file in its own installation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lazer_set: Option<String>,
    pub title: String,
    pub artist: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_romanized: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist_romanized: Option<String>,
    pub difficulty: String,
    pub mapper: String,
    pub audio: Option<String>,
    pub background: Option<String>,
}
pub(crate) const FILE_INDEX_VERSION: &str = "maps-5";
pub(crate) const MAX_MAPS: usize = 1_000_000;
const MAX_ENTRIES: usize = 10_000_000;

pub(crate) fn nonblank(value: &str) -> Option<&str> {
    let value = value.trim();
    (!value.is_empty()).then_some(value)
}

pub struct Index {
    pub maps: HashMap<String, Vec<LocalMap>>,
    pub changed: HashSet<String>,
    pub generation: i64,
    pub warnings: Vec<String>,
}
// Private staging retains a self-contained recovery record. Extract its
// identity virtually instead of persisting the same three strings twice.
// Indexed lookups still use SQLite's stored unique path and hash indexes.
const FILES: &str = "CREATE TABLE IF NOT EXISTS beatmap_files(
 path TEXT GENERATED ALWAYS AS (json_extract(data,'$.path')) VIRTUAL NOT NULL UNIQUE,
 root TEXT GENERATED ALWAYS AS (json_extract(data,'$.root')) VIRTUAL NOT NULL,
 stamp TEXT NOT NULL,
 hash TEXT GENERATED ALWAYS AS (json_extract(data,'$.hash')) VIRTUAL NOT NULL,
 data TEXT NOT NULL,present INTEGER NOT NULL)";
pub fn schema(c: &Connection) -> Result<(), String> {
    install_schema(c).map_err(|e| e.to_string())
}
fn install_schema(c: &Connection) -> rusqlite::Result<()> {
    c.execute_batch("CREATE TABLE IF NOT EXISTS verified_revisions(sha TEXT PRIMARY KEY,md5 TEXT NOT NULL) WITHOUT ROWID;
        CREATE TABLE IF NOT EXISTS beatmap_changes(hash TEXT PRIMARY KEY,generation INTEGER NOT NULL);")?;
    c.execute_batch(FILES)?;
    let legacy = || {
        c.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_xinfo('beatmap_files','main') WHERE name='path' AND hidden=0)",[],|r|r.get::<_,bool>(0))
    };
    if legacy()? {
        let guard = if c.is_autocommit() {
            Some(rusqlite::Transaction::new_unchecked(
                c,
                rusqlite::TransactionBehavior::Immediate,
            )?)
        } else {
            None
        };
        if legacy()? {
            compact_files(c)?;
        }
        if let Some(guard) = guard {
            guard.commit()?;
        }
    }
    c.execute_batch("CREATE INDEX IF NOT EXISTS main.beatmaps_hash ON beatmap_files(hash,present)")
}

// Caller owns an IMMEDIATE transaction. Release old pages as we go and
// roll back every prior chunk if any identity changed during the upgrade.
fn compact_files(tx: &Connection) -> rusqlite::Result<()> {
    tx.execute_batch("ALTER TABLE beatmap_files RENAME TO prior_beatmap_files")?;
    tx.execute_batch(FILES)?;
    let mut boundary = tx.prepare(
        "SELECT max(id) FROM
         (SELECT rowid AS id FROM prior_beatmap_files ORDER BY rowid LIMIT 1024)",
    )?;
    while let Some(end) = boundary.query_row([], |row| row.get::<_, Option<i64>>(0))? {
        let inserted = tx.execute(
            "INSERT INTO beatmap_files(rowid,stamp,data,present)
             SELECT rowid,stamp,data,present FROM prior_beatmap_files WHERE rowid<=?1",
            [end],
        )?;
        let mismatch: bool = tx.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM prior_beatmap_files a LEFT JOIN beatmap_files b ON a.rowid=b.rowid
                WHERE a.rowid<=?1 AND
                 (b.path IS NOT a.path OR b.root IS NOT a.root OR b.hash IS NOT a.hash))",
            [end],
            |row| row.get(0),
        )?;
        if mismatch || inserted == 0 {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let removed = tx.execute("DELETE FROM prior_beatmap_files WHERE rowid<=?1", [end])?;
        if removed != inserted {
            return Err(rusqlite::Error::InvalidQuery);
        }
    }
    drop(boundary);
    tx.execute_batch(
        "DROP TABLE prior_beatmap_files;
         CREATE INDEX beatmaps_hash ON beatmap_files(hash,present)",
    )
}

pub(crate) fn parse(root: &Path, file: &Path, bytes: &[u8]) -> Result<LocalMap, String> {
    let map = osu_media::parse(bytes).map_err(|e| e.to_string())?;
    let parent = file.parent().ok_or("missing beatmap folder")?;
    // Keep references even if a mapset is only partially installed. Resolve
    // physical files at use time so a later copy or removal is respected.
    let asset = |name: PathBuf| parent.join(name).into_os_string().into_string().ok();
    Ok(LocalMap {
        path: file.to_str().ok_or("unsupported beatmap filename")?.into(),
        root: root.to_str().ok_or("unsupported beatmap folder")?.into(),
        hash: map.hash,
        beatmap_id: map.beatmap_id,
        mode: Some(map.mode),
        lazer_set: None,
        title: map.title,
        artist: map.artist,
        title_romanized: map.title_romanized,
        artist_romanized: map.artist_romanized,
        difficulty: map.difficulty,
        mapper: map.mapper,
        audio: map.audio.and_then(asset),
        background: map.background.and_then(asset),
    })
}

// Keep each discovered path once, share its root, and retain only the stamp
// needed for incremental checks. Historical paths stay in SQLite.
struct Candidate {
    root: Arc<Path>,
    media: Option<String>,
    prior: Option<Box<Prior>>,
}

impl Candidate {
    fn fingerprint(&self, stamp: &str) -> String {
        match &self.media {
            Some(data) => format!("{FILE_INDEX_VERSION}:{stamp}:revision-1:{data}"),
            None => format!("{FILE_INDEX_VERSION}:{stamp}:"),
        }
    }
}

struct Prior {
    row: i64,
    stamp: String,
    hash: String,
}

fn collect(
    root: &Path,
    files: &mut HashMap<PathBuf, Candidate>,
    visited: &mut usize,
    session: &Session<'_>,
) -> Result<(), String> {
    let shared: Arc<Path> = Arc::from(root);
    let mut dirs = vec![root.to_owned()];
    let incomplete = "Could not finish reading a Songs directory. The previous index was kept.";
    while let Some(dir) = dirs.pop() {
        let Some(dir) = osu_media::directory(&dir).filter(|p| p.starts_with(root)) else {
            // Deliberately skip linked subfolders. A vanished or unreadable
            // directory is an incomplete traversal, never proof of deletion.
            dir.symlink_metadata().map_err(|_| incomplete)?;
            continue;
        };
        let Ok(entries) = fs::read_dir(&dir) else {
            return Err(incomplete.into());
        };
        for entry in entries {
            if (*visited).is_multiple_of(512) {
                session
                    .control
                    .checkpoint("Finding beatmaps", files.len(), 0)?;
            }
            *visited += 1;
            if *visited > MAX_ENTRIES || dirs.len() > MAX_MAPS {
                return Err("selected folders exceed the directory scan limit".into());
            }
            let Ok(entry) = entry else {
                return Err(incomplete.into());
            };
            let Ok(kind) = entry.file_type() else {
                return Err(incomplete.into());
            };
            if kind.is_dir() {
                dirs.push(entry.path());
            } else if kind.is_file()
                && entry
                    .path()
                    .extension()
                    .is_some_and(|v| v.eq_ignore_ascii_case("osu"))
            {
                files.insert(
                    entry.path(),
                    Candidate {
                        root: Arc::clone(&shared),
                        media: None,
                        prior: None,
                    },
                );
                if files.len() > MAX_MAPS {
                    return Err("selected folders exceed the beatmap index limit".into());
                }
            }
        }
    }
    Ok(())
}
fn song_roots(c: &Connection, configured: &[sources::GameSource]) -> HashSet<PathBuf> {
    let mut roots = HashSet::new();
    if let Some(root) = sources::value(c, "download_songs") {
        roots.insert(PathBuf::from(root));
    }
    if let Some(paths) = sources::value(c, "download_roots")
        .and_then(|v| serde_json::from_str::<Vec<String>>(&v).ok())
    {
        roots.extend(paths.into_iter().map(PathBuf::from));
    }
    for source in configured
        .iter()
        .filter(|s| s.kind == "stable" && s.available())
    {
        roots.insert(PathBuf::from(&source.root).join("Songs"));
        if let Some(songs) = &source.songs {
            roots.insert(PathBuf::from(songs));
        }
    }
    roots.retain(|root| root.is_absolute());
    roots
}

pub(crate) fn media_roots(c: &Connection) -> Result<HashSet<PathBuf>, String> {
    let configured = sources::list(c)?;
    let mut roots = song_roots(c, &configured);
    for source in configured
        .iter()
        .filter(|s| s.kind == "lazer" && s.available())
    {
        let store = PathBuf::from(&source.root).join("files");
        if store.is_absolute() {
            roots.insert(store);
        }
    }
    Ok(roots)
}

// Do not let a cached reference grant access to a new folder. Older artwork
// entries omit their root and can only supply absolute paths.
pub(crate) fn resolve_cached(
    roots: &HashSet<PathBuf>,
    recorded_root: Option<&str>,
    candidate: &Path,
) -> Option<PathBuf> {
    if recorded_root.is_none() && !candidate.is_absolute() {
        return None;
    }
    // Most current references already name a configured root exactly. Avoid
    // probing every unrelated installation for an OS-specific alias first.
    if let Some(root) = recorded_root.and_then(|r| roots.get(Path::new(r))) {
        return safe_file(root, candidate);
    }
    roots.iter().find_map(|root| {
        if let Some(recorded) = recorded_root.map(Path::new)
            && !osu_media::matches_directory(root, recorded)
        {
            return None;
        }
        safe_file(root, candidate)
    })
}

// No map bytes, backgrounds or audio are copied. Only hashes, metadata and paths persist.
#[cfg(test)]
pub fn refresh(
    c: &mut Connection,
    current_root: &Path,
    current_songs: &Path,
    since: i64,
    force: bool,
) -> Result<Index, String> {
    let ctl = crate::scan::Controller::default();
    let session = Session::new(&ctl)?;
    let warnings = index_files(c, Some((current_root, current_songs)), force, &session)?;
    load_index(c, since, warnings)
}

// Music needs only the disk index. Avoid materializing the complete calculation map
// when a user refreshes songs independently of their score history.
pub(crate) fn index_files(
    c: &mut Connection,
    current: Option<(&Path, &Path)>,
    force: bool,
    session: &Session<'_>,
) -> Result<Vec<String>, String> {
    schema(c)?;
    let configured = sources::list(c)?;
    let mut roots = song_roots(c, &configured);
    if let Some((current_root, current_songs)) = current {
        if osu_media::directory(current_root).is_none() {
            return Err("The selected installation is unavailable or linked.".into());
        }
        roots.insert(current_songs.to_path_buf());
        // A standalone scores.db folder can point at a different configured map library.
        if current_root.join("Songs").is_dir() {
            roots.insert(current_root.join("Songs"));
        }
    }
    let mut files = HashMap::new();
    let mut warnings = Vec::new();
    let mut trusted = Vec::new();
    for path in roots {
        if let Some(dir) = osu_media::directory(&path) {
            trusted.push(dir);
        } else if let Err(e) = path.symlink_metadata()
            && e.kind() != std::io::ErrorKind::NotFound
        {
            return Err("Could not check a Songs directory. The previous index was kept.".into());
        }
    }
    let mut roots = trusted;
    roots.sort_by(|a, b| {
        a.components()
            .count()
            .cmp(&b.components().count())
            .then(a.cmp(b))
    });
    roots.dedup();
    let mut visited = 0;
    for root in roots {
        collect(&root, &mut files, &mut visited, session)?;
    }
    // Fresh and pre-media profiles may not have this projection yet. Every
    // other read error must abort before we mark any previous maps missing.
    let projected: bool = c
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('map_locations') WHERE name='data')",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if projected {
        let mut q = c
            .prepare("SELECT path,data FROM map_locations WHERE source_key=?1")
            .map_err(|e| e.to_string())?;
        let mut checked = 0usize;
        for source in configured
            .iter()
            .filter(|s| s.kind == "lazer" && s.available())
        {
            // Keep the selected spelling as well as the canonical one accepted
            // by safe_file (e.g. macOS /var and /private/var).
            let root = PathBuf::from(&source.root).join("files");
            if !root.is_absolute() || osu_media::directory(&root).is_none() {
                continue;
            }
            let root = Arc::<Path>::from(root);
            let key = sources::key("lazer", Path::new(&source.root));
            let mut rows = q
                .query_map([key], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(|e| e.to_string())?;
            // The cursor and index stay on this thread. Only the bounded path
            // probes enter the scan pool, preserving SQLite's order on return.
            loop {
                session
                    .control
                    .checkpoint("Checking lazer files", checked, 0)?;
                let batch = rows
                    .by_ref()
                    .take(512)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| e.to_string())?;
                if batch.is_empty() {
                    break;
                }
                checked += batch.len();
                if checked > MAX_MAPS {
                    return Err("lazer library exceeds the beatmap index limit".into());
                }
                let found: Vec<_> = session.pool.install(|| {
                    batch
                        .into_par_iter()
                        .filter_map(|(file, data)| {
                            let path = safe_file(&root, Path::new(&file))?;
                            Some((
                                path,
                                Candidate {
                                    root: Arc::clone(&root),
                                    media: Some(data),
                                    prior: None,
                                },
                            ))
                        })
                        .collect()
                });
                files.extend(found);
                if files.len() > MAX_MAPS {
                    return Err("selected folders exceed the beatmap index limit".into());
                }
            }
        }
    }
    let mut absent = Vec::new();
    {
        let mut q = c
            .prepare("SELECT rowid,path,stamp,hash,root FROM beatmap_files WHERE present=1")
            .map_err(|e| e.to_string())?;
        let mut rows = q.query([]).map_err(|e| e.to_string())?;
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let id: i64 = row.get(0).map_err(|e| e.to_string())?;
            let path: String = row.get(1).map_err(|e| e.to_string())?;
            if let Some(item) = files.get_mut(Path::new(&path)) {
                let root: String = row.get(4).map_err(|e| e.to_string())?;
                item.prior = Some(Box::new(Prior {
                    row: id,
                    stamp: if item.root.to_str() == Some(&root) {
                        row.get(2).map_err(|e| e.to_string())?
                    } else {
                        String::new()
                    },
                    hash: row.get(3).map_err(|e| e.to_string())?,
                }));
            } else {
                absent.push(id);
            }
        }
    }
    let generation = sources::value(c, "map_index_generation")
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0)
        .checked_add(1)
        .ok_or("map index generation exhausted")?;
    let mut skipped = 0;
    let mut files: Vec<_> = files.into_iter().collect();
    // Adjacent difficulties usually live together. Avoid random seeks on HDDs.
    files.sort_unstable_by(|a, b| a.0.as_os_str().cmp(b.0.as_os_str()));
    // Validate at most one batch ahead. The caller owns SQLite, the
    // checkpoints and the ordered writes. No transaction waits for a worker.
    const BATCH: usize = 1024;
    let mut ready = Vec::new();
    let mut checked = Vec::new();
    for (chunk_no, chunk) in files.chunks(BATCH).enumerate() {
        session
            .control
            .checkpoint("Checking map revisions", chunk_no * BATCH, files.len())?;
        session.pool.in_place_scope(|scope| {
            scope.spawn(|_| {
                chunk
                    .par_iter()
                    .map(|(file, item)| check_revision(file, item, force))
                    .collect_into_vec(&mut checked);
            });
            save_revisions(c, generation, &mut ready)
        })?;
        // Defer removal until all batches have finished.
        for (result, (_, item)) in checked.drain(..).zip(chunk) {
            match result {
                Ok(Some(update)) => ready.push(update),
                Ok(None) => {}
                Err(InvalidMap) => {
                    skipped += 1;
                    if let Some(old) = &item.prior {
                        absent.push(old.row);
                    }
                }
            }
        }
    }
    if !ready.is_empty() {
        session
            .control
            .checkpoint("Checking map revisions", files.len(), files.len())?;
        save_revisions(c, generation, &mut ready)?;
    }
    if skipped > 0 {
        warnings.push(format!(
            "Skipped {skipped} invalid, unreadable or changing beatmap files."
        ));
    }
    session
        .control
        .checkpoint("Saving map index", files.len(), files.len())?;
    drop(checked);
    drop(ready);
    drop(files);
    let mut touched = HashSet::new();
    let tx = c.transaction().map_err(|e| e.to_string())?;
    for id in absent {
        let hash: String = tx
            .prepare_cached(if id<0 {"INSERT OR REPLACE INTO main.beatmap_files(stamp,data,present) SELECT stamp,data,0 FROM temp.beatmap_files WHERE rowid=?1 RETURNING hash"}else{"UPDATE main.beatmap_files SET present=0 WHERE rowid=?1 RETURNING hash"})
            .map_err(|e| e.to_string())?
            .query_row([id], |row| row.get(0))
            .map_err(|e| e.to_string())?;
        touched.insert(hash);
    }
    save_changes(&tx, &touched, generation)?;
    tx.commit().map_err(|e| e.to_string())?;
    let generation = sources::value(c, "map_index_generation").unwrap_or_default();
    if force
        || crate::catalog::overlay::detached(c).map_err(|e| e.to_string())?
        || sources::value(c, "music_generation").as_ref() != Some(&generation)
        || !crate::music::is_current(c, session)?
    {
        let tx = c.transaction().map_err(|e| e.to_string())?;
        crate::music::rebuild(&tx, session)?;
        tx.commit().map_err(|e| e.to_string())?;
    }
    Ok(warnings)
}

// An unreadable file is distinct from an unchanged cache entry. Only
// invalid candidates retire a previously usable path.
fn check_revision<'a>(
    file: &Path,
    item: &'a Candidate,
    force: bool,
) -> Result<Option<Revision<'a>>, InvalidMap> {
    let root = item.root.as_ref();
    file.to_str().ok_or(InvalidMap)?;
    // Only cached entries need a separate probe. Fresh and
    // forced reads already validate the file and its metadata.
    let probe = if !force && let Some(old) = &item.prior {
        let stamp = library::stamp(file).map_err(|_| InvalidMap)?;
        if old.stamp == item.fingerprint(&stamp) {
            return Ok(None);
        }
        Some(stamp)
    } else {
        None
    };
    let (bytes, metadata) = osu_media::read_indexed_map(root, file).map_err(|_| InvalidMap)?;
    let stamp = library::file_stamp(file, &metadata).map_err(|_| InvalidMap)?;
    if probe.is_some_and(|before| before != stamp) {
        return Err(InvalidMap);
    }
    let fingerprint = item.fingerprint(&stamp);
    // Only link a SHA-only score to the MD5 of these exact verified bytes.
    let mut map = parse(root, file, &bytes).map_err(|_| InvalidMap)?;
    let mut verified = None;
    if let Some(data) = &item.media {
        let extra: crate::replays::MapMedia = serde_json::from_str(data).map_err(|_| InvalidMap)?;
        if let Some(key) = file
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| s.len() == 64)
        {
            if !crate::lazer::matches_map(&bytes, key, "") {
                return Err(InvalidMap);
            }
            verified = Some(key.to_ascii_lowercase());
            map.lazer_set = extra.set_id;
        }
        map.audio = extra.audio;
        map.background = extra.background;
    }
    // Re-reading an unchanged file solely for mode, set or online ID metadata
    // must not invalidate its scores. The catalog has its own versioned key.
    let metadata_upgrade = !force
        && item.prior.as_ref().is_some_and(|old| {
            old.hash == map.hash
                && old
                    .stamp
                    .strip_prefix("maps-3:")
                    .or_else(|| old.stamp.strip_prefix("maps-4:"))
                    .and_then(|s| s.strip_prefix(&stamp))
                    .and_then(|s| s.strip_prefix(':'))
                    .is_some_and(|suffix| match &item.media {
                        None => suffix.is_empty(),
                        Some(_) => suffix
                            .strip_prefix("revision-1:")
                            .and_then(|s| serde_json::from_str::<crate::replays::MapMedia>(s).ok())
                            .is_some_and(|prior| {
                                prior.audio == map.audio && prior.background == map.background
                            }),
                    })
        });
    Ok(Some(Revision {
        fingerprint,
        map,
        verified,
        old: item.prior.as_deref(),
        metadata_upgrade,
    }))
}

struct InvalidMap;

struct Revision<'a> {
    fingerprint: String,
    map: LocalMap,
    verified: Option<String>,
    old: Option<&'a Prior>,
    metadata_upgrade: bool,
}

fn save_revisions(
    c: &mut Connection,
    generation: i64,
    batch: &mut Vec<Revision<'_>>,
) -> Result<(), String> {
    if batch.is_empty() {
        return Ok(());
    }
    // Persist finished chunks even if indexing is interrupted. Publish the
    // generation with each chunk so every source sees changes on restart.
    let tx = c.transaction().map_err(|e| e.to_string())?;
    let mut touched = HashSet::new();
    let mut write = tx
        .prepare_cached(
            "INSERT OR REPLACE INTO main.beatmap_files(stamp,data,present) VALUES(?1,?2,1)",
        )
        .map_err(|e| e.to_string())?;
    let mut verify = tx
        .prepare_cached("INSERT OR IGNORE INTO verified_revisions VALUES(?1,?2)")
        .map_err(|e| e.to_string())?;
    for Revision {
        fingerprint,
        map,
        verified,
        old,
        metadata_upgrade,
    } in batch.drain(..)
    {
        if let Some(sha) = verified {
            verify
                .execute(params![sha, map.hash])
                .map_err(|e| e.to_string())?;
        }
        if !metadata_upgrade {
            touched.insert(map.hash.clone());
            if let Some(previous) = old {
                touched.insert(previous.hash.clone());
            }
        }
        write
            .execute(params![
                fingerprint,
                serde_json::to_string(&map).map_err(|e| e.to_string())?
            ])
            .map_err(|e| e.to_string())?;
    }
    drop(verify);
    drop(write);
    save_changes(&tx, &touched, generation)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

pub(crate) fn generation(c: &Connection) -> i64 {
    sources::value(c, "map_index_generation")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

pub(crate) fn load_index(
    c: &Connection,
    since: i64,
    warnings: Vec<String>,
) -> Result<Index, String> {
    let actual_generation = generation(c);
    let changed = changes_since(c, since, actual_generation)?;
    let mut maps: HashMap<String, Vec<LocalMap>> = HashMap::new();
    let mut q = c
        .prepare("SELECT data,present FROM beatmap_files ORDER BY present DESC,path")
        .map_err(|e| e.to_string())?;
    for row in q
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?)))
        .map_err(|e| e.to_string())?
    {
        let (json, present) = row.map_err(|e| e.to_string())?;
        let mut map: LocalMap = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        if !present {
            map.path.clear();
        }
        maps.entry(map.hash.clone()).or_default().push(map);
    }
    Ok(Index {
        maps,
        changed,
        generation: actual_generation,
        warnings,
    })
}
/// Fetch only requested revisions, retaining missing rows as metadata fallbacks.
pub(crate) fn played_maps(
    c: &Connection,
    hashes: &HashSet<String>,
) -> Result<HashMap<String, Vec<LocalMap>>, String> {
    let mut maps: HashMap<String, Vec<LocalMap>> = HashMap::new();
    let mut q = c
        .prepare("SELECT data,present FROM beatmap_files WHERE hash=?1 ORDER BY present DESC,path")
        .map_err(|e| e.to_string())?;
    for hash in hashes {
        let mut rows = q.query([hash]).map_err(|e| e.to_string())?;
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let json: String = row.get(0).map_err(|e| e.to_string())?;
            let mut map: LocalMap = serde_json::from_str(&json).map_err(|e| e.to_string())?;
            if !row.get::<_, bool>(1).map_err(|e| e.to_string())? {
                map.path.clear();
            }
            maps.entry(hash.clone()).or_default().push(map);
        }
    }
    Ok(maps)
}

fn save_changes(
    tx: &rusqlite::Transaction<'_>,
    touched: &HashSet<String>,
    generation: i64,
) -> Result<(), String> {
    if !touched.is_empty() {
        let mut write = tx
            .prepare_cached("INSERT OR REPLACE INTO beatmap_changes VALUES(?1,?2)")
            .map_err(|e| e.to_string())?;
        for hash in touched {
            write
                .execute(params![hash, generation])
                .map_err(|e| e.to_string())?;
        }
        tx.execute(
            "INSERT OR REPLACE INTO metadata VALUES('map_index_generation',?1)",
            [generation.to_string()],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub(crate) fn changes_since(
    c: &Connection,
    since: i64,
    current: i64,
) -> Result<HashSet<String>, String> {
    if since == current {
        return Ok(HashSet::new());
    }
    let mut q = c
        .prepare("SELECT hash FROM beatmap_changes WHERE generation>?1")
        .map_err(|e| e.to_string())?;
    q.query_map([since], |r| r.get(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())
}
// A copied difficulty may have many paths. Stop at the first usable file.
pub(crate) fn find_cached<T>(
    c: &Connection,
    hash: &str,
    mut select: impl FnMut(&LocalMap) -> Option<T>,
) -> Result<Option<T>, String> {
    let mut q = c
        .prepare("SELECT data FROM beatmap_files WHERE hash=?1 AND present=1 ORDER BY path")
        .map_err(|e| e.to_string())?;
    let mut rows = q.query([hash]).map_err(|e| e.to_string())?;
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let data: String = row.get(0).map_err(|e| e.to_string())?;
        let map = serde_json::from_str(&data).map_err(|e| e.to_string())?;
        if let Some(value) = select(&map) {
            return Ok(Some(value));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_revision_stamps_survive_cache_hits_renames_and_removals()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let songs = root.join("Songs");
        fs::create_dir(&songs)?;
        let path = songs.join("曲.osu");
        let content = b"osu file format v14\n[Metadata]\nTitle:Song\n";
        let hash = "fd504c8ed931e77a3dcfce8330f23a40";
        fs::write(&path, content)?;
        let mut c = library::db(&root.join("cache.sqlite"))?;
        let first = refresh(&mut c, root, &songs, 0, false)?;
        let current = format!("{FILE_INDEX_VERSION}:{}:", library::stamp(&path)?);
        let stored: String = c.query_row("SELECT stamp FROM beatmap_files", [], |r| r.get(0))?;
        assert_eq!(stored, current);
        let warm = refresh(&mut c, root, &songs, first.generation, false)?;
        assert_eq!(warm.generation, first.generation);
        assert!(warm.changed.is_empty());

        let forced = refresh(&mut c, root, &songs, first.generation, true)?;
        assert!(forced.changed.contains(hash));
        let new = songs.join("renamed.osu");
        fs::rename(&path, &new)?;
        let moved = refresh(&mut c, root, &songs, forced.generation, false)?;
        assert!(moved.changed.contains(hash));
        assert_eq!(
            find_cached(&c, hash, |m| Some(PathBuf::from(&m.path)))?,
            Some(new.canonicalize()?)
        );
        fs::remove_file(&new)?;
        let gone = refresh(&mut c, root, &songs, moved.generation, false)?;
        assert!(gone.changed.contains(hash));
        assert!(find_cached(&c, hash, |_| Some(()))?.is_none());
        Ok(())
    }

    #[test]
    fn rejects_a_replaced_map_without_losing_history_and_recovers_on_retry() {
        let fixture = tempfile::tempdir().expect("temporary map library");
        let root = fixture.path();
        let songs = root.join("Songs");
        fs::create_dir(&songs).unwrap();
        let path = songs.join("map.osu");
        let original = b"osu file format v14\n[Metadata]\nTitle:Song\n";
        let hash = "fd504c8ed931e77a3dcfce8330f23a40";
        fs::write(&path, original).unwrap();
        let mut c = library::db(&root.join("cache.sqlite")).unwrap();
        let first = refresh(&mut c, root, &songs, 0, false).unwrap();
        assert_eq!(first.maps[hash][0].title, "Song");

        fs::write(&path, b"truncated").unwrap();
        let second = refresh(&mut c, root, &songs, first.generation, false).unwrap();
        assert!(second.changed.contains(hash));
        assert_eq!(second.warnings.len(), 1);
        assert!(find_cached(&c, hash, |_| Some(())).unwrap().is_none());
        assert!(second.maps[hash][0].path.is_empty());
        assert_eq!(second.maps[hash][0].title, "Song");

        fs::write(&path, original).unwrap();
        let third = refresh(&mut c, root, &songs, second.generation, false).unwrap();
        assert!(third.warnings.is_empty());
        assert!(third.changed.contains(hash));
        assert!(find_cached(&c, hash, |_| Some(())).unwrap().is_some());
    }

    #[test]
    fn cached_media_needs_a_known_root_even_when_the_file_exists() {
        let fixture = tempfile::tempdir().expect("temporary media library");
        let root = fixture.path();
        let songs = root.join("Songs");
        fs::create_dir(&songs).unwrap();
        let track = songs.join("audio.ogg");
        let private = root.join("private.ogg");
        fs::write(&track, b"audio").unwrap();
        fs::write(&private, b"outside").unwrap();
        let roots = HashSet::from([songs.clone()]);
        assert!(resolve_cached(&roots, root.to_str(), &private).is_none());
        assert!(resolve_cached(&roots, None, &private).is_none());
        assert!(resolve_cached(&roots, None, Path::new("audio.ogg")).is_none());
        let expected = Some(track.canonicalize().unwrap());
        assert_eq!(resolve_cached(&roots, None, &track), expected);
        assert_eq!(
            resolve_cached(&roots, songs.to_str(), Path::new("audio.ogg")),
            expected
        );
    }

    #[test]
    fn hashed_lazer_maps_keep_store_media_paths_and_changes_for_each_score_source() {
        let fixture = tempfile::tempdir().expect("temporary map library");
        let root = fixture.path().to_owned();
        let store = root.join("lazer/files");
        fs::create_dir_all(store.join("a/ab")).unwrap();
        let file = store.join("a/ab/map-hash");
        fs::write(&file,"osu file format v14\n[Metadata]\nTitle:Fixture\nTitleUnicode:曲\nArtist:Composer: Remix\nVersion:Test\n[General]\nAudioFilename: original.mp3\n[Events]\n0,0,\"original.jpg\",0,0\n").unwrap();
        let audio = store.join("audio-hash");
        let image = store.join("image-hash");
        fs::write(&audio, b"audio").unwrap();
        fs::write(&image, b"image").unwrap();
        let mut c = library::db(&root.join("cache.sqlite")).unwrap();
        sources::save(
            &c,
            vec![sources::GameSource {
                kind: "lazer".into(),
                root: root.join("lazer").to_string_lossy().into(),
                songs: None,
            }],
        )
        .unwrap();
        c.execute_batch("CREATE TABLE map_locations(source_key TEXT,path TEXT,data TEXT)")
            .unwrap();
        c.execute(
            "INSERT INTO map_locations VALUES(?1,?2,?3)",
            params![
                sources::key("lazer", &root.join("lazer")),
                file.to_string_lossy(),
                serde_json::json!({"audio":audio,"background":image}).to_string()
            ],
        )
        .unwrap();
        // Unconfigured rows, even unreadable ones, must not participate.
        c.execute(
            "INSERT INTO map_locations VALUES('removed','stale',X'ff')",
            [],
        )
        .unwrap();
        // Importing only lazer still needs a file index for the background engine.
        let controller = crate::scan::Controller::default();
        let mut session = Session::new(&controller).unwrap();
        session
            .ensure_inventory(
                &mut c,
                &root.join("cache.sqlite"),
                &root.join("lazer"),
                &root.join("lazer/Songs"),
                false,
            )
            .unwrap();
        assert!(session.index.is_none());
        session.load_stable_index(&c, 0).unwrap();
        let first = session.index.unwrap();
        let generation = first.generation;
        let map = first.maps.values().next().unwrap().first().unwrap();
        let (stamp, data): (String, String) = c.query_row(
            "SELECT b.stamp, m.data FROM beatmap_files b, map_locations m WHERE m.source_key <> 'removed'",
            [], |row| Ok((row.get(0)?, row.get(1)?))
        ).unwrap();
        assert_eq!(
            stamp,
            format!(
                "{FILE_INDEX_VERSION}:{}:revision-1:{data}",
                library::stamp(&file).unwrap()
            )
        );
        assert_eq!(map.title, "曲");
        assert_eq!(map.artist, "Composer: Remix");
        assert_eq!(map.title_romanized.as_deref(), Some("Fixture"));
        assert_eq!(map.artist_romanized.as_deref(), Some("Composer: Remix"));
        assert_eq!(
            safe_file(Path::new(&map.root), Path::new(map.audio.as_ref().unwrap())),
            Some(audio.canonicalize().unwrap())
        );
        assert_eq!(
            safe_file(
                Path::new(&map.root),
                Path::new(map.background.as_ref().unwrap())
            ),
            Some(image.canonicalize().unwrap())
        );
        let hash = map.hash.clone();
        assert!(first.changed.contains(&hash));
        assert!(
            refresh(&mut c, &root, &root.join("Songs"), 0, false)
                .unwrap()
                .changed
                .contains(&hash),
            "another source must still see the cached change"
        );
        assert!(
            refresh(&mut c, &root, &root.join("Songs"), generation, false)
                .unwrap()
                .changed
                .is_empty()
        );
        c.execute(
            "UPDATE beatmap_files SET stamp=replace(stamp,?1,'maps-2'),data=json_remove(data,'$.title_romanized','$.artist_romanized')",
            [FILE_INDEX_VERSION],
        )
        .unwrap();
        let refreshed = refresh(&mut c, &root, &root.join("Songs"), generation, false).unwrap();
        assert!(refreshed.changed.contains(&hash));
        c.execute(
            "UPDATE map_locations SET data=X'ff' WHERE source_key<>'removed'",
            [],
        )
        .unwrap();
        assert!(refresh(&mut c, &root, &root.join("Songs"), generation, false).is_err());
        assert!(find_cached(&c, &hash, |_| Some(())).unwrap().is_some());
        assert_eq!(
            refreshed.maps[&hash][0].title_romanized.as_deref(),
            Some("Fixture")
        );
        assert!(safe_file(&store, &root.join("cache.sqlite")).is_none());
        drop(c);
    }
    #[test]
    fn standalone_scores_heal_from_another_library_without_a_copied_database() {
        let fixture = tempfile::tempdir().expect("temporary map library");
        let root = fixture.path().to_owned();
        let archive = root.join("friend");
        let install = root.join("game");
        let songs = install.join("Songs");
        fs::create_dir_all(&archive).unwrap();
        fs::create_dir_all(&songs).unwrap();
        let cache = root.join("library.sqlite");
        {
            let c = library::db(&cache).unwrap();
            sources::save(
                &c,
                vec![
                    sources::GameSource {
                        kind: "stable".into(),
                        root: install.to_string_lossy().into(),
                        songs: Some(songs.to_string_lossy().into()),
                    },
                    sources::GameSource {
                        kind: "stable".into(),
                        root: archive.to_string_lossy().into(),
                        songs: None,
                    },
                ],
            )
            .unwrap();
        }
        let objects = (0..16)
            .map(|i| format!("256,192,{},1,0,0:0:0:0:", 1000 + i * 300))
            .collect::<Vec<_>>()
            .join("\n");
        let text = format!(
            "osu file format v14\n[General]\nAudioFilename: audio.mp3\nMode:0\n[Metadata]\nTitle:Shared song\nArtist:Fixture artist\nCreator:Fixture mapper\nVersion:Test difficulty\n[Difficulty]\nHPDrainRate:5\nCircleSize:4\nOverallDifficulty:5\nApproachRate:5\nSliderMultiplier:1.4\nSliderTickRate:1\n[Events]\n0,0,\"background.jpg\",0,0\n[TimingPoints]\n0,500,4,2,0,100,1,0\n[HitObjects]\n{objects}\n"
        );
        let hash = format!("{:x}", md5::compute(text.as_bytes()));
        let replay = osu_db::Replay {
            mode: osu_db::Mode::Standard,
            version: 20171101,
            beatmap_hash: Some(hash.clone()),
            player_name: Some("Friend".into()),
            replay_hash: Some("fixture".into()),
            count_300: 15,
            count_100: 1,
            count_50: 0,
            count_geki: 0,
            count_katsu: 0,
            count_miss: 0,
            score: 123456,
            max_combo: 16,
            perfect_combo: true,
            mods: osu_db::ModSet::from_bits(0),
            life_graph: None,
            timestamp: chrono::DateTime::from_timestamp(1500000000, 0).unwrap(),
            replay_data: None,
            raw_replay_data: None,
            online_score_id: 0,
        };
        osu_db::ScoreList {
            version: 20171101,
            beatmaps: vec![osu_db::score::BeatmapScores {
                hash: Some(hash.clone()),
                scores: vec![replay],
            }],
        }
        .save(archive.join("scores.db"))
        .unwrap();
        let missing = library::import(&cache, &archive, None).unwrap();
        assert_eq!(missing.scores[0].title, "Unmatched beatmap");
        assert!(missing.scores[0].pp.is_none());
        let set = songs.join("renamed mapset folder");
        fs::create_dir_all(&set).unwrap();
        let map = set.join("unusual filename.osu");
        fs::write(&map, &text).unwrap();
        fs::write(set.join("background.jpg"), [0xff, 0xd8, 0xff, 1, 2, 3]).unwrap();
        let healed = library::import(&cache, &archive, None).unwrap();
        assert_eq!(healed.scores.len(), 1);
        let score = &healed.scores[0];
        assert_eq!(score.title, "Shared song");
        assert_eq!(score.artist, "Fixture artist");
        assert_eq!(score.mapper, "Fixture mapper");
        assert_eq!(score.max_combo, Some(16));
        assert!(score.pp.is_some());
        assert!(score.stars.is_some());
        assert!(score.fc_pp.is_some());
        assert!(score.has_artwork);
        assert!(
            library::artwork(&cache, &score.id)
                .unwrap()
                .unwrap()
                .starts_with("data:image/jpeg;base64,")
        );
        assert!(crate::audio::track(&cache, &score.id).unwrap().is_none());
        fs::write(set.join("audio.mp3"), b"fixture audio").unwrap();
        assert_eq!(
            crate::audio::track(&cache, &score.id).unwrap(),
            Some(set.join("audio.mp3").canonicalize().unwrap())
        );
        assert!(!archive.join("osu!.db").exists());
        let again = library::import(&cache, &archive, None).unwrap();
        assert!(again.source_unchanged);
        assert_eq!(again.calculated, 0);
        let renamed = songs.join("moved again");
        fs::rename(&set, &renamed).unwrap();
        let moved = library::import(&cache, &archive, None).unwrap();
        assert_eq!(moved.calculated, 0);
        assert_eq!(moved.scores[0].pp, score.pp);
        assert_eq!(
            crate::audio::track(&cache, &score.id).unwrap(),
            Some(renamed.join("audio.mp3").canonicalize().unwrap())
        );
        fs::write(
            renamed.join("unusual filename.osu"),
            text + "// a different map revision\n",
        )
        .unwrap();
        let revised = library::import(&cache, &archive, None).unwrap();
        assert_eq!(revised.scores[0].title, "Shared song");
        assert_eq!(
            revised.scores[0].pp, score.pp,
            "keep the cached original result, never calculate it against another revision"
        );
        assert_eq!(revised.calculated, 0);
        let c = library::db(&cache).unwrap();
        assert!(find_cached(&c, &hash, |_| Some(())).unwrap().is_none());
        drop(c);
    }
}
