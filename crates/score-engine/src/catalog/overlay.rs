//! The suite retains private changes locally. Exact published rows are pinned in
//! the catalog, where an independent publisher preserves their prior value on
//! first change. A local row (including a tombstone) always wins.
use crate::{Error, collections::sql, sources};
use rusqlite::Connection;
use std::path::Path;

fn view(db: &Connection, name: &str, local: &str, catalog: &str) -> Result<(), Error> {
    // All identifiers here are internal constants. Negative IDs distinguish
    // pinned rows during the absence pass of an incremental scan.
    db.execute_batch(&format!(
        "CREATE TEMP VIEW {name} AS
      SELECT rowid AS rowid,path,root,stamp,hash,data,present FROM {local}.beatmap_files
      UNION ALL
      SELECT -p.id,b.path,b.root,b.stamp,b.hash,b.data,b.present
      FROM {catalog}.beatmap_files b JOIN {catalog}.suite_pins p ON p.path=b.path
      WHERE NOT EXISTS(SELECT 1 FROM {local}.beatmap_files l WHERE l.path=b.path)
        AND NOT EXISTS(SELECT 1 FROM {catalog}.suite_previous a WHERE a.path=b.path)
      UNION ALL
      SELECT -p.id,b.path,b.root,b.stamp,b.hash,b.data,b.present
      FROM {catalog}.suite_previous b JOIN {catalog}.suite_pins p ON p.path=b.path
      WHERE NOT EXISTS(SELECT 1 FROM {local}.beatmap_files l WHERE l.path=b.path);"
    ))
    .map_err(sql)
}

pub(crate) fn attach(db: &Connection, path: &Path) -> Result<(), String> {
    link(db, path).map_err(|e| e.to_string())
}
fn link(db: &Connection, path: &Path) -> Result<(), Error> {
    if path.file_name().is_none_or(|n| n != "library.sqlite")
        || db
            .query_row("PRAGMA main.user_version", [], |r| r.get::<_, i64>(0))
            .map_err(sql)?
            != 3
    {
        return Ok(());
    }
    let Some(owner) = sources::checked_value(db, "suite_base")? else {
        return Ok(());
    };
    let home = path
        .parent()
        .and_then(Path::parent)
        .ok_or(Error::Unmanaged)?;
    let file = super::checked_path(home)?;
    if !file.is_file() {
        return Ok(());
    }
    db.execute(
        "ATTACH DATABASE ?1 AS pinned_catalog",
        [file.to_str().ok_or(Error::Unmanaged)?],
    )
    .map_err(sql)?;
    let valid=db.table_exists(Some("pinned_catalog"),"metadata").map_err(sql)? && db.query_row("SELECT EXISTS(SELECT 1 FROM pinned_catalog.metadata WHERE key='suite_owner' AND data=?1)",[owner],|r|r.get::<_,bool>(0)).map_err(sql)?;
    if !valid {
        db.execute_batch("DETACH DATABASE pinned_catalog")
            .map_err(sql)?;
        return Ok(());
    }
    view(db, "beatmap_files", "main", "pinned_catalog")
}

// A missing or separately restored catalog must never hide score history.
// Ignore its pins until a complete scan rebuilds the inventory.
pub(crate) fn detached(db: &Connection) -> Result<bool, Error> {
    Ok(sources::checked_value(db, "suite_base")?.is_some()
        && !db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_temp_master WHERE name='beatmap_files')",
                [],
                |r| r.get::<_, bool>(0),
            )
            .map_err(sql)?)
}

const LINKED: &str = "SELECT EXISTS(SELECT 1 FROM staging.metadata s JOIN main.metadata m ON s.data=m.data WHERE s.key='suite_base' AND m.key='suite_owner')";

pub(super) fn staging(db: &Connection) -> Result<(), Error> {
    let linked: bool = db.query_row(LINKED, [], |r| r.get(0)).map_err(sql)?;
    if linked {
        view(db, "staged_files", "staging", "main")
    } else {
        db.execute_batch("CREATE TEMP VIEW staged_files AS SELECT * FROM staging.beatmap_files;")
            .map_err(sql)
    }
}

pub(crate) fn migrate(home: &Path, path: &Path) -> Result<(), Error> {
    if !super::checked_path(home)?.is_file() {
        return Ok(());
    }
    let mut db = super::connect(home)?;
    if !db.table_exists(None, "beatmap_files").map_err(sql)? {
        return Ok(());
    }
    db.execute(
        "ATTACH DATABASE ?1 AS staging",
        [path.to_str().ok_or(Error::Unmanaged)?],
    )
    .map_err(sql)?;
    compact(&mut db, true)
}

