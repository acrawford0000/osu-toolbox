//! Installation-scoped, read-only collection snapshots shared by every consumer.
use crate::{Error, Profile, library, scan::Controller, sources};
use rusqlite::{Connection, OptionalExtension, params};
use std::{collections::HashMap, path::Path};

/// A lightweight picker entry. Membership is transferred only on explicit selection.
#[derive(Debug, serde::Serialize)]
pub struct CollectionInfo {
    /// Opaque, installation-scoped collection key.
    pub id: String,
    /// Display name. Original full names remain on disk.
    pub name: String,
    /// Game client that owns this collection, independent of the display label.
    pub client: crate::Client,
    /// Client, installation position and collection position, without local paths.
    pub source: String,
    /// Number of distinct difficulty revisions, including missing files.
    pub count: u32,
    /// Hash of the ordered contents, independent of filesystem timestamps.
    pub revision: String,
}

pub(super) fn origin(kind: &str, index: usize, ordinal: u32) -> String {
    format!(
        "osu!{} {} · #{}",
        kind,
        index + 1,
        ordinal.saturating_add(1)
    )
}

pub(crate) fn schema(db: &Connection) -> Result<(), String> {
    db.execute_batch(
        "
      CREATE TABLE IF NOT EXISTS game_collections(
        id TEXT PRIMARY KEY, source TEXT NOT NULL, ordinal INTEGER NOT NULL, name TEXT NOT NULL,
        revision TEXT NOT NULL, member_count INTEGER NOT NULL, origin TEXT NOT NULL);
      CREATE INDEX IF NOT EXISTS collections_by_source ON game_collections(source,ordinal);
      CREATE TABLE IF NOT EXISTS collection_entries(
        list TEXT NOT NULL, position INTEGER NOT NULL, hash BLOB NOT NULL CHECK(length(hash)=16),
        PRIMARY KEY(list,position)) WITHOUT ROWID;
      CREATE INDEX IF NOT EXISTS collection_by_hash ON collection_entries(list,hash);",
    )
    .map_err(|e| e.to_string())
}

struct Incoming {
    identity: String,
    name: String,
    hashes: Vec<[u8; 16]>,
    origin: String,
}

pub(crate) fn forget(tx: &Connection, source: &str) -> rusqlite::Result<()> {
    tx.execute("DELETE FROM collection_entries WHERE list IN (SELECT id FROM game_collections WHERE source=?1)",[source])?;
    tx.execute("DELETE FROM game_collections WHERE source=?1", [source])?;
    Ok(())
}

fn replace(
    tx: &rusqlite::Transaction<'_>,
    source: &str,
    rows: impl Iterator<Item = Incoming>,
    ctl: &Controller,
) -> Result<(), String> {
    let mut entry = tx
        .prepare("INSERT INTO collection_entries VALUES(?1,?2,?3)")
        .map_err(|e| e.to_string())?;
    let mut written = 0;
    let mut kept = std::collections::HashSet::new();
    for (index, item) in rows.enumerate() {
        ctl.checkpoint("Reading collections", index, 0)?;
        let id = format!("{:x}", md5::compute(format!("{source}:{}", item.identity)));
        let mut state = md5::Context::new();
        state.consume(item.name.as_bytes());
        state.consume([0]);
        state.consume(item.hashes.as_flattened());
        let revision = format!("{:x}", state.finalize());
        kept.insert(id.clone());
        let ordinal = i64::try_from(index).map_err(|e| e.to_string())?;
        let existing: Option<String> = tx
            .query_row(
                "SELECT revision FROM game_collections WHERE id=?1",
                [&id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if existing.as_deref() == Some(&revision) {
            tx.execute(
                "UPDATE game_collections SET ordinal=?2,origin=?3
                 WHERE id=?1 AND (ordinal<>?2 OR origin<>?3)",
                params![id, ordinal, item.origin],
            )
            .map_err(|e| e.to_string())?;
            continue;
        }
        tx.execute("DELETE FROM collection_entries WHERE list=?1", [&id])
            .map_err(|e| e.to_string())?;
        for (pos, hash) in item.hashes.iter().enumerate() {
            if written % 2048 == 0 {
                ctl.checkpoint("Saving collection members", written, 0)?
            }
            entry
                .execute(params![
                    id,
                    i64::try_from(pos).map_err(|e| e.to_string())?,
                    hash.as_slice()
                ])
                .map_err(|e| e.to_string())?;
            written += 1;
        }
        tx.execute(
            "INSERT OR REPLACE INTO game_collections VALUES(?1,?2,?3,?4,?5,
          (SELECT count(DISTINCT hash) FROM collection_entries WHERE list=?1),?6)",
            params![id, source, ordinal, item.name, revision, item.origin],
        )
        .map_err(|e| e.to_string())?;
    }
    let mut stmt = tx
        .prepare("SELECT id FROM game_collections WHERE source=?1")
        .map_err(|e| e.to_string())?;
    let ids = stmt
        .query_map([source], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    for id in ids.iter().filter(|id| !kept.contains(*id)) {
        tx.execute("DELETE FROM collection_entries WHERE list=?1", [id])
            .map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM game_collections WHERE id=?1", [id])
            .map_err(|e| e.to_string())?;
    }
    ctl.checkpoint("Saving collection members", written, written)
}

pub(crate) fn stable(
    db: &Connection,
    root: &Path,
    ctl: &Controller,
    refresh: &mut crate::catalog::Refresh,
) -> Result<(), String> {
    let key = sources::key("stable", root);
    if osu_media::directory(root).is_none() {
        return Err("Unavailable stable folder".into());
    }
    let file = root.join("collection.db");
    let Some(path) = osu_media::safe_file(root, Path::new("collection.db")) else {
        // A missing file can mean a disconnected drive or an in-progress atomic replace.
        let has_prior: bool = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM game_collections WHERE source=?1)",
                [&key],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if has_prior
            || !std::fs::symlink_metadata(file)
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            return Err("Collection file unavailable".into());
        }
        // Fresh disposable staging has no prior rows even when another host
        // has published this source. Only a valid empty database clears it.
        refresh.keep_collections.push(key);
        return Ok(());
    };
    let before = library::stamp(&path)?;
    let data = osu_stable::collections(&path).map_err(|e| e.to_string())?;
    let tx = db.unchecked_transaction().map_err(|e| e.to_string())?;
    let mut seen = HashMap::new();
    let rows = data.collections.into_iter().map(|item| {
        let key = md5::compute(item.name.as_bytes()).0;
        let occurrence = seen.entry(key).or_insert(0_usize);
        *occurrence += 1;
        Incoming {
            identity: format!("{:x}-{occurrence}", md5::Digest(key)),
            origin: data.version.to_string(),
            name: item.name,
            hashes: item.hashes,
        }
    });
    replace(&tx, &key, rows, ctl)?;
    if before != library::stamp(&path)? {
        return Err("Stable collections changed during import".into());
    }
    tx.commit().map_err(|e| e.to_string())
}

