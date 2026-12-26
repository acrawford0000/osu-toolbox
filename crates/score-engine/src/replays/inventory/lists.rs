//! Named references to recordings from the last published scan, independent of favorites.
use super::valid_digest;
use crate::{Error, Profile, catalog, collections::sql};
use rusqlite::{Connection, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const MAX_LISTS: usize = 256;
const MAX_MEMBERS: usize = 50_000;

/// A snapshot for both desktop hosts. IDs and revisions are opaque decimal strings.
#[derive(Serialize)]
pub struct RecordingLists {
    revision: String,
    lists: Vec<RecordingList>,
}

#[derive(Serialize)]
struct RecordingList {
    id: String,
    name: String,
    keys: Vec<String>,
}

/// One atomic list edit. Creating a list can include the initial selection.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum RecordingListEdit {
    /// Create a uniquely named list.
    Create {
        /// User-provided display name.
        name: String,
        /// Recording content digests.
        keys: Vec<String>,
    },
    /// Change only the display name.
    Rename {
        /// Stable list identifier.
        id: String,
        /// User-provided display name.
        name: String,
    },
    /// Drop this list and its references.
    Delete {
        /// Stable list identifier.
        id: String,
    },
    /// Include recordings from a published scan.
    Add {
        /// Stable list identifier.
        id: String,
        /// Recording content digests.
        keys: Vec<String>,
    },
    /// Forget references even when the originals are offline.
    Remove {
        /// Stable list identifier.
        id: String,
        /// Recording content digests.
        keys: Vec<String>,
    },
}

fn invalid() -> Error {
    Error::Operation("Invalid recording list or list limit reached".into())
}

fn name_of(name: &str) -> Result<&str, Error> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
        return Err(invalid());
    }
    Ok(name)
}

fn store(profile: &Profile) -> Result<Connection, Error> {
    let db = catalog::connect_file(profile.catalog_home()?, "replay-lists-v1.sqlite")?;
    db.execute_batch(
        "PRAGMA synchronous=FULL;
         PRAGMA foreign_keys=ON;
         CREATE TABLE IF NOT EXISTS state(
             id INTEGER PRIMARY KEY CHECK(id=1),
             revision INTEGER NOT NULL CHECK(typeof(revision)='integer' AND revision>=0)
         );
         INSERT OR IGNORE INTO state VALUES(1,0);
         CREATE TABLE IF NOT EXISTS lists(
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             name TEXT NOT NULL CHECK(length(name) BETWEEN 1 AND 64)
         );
         CREATE TABLE IF NOT EXISTS members(
             list INTEGER NOT NULL REFERENCES lists(id) ON DELETE CASCADE,
             digest TEXT NOT NULL CHECK(length(digest)=64),
             PRIMARY KEY(list,digest)
         ) WITHOUT ROWID;",
    )
    .map_err(sql)?;
    Ok(db)
}

fn revision(db: &Connection) -> Result<String, Error> {
    db.query_row("SELECT revision FROM state WHERE id=1", [], |row| {
        row.get::<_, i64>(0)
    })
    .map(|r| r.to_string())
    .map_err(sql)
}

fn snapshot(db: &Connection) -> Result<RecordingLists, Error> {
    let mut query = db
        .prepare("SELECT id, name FROM lists ORDER BY id LIMIT ?1")
        .map_err(sql)?;
    let mut members = db
        .prepare("SELECT digest FROM members WHERE list=?1 LIMIT ?2")
        .map_err(sql)?;
    let mut rows = query.query([MAX_LISTS as i64 + 1]).map_err(sql)?;
    let mut lists = Vec::new();
    let mut remaining = MAX_MEMBERS;
    let mut names = HashSet::new();
    while let Some(row) = rows.next().map_err(sql)? {
        let id: i64 = row.get(0).map_err(sql)?;
        let name: String = row.get(1).map_err(sql)?;
        if lists.len() >= MAX_LISTS || name_of(&name)? != name || !names.insert(name.to_lowercase())
        {
            return Err(invalid());
        }
        let mut keys = Vec::new();
        let mut items = members
            .query(params![id, remaining as i64 + 1])
            .map_err(sql)?;
        while let Some(item) = items.next().map_err(sql)? {
            let key: String = item.get(0).map_err(sql)?;
            if !valid_digest(&key) {
                return Err(invalid());
            }
            remaining = remaining.checked_sub(1).ok_or_else(invalid)?;
            keys.push(key);
        }
        lists.push(RecordingList {
            id: id.to_string(),
            name,
            keys,
        });
    }
    Ok(RecordingLists {
        revision: revision(db)?,
        lists,
    })
}

