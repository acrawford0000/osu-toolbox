//! Shared on-disk beatmap projections for every Toolbox host.
//! Private score scans may be interrupted between batches. Publish only complete
//! snapshots here and use the private profile for recovery and score history.
use crate::{Error, Profile, collections, maps, music, sources};
pub(super) mod atlas;
pub mod audit;
mod details;
mod identity;
pub(crate) mod overlay;
pub mod recommendations;
pub mod sync;
pub use atlas::{AtlasFilter, DifficultySet};
pub use details::BeatmapDetails;
pub(super) mod query;
mod tags;
pub use query::{Beatmap, Page, Query, Sort};
pub(crate) use query::{read_md5, set_members};
use rusqlite::{Connection, OpenFlags, params};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
pub use tags::{PatternGap, PatternSource, PatternTag, PatternTags};

const FILE: &str = "beatmaps-v1.sqlite";
const PROJECTION: &str = "identity-1:";

pub(super) fn has_set_projection(db: &Connection) -> Result<bool, Error> {
    let found: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='catalog_sets' AND type='table')",
            [],
            |row| row.get(0),
        )
        .map_err(collections::sql)?;
    Ok(found
        && sources::checked_value(db, "catalog_commit")?
            .is_some_and(|commit| commit.starts_with(PROJECTION)))
}

/// Never let a missing optional collection file overwrite another host's
/// committed lists. Failure to decode a live media store blocks publication.
#[derive(Default)]
pub(crate) struct Refresh {
    pub(crate) keep_collections: Vec<String>,
    pub(crate) incomplete: bool,
}

fn checked_path(home: &Path) -> Result<PathBuf, Error> {
    database_path(home, FILE)
}

pub(super) fn database_path(home: &Path, file: &str) -> Result<PathBuf, Error> {
    // SQLite NOFOLLOW rejects symlinks in parent components too. Resolve
    // trusted OS aliases (e.g. macOS /var -> /private/var) on the directory
    // only, then check the database and sidecars under that same root.
    if !home.is_absolute() {
        return Err(Error::Unmanaged);
    }
    let home = osu_media::directory(home)
        .filter(|resolved| osu_media::matches_directory(resolved, home))
        .ok_or(Error::Unmanaged)?;
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let name = format!("{file}{suffix}");
        match home.join(&name).symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
            // Closing a second descriptor can release a concurrent SQLite
            // connection's process-wide POSIX locks. Use lstat only on Unix.
            #[cfg(unix)]
            Ok(meta) if !meta.is_file() || std::os::unix::fs::MetadataExt::nlink(&meta) != 1 => {
                return Err(Error::Unmanaged);
            }
            #[cfg(not(unix))]
            Ok(_) if osu_media::database_size(&home.join(&name)).is_err() => {
                return Err(Error::Unmanaged);
            }
            _ => (),
        }
    }
    Ok(home.join(file))
}

pub(crate) fn connect(home: &Path) -> Result<Connection, Error> {
    connect_file(home, FILE)
}

pub(super) fn connect_file(home: &Path, file: &str) -> Result<Connection, Error> {
    let path = database_path(home, file)?;
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .map_err(collections::sql)?;
    db.busy_timeout(Duration::from_secs(3))
        .map_err(collections::sql)?;
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA trusted_schema=OFF; PRAGMA temp_store=FILE;")
        .map_err(collections::sql)?;
    Ok(db)
}

impl Profile {
    /// Read the last committed song and collection token without opening score history.
    ///
    /// Pass the native shared directory. A missing or older catalog has no token.
    ///
    /// # Errors
    /// Rejects unsafe locations, unreadable storage or malformed tokens.
    ///
    /// ```
    /// # fn example(shared: &std::path::Path) -> Result<(), score_engine::Error> {
    /// let revision = score_engine::Profile::published_music_revision(shared)?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn published_music_revision(shared: &Path) -> Result<Option<String>, Error> {
        if !shared.try_exists()? {
            return Ok(None);
        }
        let path = checked_path(shared)?;
        if !path.try_exists()? {
            return Ok(None);
        }
        let db = Self::reader_at(&path)?;
        if !db
            .table_exists(None, "metadata")
            .map_err(collections::sql)?
        {
            return Ok(None);
        }
        let revision = sources::checked_value(&db, "music_publication")?;
        if revision
            .as_deref()
            .is_some_and(|id| osu_source::revision_md5(id).is_none())
        {
            return Err(Error::Unmanaged);
        }
        Ok(revision)
    }

    pub(super) fn catalog_home(&self) -> Result<&Path, Error> {
        self.shared_folders
            .as_ref()
            .map(|s| s.home.as_path())
            .or_else(|| self.database().parent())
            .ok_or(Error::Unmanaged)
    }

    pub(crate) fn catalog_connection(&self) -> Result<Connection, Error> {
        connect(self.catalog_home()?)
    }
}

