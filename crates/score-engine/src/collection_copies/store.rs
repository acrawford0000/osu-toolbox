//! The current pointer and immutable snapshots commit together. The previous
//! snapshot already exists, so even a crash during backup verification cannot
//! discard it. A restore always appends, never mutates the selected backup.
use super::{Copy, MAX_ENTRIES, Version, game_page};
use crate::{Error, Profile, catalog, collections::sql};
use rusqlite::{Connection, TransactionBehavior, params};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

const FILE: &str = "collection-copies-v1.sqlite";
const MAX_ROWS: u32 = 10_000;
const STALE: &str = "Collection changed. Reload before saving.";
const DAMAGED: &str = "Collection backup verification failed.";

fn damaged() -> Error {
    Error::Operation(DAMAGED.into())
}

fn store(profile: &Profile) -> Result<Connection, Error> {
    let db = catalog::connect_file(profile.catalog_home()?, FILE)?;
    db.set_limit(rusqlite::limits::Limit::SQLITE_LIMIT_LENGTH, 2 << 20)
        .map_err(sql)?;
    db.execute_batch(
        "PRAGMA synchronous=FULL;
         PRAGMA foreign_keys=ON;
         CREATE TABLE IF NOT EXISTS snapshots(
            id TEXT NOT NULL, version INTEGER NOT NULL,
            metadata BLOB NOT NULL CHECK(length(metadata)<=4096),
            entries BLOB NOT NULL CHECK(length(entries)<=1600000 AND length(entries)%16=0),
            checksum BLOB NOT NULL CHECK(length(checksum)=32),
            PRIMARY KEY(id,version)) WITHOUT ROWID;
         CREATE TABLE IF NOT EXISTS heads(
            id TEXT PRIMARY KEY, version INTEGER NOT NULL,
            FOREIGN KEY(id,version) REFERENCES snapshots(id,version)) WITHOUT ROWID;",
    )
    .map_err(sql)?;
    Ok(db)
}

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 256 && !name.contains(char::is_control)
}

fn valid_id(id: &str) -> bool {
    osu_source::revision_md5(id).is_some()
}

fn decode_version(bytes: &[u8], id: &str, version: u32) -> Result<Version, Error> {
    let info: Version = serde_json::from_slice(bytes).map_err(|_| damaged())?;
    if info.id != id
        || info.version != version
        || !(1..=MAX_ROWS).contains(&version)
        || !valid_id(id)
        || !valid_id(&info.collection)
        || !valid_id(&info.revision)
        || !valid_name(&info.name)
        || info.count > MAX_ENTRIES
        || info.saved_at < 0
        || info.origin.len() > 128
        || info.source.len() > 128
    {
        return Err(damaged());
    }
    Ok(info)
}

fn checksum(metadata: &[u8], entries: &[u8]) -> [u8; 32] {
    Sha256::new()
        .chain_update(metadata)
        .chain_update([0])
        .chain_update(entries)
        .finalize()
        .into()
}

fn read(db: &Connection, id: &str, version: u32) -> Result<Copy, Error> {
    if !valid_id(id) || version == 0 {
        return Err(damaged());
    }
    let mut stmt = db
        .prepare_cached(
            "SELECT metadata,entries,checksum FROM snapshots WHERE id=?1 AND version=?2
         AND length(metadata)<=4096 AND length(entries)<=1600000",
        )
        .map_err(sql)?;
    let mut rows = stmt.query(params![id, version]).map_err(sql)?;
    let row = rows.next().map_err(sql)?.ok_or_else(damaged)?;
    let bytes = |i| {
        row.get_ref(i)
            .map_err(sql)?
            .as_blob()
            .map_err(|_| damaged())
    };
    let metadata = bytes(0)?;
    let entries = bytes(1)?;
    let version = decode_version(metadata, id, version)?;
    if entries.len() != version.count as usize * 16 || checksum(metadata, entries) != bytes(2)? {
        return Err(damaged());
    }
    let hashes = entries
        .as_chunks::<16>()
        .0
        .iter()
        .map(|hash| format!("{:032x}", u128::from_be_bytes(*hash)))
        .collect();
    Ok(Copy { version, hashes })
}

fn current(db: &Connection, id: &str) -> Result<u32, Error> {
    if !valid_id(id) {
        return Err(damaged());
    }
    db.query_row("SELECT version FROM heads WHERE id=?1", [id], |row| {
        row.get(0)
    })
    .map_err(sql)
}