pub(crate) fn lazer(
    tx: &rusqlite::Transaction<'_>,
    source: &str,
    lists: Vec<osu_lazer::Collection>,
    ctl: &Controller,
) -> Result<(), String> {
    replace(
        tx,
        source,
        lists.into_iter().map(|item| Incoming {
            identity: item.id.clone(),
            origin: format!("{}:{}", item.id, item.last_modified_ms),
            name: item.name,
            hashes: item.hashes,
        }),
        ctl,
    )
}

impl Profile {
    /// Read collection labels and revision identifiers from configured installations.
    ///
    /// # Errors
    /// Rejects a damaged or oversized picker projection.
    pub fn collections(&self) -> Result<Vec<CollectionInfo>, Error> {
        self.check_folders()?;
        let db = self.read_published(false)?;
        let mut out = Vec::new();
        let mut stmt = db
            .prepare(
                "SELECT id,substr(name,1,128),member_count,revision,ordinal
             FROM game_collections WHERE source=?1 ORDER BY ordinal",
            )
            .map_err(sql)?;
        for (i, src) in sources::list(&db)?.iter().enumerate() {
            let client = match src.kind.as_str() {
                "stable" => crate::Client::Stable,
                "lazer" => crate::Client::Lazer,
                _ => return Err("Unknown collection client".to_string().into()),
            };
            let scope = src.id();
            let rows = stmt
                .query_map([scope], |r| {
                    let ordinal: u32 = r.get(4)?;
                    let name: String = r.get(1)?;
                    Ok(CollectionInfo {
                        client,
                        id: r.get(0)?,
                        name: if name.trim().is_empty() {
                            "Untitled".into()
                        } else {
                            name
                        },
                        count: r.get(2)?,
                        revision: r.get(3)?,
                        source: origin(&src.kind, i, ordinal),
                    })
                })
                .map_err(sql)?;
            for row in rows {
                if out.len() >= 50_000 {
                    return Err("Too many collection names".to_string().into());
                }
                out.push(row.map_err(sql)?);
            }
        }
        Ok(out)
    }

    // The atlas has a single collection field. Carry the immutable version in
    // this key and cross-check it when a consumer also supplies a revision.
    pub(crate) fn copy_filter(
        &self,
        key: &str,
        expected: Option<&str>,
    ) -> Result<Option<Vec<String>>, Error> {
        let Some(pin) = key.strip_prefix("copy:") else {
            return Ok(None);
        };
        let (id, number) = pin.split_once(':').ok_or(Error::Unmanaged)?;
        let version = number.parse::<u32>().map_err(|_| Error::Unmanaged)?;
        if osu_source::revision_md5(id).is_none()
            || number != version.to_string()
            || expected.is_some_and(|revision| revision != number)
        {
            return Err(Error::Unmanaged);
        }
        Ok(Some(self.collection_copy(id, version)?.hashes))
    }