// A live file is mandatory. A hit only saves reading and parsing the same metadata.
pub(crate) fn preview(db: &Connection, file: &Path) -> Option<maps::LocalMap> {
    let stamp = format!(
        "{}:{}:",
        maps::FILE_INDEX_VERSION,
        crate::library::stamp(file).ok()?
    );
    let data: String = db
        .prepare_cached("SELECT data FROM beatmap_files WHERE path=?1 AND stamp=?2 AND present=1")
        .ok()?
        .query_row(params![file.to_str()?, stamp], |row| row.get(0))
        .ok()?;
    serde_json::from_str(&data).ok()
}

fn schema(db: &Connection) -> Result<(), Error> {
    db.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS metadata(key TEXT PRIMARY KEY,data TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS catalog_roots(
            installation TEXT NOT NULL,root TEXT NOT NULL, PRIMARY KEY(installation,root)
        ) WITHOUT ROWID;
        CREATE INDEX IF NOT EXISTS roots_by_path ON catalog_roots(root,installation);
        CREATE TABLE IF NOT EXISTS catalog_revisions(
            hash TEXT NOT NULL UNIQUE, terms TEXT NOT NULL, title TEXT NOT NULL,
            PRIMARY KEY(title,hash)
        ) WITHOUT ROWID;
        CREATE TABLE IF NOT EXISTS catalog_members(
            installation TEXT NOT NULL, title TEXT NOT NULL, hash TEXT NOT NULL,
            PRIMARY KEY(installation,title,hash)
        ) WITHOUT ROWID;
    ",
    )
    .map_err(collections::sql)?;
    // Keep the published format writable by independent v1 media hosts.
    db.execute_batch("CREATE TABLE IF NOT EXISTS verified_revisions(sha TEXT PRIMARY KEY,md5 TEXT NOT NULL) WITHOUT ROWID;
    CREATE TABLE IF NOT EXISTS beatmap_files(path TEXT PRIMARY KEY,root TEXT NOT NULL,stamp TEXT NOT NULL,hash TEXT NOT NULL,data TEXT NOT NULL,present INTEGER NOT NULL);
    CREATE INDEX IF NOT EXISTS beatmaps_hash ON beatmap_files(hash,present);
    CREATE TABLE IF NOT EXISTS beatmap_changes(hash TEXT PRIMARY KEY,generation INTEGER NOT NULL);").map_err(collections::sql)?;
    music::schema(db)?;
    collections::schema(db)?;
    Ok(())
}

impl Profile {
    /// A shared catalog has one publisher at a time, independent of readers,
    /// the settings lock, and per-host score and calculator jobs.
    pub(super) fn catalog_writer(&self) -> Result<Option<std::fs::File>, Error> {
        self.shared_folders
            .as_ref()
            .map(|shared| crate::installations::named_lock(&shared.home, "beatmaps-v1.lock"))
            .transpose()
    }

    // Check source identity inside the same SQLite read transaction as the
    // eventual lookup. Keep private download destinations out of shared storage.
    pub(super) fn catalog_reader(&self) -> Result<Connection, Error> {
        self.read_published(true)
    }
    pub(super) fn read_published(&self, include_private: bool) -> Result<Connection, Error> {
        let local = self.music_reader()?;
        local.execute_batch("BEGIN").map_err(collections::sql)?;
        if overlay::detached(&local)?
            || (include_private && (self.shared_folders.is_none() || has_private_roots(&local)?))
        {
            return Ok(local);
        }
        let path = checked_path(self.catalog_home()?)?;
        if !path.is_file() {
            return Ok(local);
        }
        let db = Self::reader_at(&path)?;
        db.execute_batch("BEGIN").map_err(collections::sql)?;
        let published: bool = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='metadata')",
                [],
                |row| row.get(0),
            )
            .map_err(collections::sql)?;
        if published
            && sources::checked_value(&db, "catalog_commit")?.is_some()
            && sources::list(&db)? == sources::list(&local)?
        {
            return Ok(db);
        }
        Ok(local)
    }

    // Only a brand new import can inherit revision hints. Keep the host's
    // generation counter private. index_files revalidates every stamp before use.
    pub(super) fn seed_catalog(&self) -> Result<(), Error> {
        if self.shared_folders.is_none() {
            return Ok(());
        }
        let mut local = crate::library::db(self.database())?;
        let empty: bool = local.query_row(
            "SELECT NOT EXISTS(SELECT 1 FROM beatmap_files) AND NOT EXISTS(SELECT 1 FROM scores)
                AND NOT EXISTS(SELECT 1 FROM metadata WHERE key='map_index_generation')",
            [],
            |r| r.get(0),
        ).map_err(collections::sql)?;
        if !empty || has_private_roots(&local)? {
            return Ok(());
        }
        let db = self.catalog_reader()?;
        if sources::checked_value(&db, "catalog_commit")?.is_none() {
            return Ok(());
        }
        let path = checked_path(self.catalog_home()?)?;
        local
            .execute(
                "ATTACH DATABASE ?1 AS shared_index",
                [path.to_str().ok_or(Error::Unmanaged)?],
            )
            .map_err(collections::sql)?;
        let tx = local.transaction().map_err(collections::sql)?;
        tx.execute_batch(
            "
            INSERT INTO main.beatmap_files(stamp,data,present) SELECT stamp,data,present FROM shared_index.beatmap_files;
            INSERT OR IGNORE INTO verified_revisions SELECT * FROM shared_index.verified_revisions;
            INSERT OR REPLACE INTO beatmap_changes SELECT DISTINCT hash,1 FROM beatmap_files;
            INSERT INTO metadata VALUES('map_index_generation','1');
        ",
        )
        .map_err(collections::sql)?;
        tx.commit().map_err(collections::sql)?;
        Ok(())
    }

    // The local database is staging. Only the catalog is written in this
    // transaction. No cross-database commit or score-history access is required.
    pub(super) fn publish_catalog(
        &self,
        only_collections: bool,
        status: &Refresh,
    ) -> Result<bool, Error> {
        let local = self.music_reader()?;
        let folders = sources::list(&local)?;
        if status.incomplete
            || (!folders.is_empty() && !folders.iter().any(crate::GameSource::available))
        {
            return Ok(false);
        }
        let mut db = self.catalog_connection()?;
        schema(&db)?;
        db.execute(
            "ATTACH DATABASE ?1 AS staging",
            [self.database().to_str().ok_or(Error::Unmanaged)?],
        )
        .map_err(collections::sql)?;
        overlay::staging(&db)?;
        let tx = db.transaction().map_err(collections::sql)?;
        // Acquire the main DB writer before establishing a read snapshot.
        // BEGIN IMMEDIATE would also lock the attached private score DB.
        tx.execute("UPDATE main.metadata SET data=data WHERE 0", [])
            .map_err(collections::sql)?;
        let commit = sources::checked_value(&tx, "catalog_commit")?;
        let same = sources::list(&tx)? == folders && commit.is_some();
        if only_collections && !same {
            return Ok(false);
        }
        let mut published_maps = false;
        if !only_collections {
            let identity = publication_key(&local)?;
            let upgrade = commit
                .as_ref()
                .is_none_or(|key| !key.starts_with(PROJECTION))
                || !tx
                    .table_exists(None, "catalog_modes")
                    .map_err(collections::sql)?
                || !tx
                    .table_exists(None, "catalog_sets")
                    .map_err(collections::sql)?
                || !tx
                    .table_exists(None, "catalog_order")
                    .map_err(collections::sql)?
                || !tx
                    .table_exists(None, "catalog_online")
                    .map_err(collections::sql)?
                || sources::checked_value(&tx, "catalog_online_commit")? != commit
                || sources::checked_value(&tx, "catalog_order_commit")? != commit;
            // A reconnected empty installation changes coverage even when
            // every indexed file and its generation are unchanged.
            let roots = published_roots(&folders)?;
            let changed_roots = !same_roots(&tx, &roots)?;
            if changed_roots
                || !same
                || upgrade
                || overlay::detached(&local)?
                || commit.as_ref() != Some(&identity)
            {
                let private = has_private_roots(&local)?;
                if changed_roots || !same || upgrade || private || !same_inventory(&tx)? {
                    publish_maps(&tx, &folders, &roots)?;
                    published_maps = true;
                }
                if private {
                    // A private recovery destination must never grant other
                    // apps a song. Rebuild only from the shared roots.
                    let control = crate::scan::Controller::default();
                    music::rebuild(&tx, &crate::scan::Session::new(&control)?)?;
                }
                tx.execute(
                    "INSERT OR REPLACE INTO metadata VALUES('catalog_commit',?1),
                     ('catalog_order_commit',?1),('catalog_online_commit',?1)",
                    [identity],
                )
                .map_err(collections::sql)?;
            }
        }
        tx.execute_batch("CREATE TEMP TABLE retain_lists(source TEXT PRIMARY KEY) WITHOUT ROWID;")
            .map_err(collections::sql)?;
        for source in &status.keep_collections {
            tx.execute("INSERT OR IGNORE INTO retain_lists VALUES(?1)", [source])
                .map_err(collections::sql)?;
        }
        tx.execute_batch(
            "
            DELETE FROM collection_entries WHERE list IN (
              SELECT id FROM game_collections WHERE source NOT IN (SELECT source FROM retain_lists) EXCEPT SELECT c.id FROM game_collections c
              JOIN staging.game_collections s ON c.id=s.id AND c.revision=s.revision);
            INSERT INTO collection_entries SELECT e.* FROM staging.collection_entries e
              JOIN staging.game_collections s ON e.list=s.id
              LEFT JOIN game_collections old ON s.id=old.id
              WHERE (old.id IS NULL OR old.revision<>s.revision)
                AND s.source NOT IN (SELECT source FROM retain_lists);
            DELETE FROM game_collections WHERE source NOT IN (SELECT source FROM retain_lists);
            INSERT INTO game_collections SELECT * FROM staging.game_collections
              WHERE source NOT IN (SELECT source FROM retain_lists);
        ",
        )
        .map_err(collections::sql)?;
        // Publish a content token atomically. Do not wake players for score-only
        // changes, unrelated cache writes or a new publisher of identical data.
        let mut music = md5::Context::new();
        music.consume(sources::checked_value(&tx, "music_revision")?.unwrap_or_default());
        music.consume(sources::checked_value(&tx, "game_sources")?.unwrap_or_default());
        let token = atlas::with_collections(&tx, music)?;
        tx.execute(
            "INSERT INTO metadata VALUES('music_publication',?1)
             ON CONFLICT(key) DO UPDATE SET data=excluded.data WHERE data<>excluded.data",
            [token],
        )
        .map_err(collections::sql)?;
        tx.commit().map_err(collections::sql)?;
        if !only_collections {
            overlay::compact(&mut db, false)?;
        }
        if published_maps && db.table_exists(None, "catalog_details").unwrap_or(false) {
            // Optional cache maintenance must never roll back publication.
            let _ = db.execute(
                "DELETE FROM main.catalog_details WHERE NOT EXISTS
                 (SELECT 1 FROM main.catalog_revisions b WHERE b.hash=catalog_details.hash)",
                [],
            );
        }
        Ok(true)
    }
}