impl Profile {
    /// Read the shared lists or apply an edit against a previously read revision.
    /// Published grants establish known content identities only. Playback still
    /// checks the selected copy and its bytes independently.
    ///
    /// # Examples
    /// ```no_run
    /// # fn read(profile: &score_engine::Profile) -> Result<(), score_engine::Error> {
    /// let lists = profile.recording_lists(None)?;
    /// # Ok(()) }
    /// ```
    /// # Errors
    /// Rejects stale revisions, invalid names, unknown recordings and storage failures.
    pub fn recording_lists(
        &self,
        change: Option<(&str, RecordingListEdit)>,
    ) -> Result<RecordingLists, Error> {
        use RecordingListEdit::{Add, Create, Delete, Remove, Rename};
        let mut db = store(self)?;
        let Some((expected, edit)) = change else {
            let tx = db.transaction().map_err(sql)?;
            return snapshot(&tx);
        };
        let keys = match &edit {
            Add { keys, .. } | Create { keys, .. } | Remove { keys, .. } => keys.as_slice(),
            _ => &[],
        };
        if keys.len() > MAX_MEMBERS || keys.iter().any(|k| !valid_digest(k)) {
            return Err(invalid());
        }
        let keys: HashSet<_> = keys.iter().collect();
        if !keys.is_empty() && !matches!(edit, Remove { .. }) {
            let grants = self.recording_grants.lock().map_err(|_| Error::Busy)?;
            if keys.iter().any(|key| !grants.contains_key(*key)) {
                return Err(invalid());
            }
        }
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql)?;
        if expected != revision(&tx)? {
            return Err(Error::Busy);
        }
        let mut changed = true;
        let id = match &edit {
            Create { name, .. } => {
                tx.execute("INSERT INTO lists(name) VALUES(?1)", [name_of(name)?])
                    .map_err(sql)?;
                tx.last_insert_rowid()
            }
            Rename { id, .. } | Delete { id } | Add { id, .. } | Remove { id, .. } => {
                let n = id.parse::<i64>().map_err(|_| invalid())?;
                if n.to_string() != *id
                    || !tx
                        .query_row("SELECT EXISTS(SELECT 1 FROM lists WHERE id=?1)", [n], |r| {
                            r.get::<_, bool>(0)
                        })
                        .map_err(sql)?
                {
                    return Err(invalid());
                }
                n
            }
        };
        match &edit {
            Delete { .. } => {
                tx.execute("DELETE FROM lists WHERE id=?1", [id])
                    .map_err(sql)?;
            }
            Rename { name, .. } => {
                tx.execute(
                    "UPDATE lists SET name=?1 WHERE id=?2",
                    params![name_of(name)?, id],
                )
                .map_err(sql)?;
            }
            _ => {
                changed = matches!(edit, Create { .. });
                let mut update = tx
                    .prepare(if matches!(edit, Remove { .. }) {
                        "DELETE FROM members WHERE list=?1 AND digest=?2"
                    } else {
                        "INSERT INTO members VALUES(?1,?2) ON CONFLICT DO NOTHING"
                    })
                    .map_err(sql)?;
                for key in keys {
                    changed |= update.execute(params![id, key]).map_err(sql)? != 0;
                }
            }
        }
        if changed {
            tx.execute("UPDATE state SET revision=revision+1 WHERE id=1", [])
                .map_err(sql)?;
        }
        // Validate the full bounded response, including name uniqueness, before committing.
        let next = snapshot(&tx)?;
        tx.commit().map_err(sql)?;
        Ok(next)
    }
}