    /// Selected, sorted, unique MD5s packed in network byte order for a query worker.
    ///
    /// # Errors
    /// Rejects a removed collection, stale revision or invalid row/count.
    pub fn collection_members(&self, id: &str, revision: &str) -> Result<Vec<u8>, Error> {
        if let Some(mut hashes) = self.copy_filter(id, Some(revision))? {
            hashes.sort_unstable();
            hashes.dedup();
            let mut bytes = Vec::with_capacity(hashes.len() * 16);
            for hash in hashes {
                bytes.extend_from_slice(&osu_source::revision_md5(&hash).ok_or(Error::Unmanaged)?);
            }
            return Ok(bytes);
        }
        if osu_source::revision_md5(id).is_none() || osu_source::revision_md5(revision).is_none() {
            return Err("Invalid collection".to_string().into());
        }
        self.check_folders()?;
        let tx = self.read_published(false)?;
        let n: u32 = tx
            .query_row(
                "SELECT member_count FROM game_collections WHERE id=?1 AND revision=?2",
                params![id, revision],
                |r| r.get(0),
            )
            .map_err(sql)?;
        if n > 2_000_000 {
            return Err("Too many collection members".to_string().into());
        }
        let n = usize::try_from(n).map_err(|e| e.to_string())?;
        let mut out = Vec::with_capacity(n * 16);
        let mut stmt = tx
            .prepare("SELECT DISTINCT hash FROM collection_entries WHERE list=?1 ORDER BY hash")
            .map_err(sql)?;
        let mut rows = stmt.query([id]).map_err(sql)?;
        while let Some(row) = rows.next().map_err(sql)? {
            let hash: [u8; 16] = row.get(0).map_err(sql)?;
            if out.len() >= n * 16 {
                return Err("Invalid collection count".to_string().into());
            }
            out.extend_from_slice(&hash);
        }
        if out.len() != n * 16 {
            return Err("Incomplete collection".to_string().into());
        }
        Ok(out)
    }
}

pub(crate) fn sql(e: rusqlite::Error) -> Error {
    Error::Operation(e.to_string())
}

impl Profile {
    /// Refresh collection files independently of scores, installed maps and media.
    /// Each successful source replaces only its own snapshot.
    ///
    /// # Errors
    /// Rejects competing jobs or an unreadable local index. Source-specific errors
    /// preserve that source’s last complete list and increment the warning count.
    pub fn refresh_collections(&self) -> Result<crate::MusicReport, Error> {
        self.edit_media(|| {
            let _publisher = self.catalog_writer()?;
            let mut changes = crate::catalog::Refresh::default();
            let report = self.index_collections(&mut changes)?;
            self.publish_catalog(true, &changes)?;
            Ok(report)
        })
    }

    fn index_collections(
        &self,
        changes: &mut crate::catalog::Refresh,
    ) -> Result<crate::MusicReport, Error> {
        let mut db = library::db(self.database())?;
        let control = Controller::default();
        let mut warnings = 0;
        for source in sources::list(&db)? {
            if !source.available() {
                changes.keep_collections.push(source.id());
                warnings += 1;
                continue;
            }
            let root = Path::new(&source.root);
            let mut refresh = || -> Result<(), String> {
                if source.kind == "stable" {
                    return stable(&db, root, &control, changes);
                }
                let key = sources::key("lazer", root);
                let rows = osu_lazer::collections(root, || false).map_err(|e| e.to_string())?;
                let tx = db.transaction().map_err(|e| e.to_string())?;
                lazer(&tx, &key, rows, &control)?;
                tx.commit().map_err(|e| e.to_string())
            };
            if refresh().is_err() {
                changes.keep_collections.push(source.id());
                warnings += 1;
            }
        }
        Ok(crate::MusicReport { warnings })
    }
}

impl Profile {
    // Only project verified aliases into the worker. Keep original imported
    // identifiers intact for calculations, replay export and recovery.
    pub(super) fn resolve_revisions(&self, scores: &mut [library::Score]) -> Result<(), Error> {
        if !scores.iter().any(|s| s.map_hash.len() == 64) {
            return Ok(());
        }
        Self::project_revisions(&self.music_reader()?, scores)
    }

    pub(super) fn project_revisions(
        db: &rusqlite::Connection,
        scores: &mut [library::Score],
    ) -> Result<(), Error> {
        let mut lookup = db
            .prepare("SELECT md5 FROM verified_revisions WHERE sha=?1")
            .map_err(sql)?;
        for score in scores
            .iter_mut()
            .filter(|s| s.map_hash.len() == 64 && s.source == "lazer")
        {
            if let Some(md5) = lookup
                .query_row([score.map_hash.to_ascii_lowercase()], |row| {
                    row.get::<_, String>(0)
                })
                .optional()
                .map_err(sql)?
            {
                score.map_hash = md5;
            }
        }
        Ok(())
    }
}
