//! Shared on-disk beatmap projections for every Toolbox host.
//! Private score scans may be interrupted between batches. Publish only complete
//! snapshots here and use the private profile for recovery and score history.
use crate::{Error, Profile, collections, maps, music, sources};
mod query;
mod tags;
pub(crate) use query::read_md5;
pub use query::{Beatmap, Page, Query};
use rusqlite::{Connection, OpenFlags, params};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
pub use tags::{PatternSource, PatternTag, PatternTags};

const FILE: &str = "beatmaps-v1.sqlite";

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
    let path = checked_path(home)?;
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
    fn catalog_home(&self) -> Result<&Path, Error> {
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
    maps::schema(db)?;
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
        if include_private && (self.shared_folders.is_none() || has_private_roots(&local)?) {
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
            INSERT INTO beatmap_files SELECT * FROM shared_index.beatmap_files;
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
    ) -> Result<(), Error> {
        let local = self.music_reader()?;
        let folders = sources::list(&local)?;
        if status.incomplete
            || (!folders.is_empty() && !folders.iter().any(crate::GameSource::available))
        {
            return Ok(());
        }
        let mut db = self.catalog_connection()?;
        schema(&db)?;
        db.execute(
            "ATTACH DATABASE ?1 AS staging",
            [self.database().to_str().ok_or(Error::Unmanaged)?],
        )
        .map_err(collections::sql)?;
        let tx = db.transaction().map_err(collections::sql)?;
        // Acquire the main DB writer before establishing a read snapshot.
        // BEGIN IMMEDIATE would also lock the attached private score DB.
        tx.execute("UPDATE main.metadata SET data=data WHERE 0", [])
            .map_err(collections::sql)?;
        let same = sources::list(&tx)? == folders
            && sources::checked_value(&tx, "catalog_commit")?.is_some();
        if only_collections && !same {
            return Ok(());
        }
        if !only_collections {
            let identity = publication_key(&local)?;
            if !same || sources::checked_value(&tx, "catalog_commit")?.as_deref() != Some(&identity)
            {
                let private = has_private_roots(&local)?;
                if !same || private || !same_inventory(&tx)? {
                    publish_maps(&tx, &folders)?;
                }
                if private {
                    // A private recovery destination must never grant other
                    // apps a song. Rebuild only from the shared roots.
                    let control = crate::scan::Controller::default();
                    music::rebuild(&tx, &crate::scan::Session::new(&control)?)?;
                }
                tx.execute(
                    "INSERT OR REPLACE INTO metadata VALUES('catalog_commit',?1)",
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
        tx.commit().map_err(collections::sql)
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
    Ok(format!("{epoch}:{generation}:{music}"))
}

// Two independent imports have different generation counters. On a change
// of publisher, compare their actual verified revisions before rewriting
// the full map projection. Equal counts plus a unique path match are exact.
fn same_inventory(tx: &Connection) -> Result<bool, Error> {
    tx.query_row(
        "SELECT (SELECT data FROM main.metadata WHERE key='music_revision') IS
                    (SELECT data FROM staging.metadata WHERE key='music_revision')
            AND (SELECT count(*) FROM main.beatmap_files) =
                (SELECT count(*) FROM staging.beatmap_files WHERE present=1)
            AND NOT EXISTS(SELECT 1 FROM main.beatmap_files b
                LEFT JOIN staging.beatmap_files s ON s.path=b.path
                WHERE s.path IS NULL OR s.present=0 OR b.hash<>s.hash
                    OR b.root<>s.root OR b.stamp<>s.stamp OR b.data<>s.data)",
        [],
        |row| row.get(0),
    )
    .map_err(collections::sql)
}

fn publish_maps(tx: &Connection, folders: &[crate::GameSource]) -> Result<(), Error> {
    sources::save(tx, folders.to_vec())?;
    tx.execute_batch("DELETE FROM catalog_roots")
        .map_err(collections::sql)?;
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
                tx.execute(
                    "INSERT OR IGNORE INTO catalog_roots VALUES(?1,?2)",
                    params![folder.id(), root.to_str().ok_or(Error::Unmanaged)?],
                )
                .map_err(collections::sql)?;
            }
        }
    }
    tx.execute_batch(
        "
        DELETE FROM beatmap_files;
        INSERT INTO beatmap_files SELECT b.* FROM staging.beatmap_files b
          WHERE b.present=1 AND b.root IN (SELECT root FROM catalog_roots);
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
        DELETE FROM catalog_revisions;
    ",
    )
    .map_err(collections::sql)?;
    let mut q = tx
        .prepare("SELECT hash,data FROM beatmap_files ORDER BY hash,path")
        .map_err(collections::sql)?;
    let mut insert = tx
        .prepare("INSERT INTO catalog_revisions VALUES(?1,?2,?3)")
        .map_err(collections::sql)?;
    let mut rows = q.query([]).map_err(collections::sql)?;
    let mut prior = String::new();
    while let Some(row) = rows.next().map_err(collections::sql)? {
        let hash: String = row.get(0).map_err(collections::sql)?;
        if hash == prior {
            continue;
        }
        let map = decode(
            row.get_ref(1)
                .map_err(collections::sql)?
                .as_bytes()
                .map_err(|_| Error::Unmanaged)?,
        )?;
        let terms = format!(
            "{} {} {} {} {} {} {}",
            map.artist,
            map.title,
            map.difficulty,
            map.mapper,
            map.artist_romanized.as_deref().unwrap_or_default(),
            map.title_romanized.as_deref().unwrap_or_default(),
            hash
        )
        .to_lowercase();
        insert
            .execute(params![hash, terms, map.title.to_lowercase()])
            .map_err(collections::sql)?;
        prior = hash;
    }
    // Keep installation paging ordered without scanning per-file JSON or
    // counting multiple local copies of one difficulty more than once.
    tx.execute_batch(
        "DELETE FROM catalog_members;
         INSERT OR IGNORE INTO catalog_members
         SELECT g.installation,r.title,r.hash FROM beatmap_files b
         JOIN catalog_roots g ON g.root=b.root
         JOIN catalog_revisions r ON r.hash=b.hash;",
    )
    .map_err(collections::sql)?;
    Ok(())
}

fn decode(bytes: &[u8]) -> Result<maps::LocalMap, Error> {
    serde_json::from_slice(bytes).map_err(|e| Error::Operation(e.to_string()))
}