pub(super) fn has_private_roots(db: &Connection) -> Result<bool, Error> {
    Ok(sources::checked_value(db, "download_songs")?.is_some()
        || sources::checked_value(db, "download_roots")?.is_some())
}

fn publication_key(local: &Connection) -> Result<String, Error> {
    let generation = maps::generation(local);
    let music = sources::checked_value(local, "music_revision")?.unwrap_or_default();
    let epoch = sources::checked_value(local, "catalog_epoch")?.ok_or(Error::Unmanaged)?;
    Ok(format!("{PROJECTION}{epoch}:{generation}:{music}"))
}

// Two independent imports have different generation counters. On a change
// of publisher, compare their actual verified revisions before rewriting
// the full map projection. Equal counts plus a unique path match are exact.
fn same_inventory(tx: &Connection) -> Result<bool, Error> {
    tx.query_row(
        "SELECT (SELECT data FROM main.metadata WHERE key='music_revision') IS
                    (SELECT data FROM staging.metadata WHERE key='music_revision')
            AND (SELECT count(*) FROM main.beatmap_files) =
                (SELECT count(*) FROM staged_files WHERE present=1)
            AND NOT EXISTS(SELECT 1 FROM main.beatmap_files b
                WHERE NOT EXISTS(SELECT 1 FROM staged_files s WHERE s.path=b.path
                    AND s.present=1 AND b.hash=s.hash AND b.root=s.root
                    AND b.stamp=s.stamp AND b.data=s.data))",
        [],
        |row| row.get(0),
    )
    .map_err(collections::sql)
}

