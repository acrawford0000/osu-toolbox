//! Content references only. The current set and its revision commit together across hosts.
use crate::{Error, Profile, catalog, collections::sql};
use rusqlite::{Connection, TransactionBehavior};
use std::collections::HashSet;

const LIMIT: usize = 50_000;

fn store(profile: &Profile) -> Result<Connection, Error> {
    let db = catalog::connect_file(profile.catalog_home()?, "replay-favorites-v1.sqlite")?;
    db.execute_batch(
        "PRAGMA synchronous=FULL;
         CREATE TABLE IF NOT EXISTS favorites(
            digest TEXT PRIMARY KEY CHECK(length(digest)=64)
         ) WITHOUT ROWID;
         CREATE TABLE IF NOT EXISTS state(
            id INTEGER PRIMARY KEY CHECK(id=1),
            revision INTEGER NOT NULL CHECK(typeof(revision)='integer' AND revision>=0)
         );
         INSERT OR IGNORE INTO state VALUES(1,0);",
    )
    .map_err(sql)?;
    Ok(db)
}

fn revision(db: &Connection) -> Result<i64, Error> {
    db.query_row("SELECT revision FROM state WHERE id=1", [], |row| {
        row.get(0)
    })
    .map_err(sql)
}

pub(super) fn read(profile: &Profile) -> Result<(HashSet<String>, String), Error> {
    let mut db = store(profile)?;
    let snapshot = db.transaction().map_err(sql)?;
    let version = revision(&snapshot)?;
    let mut query = snapshot
        .prepare("SELECT digest FROM favorites LIMIT ?1")
        .map_err(sql)?;
    let keys = query
        .query_map([LIMIT as i64 + 1], |row| row.get::<_, String>(0))
        .map_err(sql)?
        .collect::<Result<HashSet<_>, _>>()
        .map_err(sql)?;
    if keys.len() > LIMIT {
        return Err(Error::Operation("Favorite limit exceeded".into()));
    }
    Ok((keys, version.to_string()))
}

impl Profile {
    /// Set a recording's favorite flag, including an Undo using the returned revision.
    /// An unavailable favorite can still be removed.
    ///
    /// # Errors
    /// Returns [Error::Busy] on revision conflict, or a storage or validation
    /// error for an unknown content key, a full list or an inaccessible store.
    pub fn set_recording_favorite(
        &self,
        key: &str,
        favorite: bool,
        expected: &str,
    ) -> Result<String, Error> {
        if !super::valid_digest(key) || expected.len() > 19 {
            return Err(Error::Operation("Invalid recording reference".into()));
        }
        if favorite && !self.has_recording(key)? {
            return Err(Error::Operation("Refresh recordings before saving".into()));
        }
        let mut db = store(self)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql)?;
        let current = revision(&tx)?;
        if current.to_string() != expected {
            return Err(Error::Busy);
        }
        let changed = if favorite {
            tx.execute("INSERT OR IGNORE INTO favorites VALUES(?1)", [key])
        } else {
            tx.execute("DELETE FROM favorites WHERE digest=?1", [key])
        }
        .map_err(sql)?;
        if changed != 0 {
            let count: i64 = tx
                .query_row("SELECT count(*) FROM favorites", [], |row| row.get(0))
                .map_err(sql)?;
            if count > LIMIT as i64 {
                return Err(Error::Operation("Favorite limit reached".into()));
            }
            tx.execute("UPDATE state SET revision=revision+1 WHERE id=1", [])
                .map_err(sql)?;
        }
        let new_revision = revision(&tx)?;
        tx.commit().map_err(sql)?;
        Ok(new_revision.to_string())
    }
}