fn list(db: &Connection, id: Option<&str>) -> Result<Vec<Version>, Error> {
    if id.is_some_and(|key| !valid_id(key)) {
        return Err(damaged());
    }
    let query = if id.is_some() {
        "SELECT id,version,metadata FROM snapshots WHERE id=?1 ORDER BY version DESC LIMIT ?2"
    } else {
        "SELECT heads.id,heads.version,metadata FROM heads LEFT JOIN snapshots USING(id,version)
         ORDER BY heads.id LIMIT ?2"
    };
    let mut stmt = db.prepare(query).map_err(sql)?;
    let mut rows = stmt.query(params![id, MAX_ROWS + 1]).map_err(sql)?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().map_err(sql)? {
        let id: String = row.get(0).map_err(sql)?;
        let version = row.get(1).map_err(sql)?;
        let data = row
            .get_ref(2)
            .map_err(sql)?
            .as_blob()
            .map_err(|_| damaged())?;
        if out.len() >= MAX_ROWS as usize || data.len() > 4096 {
            return Err(damaged());
        }
        out.push(decode_version(data, &id, version)?);
    }
    if let Some(key) = id {
        let latest = current(db, key)?;
        if latest as usize != out.len() || out.first().is_none_or(|row| row.version != latest) {
            return Err(damaged());
        }
    } else {
        out.sort_by_key(|info| std::cmp::Reverse(info.saved_at));
    }
    Ok(out)
}

// Verify the immutable preimage under BEGIN IMMEDIATE before promoting a
// version. Neither Toolbox nor standalone can pass the same precondition twice.
fn publish(db: &Connection, mut info: Version, hashes: &[String]) -> Result<Copy, Error> {
    if !valid_name(&info.name) || hashes.len() > MAX_ENTRIES as usize || info.version >= MAX_ROWS {
        return Err(Error::Operation(
            "Invalid collection name, size or version".into(),
        ));
    }
    info.version += 1;
    info.count = u32::try_from(hashes.len()).map_err(|_| damaged())?;
    info.saved_at = i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| damaged())?
            .as_millis(),
    )
    .map_err(|_| damaged())?;
    let metadata = serde_json::to_vec(&info).map_err(|_| damaged())?;
    let mut entries = Vec::with_capacity(hashes.len() * 16);
    for hash in hashes {
        let digest = osu_source::revision_md5(hash).ok_or_else(damaged)?;
        entries.extend_from_slice(&digest);
    }
    let sum = checksum(&metadata, &entries);
    db.execute(
        "INSERT INTO snapshots(id,version,metadata,entries,checksum) VALUES(?1,?2,?3,?4,?5)",
        params![info.id, info.version, metadata, entries, sum.as_slice()],
    )
    .map_err(sql)?;
    if info.version == 1 {
        db.execute("INSERT INTO heads VALUES(?1,1)", [&info.id])
            .map_err(sql)?;
    } else if db
        .execute(
            "UPDATE heads SET version=?2 WHERE id=?1 AND version=?3",
            params![info.id, info.version, info.version - 1],
        )
        .map_err(sql)?
        != 1
    {
        return Err(Error::Operation(STALE.into()));
    }
    let saved = read(db, &info.id, info.version)?;
    if saved.version != info
        || current(db, &info.id)? != info.version
        || !saved
            .hashes
            .iter()
            .zip(hashes)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
    {
        return Err(damaged());
    }
    Ok(saved)
}

impl Profile {
    /// List the latest local versions, newest first, including offline sources.
    ///
    /// # Errors
    /// Rejects unsafe storage, invalid metadata or more than 10,000 copies.
    pub fn collection_copies(&self) -> Result<Vec<Version>, Error> {
        list(&store(self)?, None)
    }

    /// List all versions of one copy, including its current version.
    ///
    /// # Errors
    /// Rejects unknown IDs, damaged history and storage failures.
    pub fn collection_history(&self, id: &str) -> Result<Vec<Version>, Error> {
        let mut db = store(self)?;
        let tx = db.transaction().map_err(sql)?;
        list(&tx, Some(id))
    }

    /// Open one verified historical or current version in full.
    ///
    /// # Errors
    /// Rejects unknown versions, invalid checksums and storage failures.
    pub fn collection_copy(&self, id: &str, version: u32) -> Result<Copy, Error> {
        read(&store(self)?, id, version)
    }