// Both writer leases are held. WAL commits across attached databases are not
// atomic. Commit the pins first, then discard only the exact rows we pinned.
// A crash between phases retains local rows. A receipt mismatch detaches
// earlier pins until a complete refresh repopulates the cache.
pub(super) fn compact(db: &mut Connection, migrating: bool) -> Result<(), Error> {
    let suite: i64 = db
        .query_row("PRAGMA staging.user_version", [], |r| r.get(0))
        .map_err(sql)?;
    if !migrating && suite != 3 {
        return Ok(());
    }
    let linked: bool = db.query_row(LINKED, [], |r| r.get(0)).map_err(sql)?;
    let tx = db.transaction().map_err(sql)?;
    if !linked {
        // We have an independently complete staging copy. Old pins from a
        // different backup must never be mixed into this new snapshot.
        tx.execute_batch(
            "DROP TRIGGER IF EXISTS main.preserve_suite_UPDATE;
        DROP TRIGGER IF EXISTS main.preserve_suite_DELETE;
        DROP TABLE IF EXISTS main.suite_previous;
        DROP TABLE IF EXISTS main.suite_pins;
        DELETE FROM main.metadata WHERE key='suite_owner';",
        )
        .map_err(sql)?;
    }
    tx.execute_batch("CREATE TEMP TABLE matched(id INTEGER PRIMARY KEY,path TEXT UNIQUE);
        INSERT INTO matched SELECT s.rowid,s.path FROM staging.beatmap_files s JOIN main.beatmap_files b ON s.path=b.path
        WHERE s.present=1 AND b.present=1 AND s.hash=b.hash AND s.root=b.root AND s.stamp=b.stamp AND s.data=b.data;").map_err(sql)?;
    let count = tx.changes();
    if !linked {
        tx.execute_batch("CREATE TABLE suite_pins(id INTEGER PRIMARY KEY,path TEXT UNIQUE NOT NULL);
          CREATE TABLE suite_previous(path TEXT PRIMARY KEY,root TEXT,stamp TEXT,hash TEXT,data TEXT,present INTEGER);
          CREATE INDEX previous_hash ON suite_previous(hash,present);").map_err(sql)?;
        for event in ["UPDATE", "DELETE"] {
            tx.execute_batch(&format!("CREATE TRIGGER preserve_suite_{event} BEFORE {event} ON beatmap_files
            WHEN EXISTS(SELECT 1 FROM suite_pins WHERE path=OLD.path)
             AND NOT EXISTS(SELECT 1 FROM suite_previous WHERE path=OLD.path)
            BEGIN INSERT INTO suite_previous VALUES(OLD.path,OLD.root,OLD.stamp,OLD.hash,OLD.data,OLD.present); END;")).map_err(sql)?;
        }
    }
    tx.execute_batch("INSERT OR IGNORE INTO suite_pins(path) SELECT path FROM matched;
        DELETE FROM suite_previous WHERE path IN (SELECT path FROM matched)
          OR EXISTS(SELECT 1 FROM main.beatmap_files b WHERE b.path=suite_previous.path AND b.data=suite_previous.data
             AND b.stamp=suite_previous.stamp AND b.root=suite_previous.root AND b.hash=suite_previous.hash AND b.present=suite_previous.present);
").map_err(sql)?;
    let removed_pins=tx.execute("DELETE FROM suite_pins WHERE path IN (SELECT path FROM staging.beatmap_files WHERE present=0)",[]).map_err(sql)?;
    tx.execute_batch("
        DELETE FROM suite_previous WHERE NOT EXISTS(SELECT 1 FROM suite_pins p WHERE p.path=suite_previous.path);").map_err(sql)?;
    let changed = count > 0 || removed_pins > 0 || !linked;
    if changed {
        tx.execute(
            "INSERT OR REPLACE INTO main.metadata VALUES('suite_owner',lower(hex(randomblob(16))))",
            [],
        )
        .map_err(sql)?;
    }
    tx.commit().map_err(sql)?;
    if changed {
        let tx = db.transaction().map_err(sql)?;
        tx.execute(
            "INSERT OR REPLACE INTO staging.metadata SELECT 'suite_base',data FROM main.metadata WHERE key='suite_owner'",
            [],
        )
        .map_err(sql)?;
        if migrating {
            tx.pragma_update(Some("staging"), "user_version", 3)
                .map_err(sql)?;
        }
        let removed = tx
            .execute(
                "DELETE FROM staging.beatmap_files WHERE rowid IN(SELECT id FROM matched)",
                [],
            )
            .map_err(sql)?;
        if u64::try_from(removed) != Ok(count) {
            return Err(Error::Unmanaged);
        }
        tx.commit().map_err(sql)?;
    }
    Ok(())
}