type PublishedRoots = std::collections::BTreeSet<(String, String)>;

fn published_roots(folders: &[crate::GameSource]) -> Result<PublishedRoots, Error> {
    let mut result = PublishedRoots::new();
    for folder in folders.iter().filter(|s| s.available()) {
        let roots = if folder.kind == "lazer" {
            vec![Path::new(&folder.root).join("files")]
        } else {
            let mut paths = vec![Path::new(&folder.root).join("Songs")];
            if let Some(custom) = &folder.songs {
                paths.push(PathBuf::from(custom));
            }
            paths
        };
        for root in roots {
            // Stable discovery records a canonical directory. Lazer records the
            // granted spelling (which can lack the Windows verbatim prefix).
            if let Some(canonical) = osu_media::directory(&root) {
                let root = if folder.kind == "lazer" {
                    root
                } else {
                    canonical
                };
                result.insert((
                    folder.id(),
                    root.to_str().ok_or(Error::Unmanaged)?.to_owned(),
                ));
            }
        }
    }
    Ok(result)
}

fn same_roots(tx: &Connection, roots: &PublishedRoots) -> Result<bool, Error> {
    let mut stmt = tx
        .prepare("SELECT installation,root FROM catalog_roots")
        .map_err(collections::sql)?;
    let mut items = stmt.query([]).map_err(collections::sql)?;
    let mut count = 0;
    while let Some(row) = items.next().map_err(collections::sql)? {
        let pair = (
            row.get(0).map_err(collections::sql)?,
            row.get(1).map_err(collections::sql)?,
        );
        if !roots.contains(&pair) {
            return Ok(false);
        }
        count += 1;
    }
    Ok(count == roots.len())
}