    /// Import a pinned game snapshot into the shared Toolbox data directory.
    ///
    /// # Errors
    /// Rejects stale sources, competing refreshes, invalid names or oversized
    /// collections. A failed write rolls back the import.
    pub fn create_collection_copy(
        &self,
        id: &str,
        revision: &str,
        name: &str,
    ) -> Result<Copy, Error> {
        if !valid_name(name) {
            return Err(Error::Operation("Invalid collection name".into()));
        }
        self.check_folders()?;
        let _publisher = self.catalog_writer()?;
        let db = self.read_published(false)?;
        let page = game_page(&db, id, revision, 0, MAX_ENTRIES)?;
        // The collection reader pins a stable revision computed over the
        // original name, a zero delimiter and all sixteen-byte occurrences.
        let mut state = md5::Context::new();
        state.consume(page.name.as_bytes());
        state.consume([0]);
        for hash in &page.hashes {
            state.consume(osu_source::revision_md5(hash).ok_or_else(damaged)?);
        }
        if format!("{:x}", state.finalize()) != revision {
            return Err(damaged());
        }
        self.insert_copy(
            name,
            &page.hashes,
            Some((page.source, page.origin, id, revision)),
        )
    }

    /// Create an independent Toolbox copy, including empty or unresolved collections.
    ///
    /// # Errors
    /// Rejects invalid names, malformed hashes, capacity and storage failures.
    pub fn create_collection_from_hashes(
        &self,
        name: &str,
        hashes: &[String],
    ) -> Result<Copy, Error> {
        if !valid_name(name)
            || hashes.len() > MAX_ENTRIES as usize
            || hashes.iter().any(|hash| !valid_id(hash))
        {
            return Err(Error::Operation(
                "Invalid collection name, size or hash".into(),
            ));
        }
        self.insert_copy(name, hashes, None)
    }

    fn insert_copy(
        &self,
        name: &str,
        hashes: &[String],
        game: Option<(String, String, &str, &str)>,
    ) -> Result<Copy, Error> {
        let mut copies = store(self)?;
        let tx = copies
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql)?;
        let count: u32 = tx
            .query_row("SELECT count(*) FROM heads", [], |row| row.get(0))
            .map_err(sql)?;
        if count >= MAX_ROWS {
            return Err(Error::Operation("Too many local copies".into()));
        }
        let key: String = tx
            .query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))
            .map_err(sql)?;
        // Local copies have no installation. Use the fresh identity for both
        // opaque provenance fields, never a fabricated game reference.
        let (source, origin, id, revision) =
            game.unwrap_or_else(|| (String::new(), "Toolbox".into(), &key, &key));
        let info = Version {
            id: key.clone(),
            version: 0,
            name: name.to_owned(),
            count: 0,
            saved_at: 0,
            source,
            origin,
            collection: id.to_owned(),
            revision: revision.to_owned(),
        };
        let saved = publish(&tx, info, hashes)?;
        tx.commit().map_err(sql)?;
        Ok(saved)
    }

    /// Save one ordered draft against the version the user previewed.
    ///
    /// # Errors
    /// Rejects a stale current version, invalid edits, unreadable backup or storage failure.
    pub fn save_collection_copy(
        &self,
        id: &str,
        expected: u32,
        name: &str,
        hashes: &[String],
    ) -> Result<Copy, Error> {
        if !valid_id(id) || !valid_name(name) || hashes.len() > MAX_ENTRIES as usize {
            return Err(Error::Operation("Invalid collection name or size".into()));
        }
        self.advance_copy(id, expected, |tx, mut info| {
            name.clone_into(&mut info.name);
            publish(tx, info, hashes)
        })
    }

    /// Restore an older verified snapshot as a new revision, retaining the pre-restore state.
    ///
    /// # Errors
    /// Rejects stale heads, unrelated or damaged backups and storage failures.
    pub fn restore_collection_copy(
        &self,
        id: &str,
        expected: u32,
        version: u32,
    ) -> Result<Copy, Error> {
        self.advance_copy(id, expected, |tx, mut info| {
            if version >= expected {
                return Err(damaged());
            }
            let backup = read(tx, id, version)?;
            info.name = backup.version.name;
            publish(tx, info, &backup.hashes)
        })
    }

    fn advance_copy(
        &self,
        id: &str,
        expected: u32,
        save: impl FnOnce(&Connection, Version) -> Result<Copy, Error>,
    ) -> Result<Copy, Error> {
        let mut db = store(self)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sql)?;
        if !valid_id(id) {
            return Err(damaged());
        }
        if current(&tx, id)? != expected {
            return Err(Error::Operation(STALE.into()));
        }
        let prior = read(&tx, id, expected)?;
        let saved = save(&tx, prior.version.clone())?;
        // Verify that publishing did not damage the retained preimage.
        if read(&tx, id, expected)? != prior {
            return Err(damaged());
        }
        tx.commit().map_err(sql)?;
        Ok(saved)
    }
}