fn publish_maps(
    tx: &Connection,
    folders: &[crate::GameSource],
    roots: &PublishedRoots,
) -> Result<(), Error> {
    sources::save(tx, folders.to_vec())?;
    tx.execute_batch("DELETE FROM catalog_roots")
        .map_err(collections::sql)?;
    for (installation, root) in roots {
        tx.execute(
            "INSERT INTO catalog_roots VALUES(?1,?2)",
            params![installation, root],
        )
        .map_err(collections::sql)?;
    }
    tx.execute_batch(
        "
        DELETE FROM beatmap_files WHERE root NOT IN (SELECT root FROM catalog_roots)
            OR NOT EXISTS(SELECT 1 FROM staged_files s WHERE s.path=beatmap_files.path AND s.root=beatmap_files.root AND s.present=1);
        INSERT INTO beatmap_files SELECT b.path,b.root,b.stamp,b.hash,b.data,1 FROM staged_files b
          WHERE b.present=1 AND b.root IN (SELECT root FROM catalog_roots)
          ON CONFLICT(path) DO UPDATE SET stamp=excluded.stamp,hash=excluded.hash,data=excluded.data,present=1
          WHERE beatmap_files.hash<>excluded.hash OR beatmap_files.stamp<>excluded.stamp OR beatmap_files.data<>excluded.data OR beatmap_files.present<>1;
        DELETE FROM verified_revisions;
        INSERT INTO verified_revisions SELECT v.* FROM staging.verified_revisions v
          WHERE EXISTS (SELECT 1 FROM beatmap_files b WHERE b.hash=v.md5);
        DELETE FROM music_maps;
        INSERT INTO music_maps SELECT m.* FROM staging.music_maps m
          WHERE EXISTS (SELECT 1 FROM beatmap_files b WHERE b.hash=m.hash);
        DELETE FROM music_songs;
        INSERT INTO music_songs SELECT * FROM staging.music_songs
          WHERE asset IN (SELECT asset FROM music_maps) ORDER BY rowid;
        INSERT OR REPLACE INTO metadata SELECT * FROM staging.metadata WHERE key='music_revision';
    ",
    )
    .map_err(collections::sql)?;
    identity::publish(tx)
}

fn decode(bytes: &[u8]) -> Result<maps::LocalMap, Error> {
    serde_json::from_slice(bytes).map_err(|e| Error::Operation(e.to_string()))
}
