//! The shared catalog is a disposable accelerator. A failed cache open, read
//! or atomic publication must not prevent browsing the selected installation.

use super::{Error, GameSource, MAX_ENTRIES, Profile, checkpoint};
use osu_lazer::{Mapset, MapsetPreview};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use std::{path::Path, time::Duration};

pub(super) fn open(profile: &Profile) -> Option<Connection> {
    let db = profile.catalog_connection().ok()?;
    db.busy_timeout(Duration::from_millis(50)).ok()?;
    schema(&db).ok()?;
    Some(db)
}

pub(super) fn schema(db: &Connection) -> rusqlite::Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS catalog_sets_sources(
            installation TEXT PRIMARY KEY, revision BLOB NOT NULL, total INTEGER NOT NULL
        ) STRICT, WITHOUT ROWID;
        CREATE TABLE IF NOT EXISTS catalog_sets_lazer(
            installation TEXT NOT NULL, label TEXT NOT NULL, guid TEXT NOT NULL,
            folded TEXT NOT NULL, title TEXT NOT NULL, artist TEXT NOT NULL,
            mapper TEXT NOT NULL, background TEXT, title_original TEXT,
            PRIMARY KEY(installation,label,guid)
        ) STRICT, WITHOUT ROWID;
        CREATE TABLE IF NOT EXISTS catalog_sets_stable(
            installation TEXT NOT NULL, folder TEXT NOT NULL, folded TEXT NOT NULL,
            modified INTEGER, PRIMARY KEY(installation,folder)
        ) STRICT, WITHOUT ROWID;",
    )?;
    // Existing projections remain usable without reopening the Realm. The next
    // publication will also store the distinct Unicode title, when available.
    if !db.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('catalog_sets_lazer') WHERE name='title_original')",
        [],
        |row| row.get::<_, bool>(0),
    )? {
        db.execute_batch("ALTER TABLE catalog_sets_lazer ADD COLUMN title_original TEXT")?;
    }
    Ok(())
}

// The registry owner can revoke these rows while another host is browsing.
// Keep the stamp and both projections in a single transaction.
pub(crate) fn forget(db: &Connection, installation: &str) -> rusqlite::Result<()> {
    let tx = db.unchecked_transaction()?;
    schema(&tx)?;
    tx.execute(
        "DELETE FROM catalog_sets_sources WHERE installation=?1",
        [installation],
    )?;
    tx.execute(
        "DELETE FROM catalog_sets_stable WHERE installation=?1",
        [installation],
    )?;
    tx.execute(
        "DELETE FROM catalog_sets_lazer WHERE installation=?1",
        [installation],
    )?;
    tx.commit()
}

pub(super) struct Lookup<'a> {
    pub(super) installation: &'a str,
    pub(super) query: String,
    pub(super) offset: usize,
    pub(super) limit: usize,
}

// Folder labels are never stored in the shared song cache. Both the direct
// adapter and cached pages run this predicate before counting and paging.
pub(super) fn alias_matches(label: &str, query: &str) -> bool {
    let Some(alias) = osu_scores::title_reading(label) else {
        return false;
    };
    let compact = alias.replace(char::is_whitespace, "").to_lowercase();
    let original = label.to_lowercase();
    // Keep literal phrase search unchanged unless at least one term needs
    // the reading. A Japanese suffix must not loosen unrelated word order.
    let mut used_reading = false;
    for word in query.split_whitespace() {
        if !original.contains(word) {
            if !compact.contains(word) {
                return false;
            }
            used_reading = true;
        }
    }
    used_reading
}

impl Lookup<'_> {
    pub(super) fn matches(&self, label: &str) -> bool {
        self.query.is_empty()
            || label.to_lowercase().contains(&self.query)
            || alias_matches(label, &self.query)
    }

    pub(super) fn record(
        &self,
        tx: &Transaction<'_>,
        revision: &[u8],
        total: usize,
    ) -> rusqlite::Result<()> {
        tx.execute(
            "INSERT OR REPLACE INTO catalog_sets_sources(installation,revision,total)
             VALUES(?1,?2,?3)",
            params![self.installation, revision, total as i64],
        )?;
        Ok(())
    }

    fn read_lazer(
        &self,
        db: &mut Connection,
        revision: &[u8],
        cancel: &mut impl FnMut() -> bool,
    ) -> rusqlite::Result<Option<(Vec<MapsetPreview>, usize)>> {
        // Pin the stamp and rows to the same WAL snapshot, including the count
        // on an empty page. Don't accept a partially removed projection.
        let tx = db.transaction()?;
        let total: Option<u32> = tx
            .query_row(
                "SELECT total FROM catalog_sets_sources
             WHERE installation=?1 AND revision=?2
             AND total=(SELECT count(*) FROM catalog_sets_lazer WHERE installation=?1)",
                params![self.installation, revision],
                |row| row.get(0),
            )
            .optional()?;
        let Some(count) = total.filter(|&n| n as usize <= MAX_ENTRIES) else {
            return Ok(None);
        };
        // Match once while streaming in page order. Check cancellation on
        // misses too and only allocate metadata for the requested page.
        let filtered = !self.query.is_empty();
        let mut total = if filtered { 0 } else { count as usize };
        let mut stmt = tx.prepare(
            "SELECT guid,label,title,artist,mapper,background,title_original,instr(folded,?2)
             FROM catalog_sets_lazer WHERE installation=?1
             ORDER BY label,guid LIMIT ?3 OFFSET ?4",
        )?;
        let mut rows = stmt.query(params![
            self.installation,
            self.query,
            if filtered { -1 } else { self.limit as i64 },
            if filtered { 0 } else { self.offset as i64 }
        ])?;
        let mut result = Vec::with_capacity(self.limit);
        let mut scanned = 0_usize;
        while let Some(row) = rows.next()? {
            if scanned.is_multiple_of(64) && cancel() {
                return Ok(None);
            }
            scanned += 1;
            if filtered {
                if !row.get::<_, bool>(7)? && !alias_matches(row.get_ref(1)?.as_str()?, &self.query)
                {
                    continue;
                }
                total += 1;
                if total <= self.offset || result.len() == self.limit {
                    continue;
                }
            }
            // Bound cached text before copying it into the page. Each of the
            // two display labels can contain 4096 bytes plus " - " and " / ".
            if row.get_ref(0)?.as_str()?.len() != 36
                || row.get_ref(1)?.as_str()?.len() > 8201
                || row.get_ref(2)?.as_str()?.len() > 4096
                || row.get_ref(3)?.as_str()?.len() > 4096
                || row.get_ref(4)?.as_str()?.len() > 4096
                || row
                    .get_ref(6)?
                    .as_str_or_null()?
                    .is_some_and(|s| s.len() > 4096)
                || row
                    .get_ref(5)?
                    .as_str_or_null()?
                    .is_some_and(|s| s.len() != 64)
            {
                return Ok(None);
            }
            result.push(MapsetPreview {
                set: Mapset {
                    id: row.get(0)?,
                    title: row.get(1)?,
                },
                title: row.get(2)?,
                title_original: row.get(6)?,
                artist: row.get(3)?,
                mapper: row.get(4)?,
                background: row.get(5)?,
            });
        }
        Ok(Some((result, total)))
    }

    fn store_lazer(
        &self,
        db: &mut Connection,
        revision: &[u8],
        rows: &[MapsetPreview],
        cancel: &mut impl FnMut() -> bool,
    ) -> rusqlite::Result<bool> {
        let tx = db.transaction()?;
        tx.execute(
            "DELETE FROM catalog_sets_lazer WHERE installation=?1",
            [self.installation],
        )?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO catalog_sets_lazer(installation,label,guid,folded,title,artist,mapper,background,title_original)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            )?;
            for row in rows {
                if cancel() {
                    return Ok(false);
                }
                stmt.execute(params![
                    self.installation,
                    row.set.title,
                    row.set.id,
                    row.set.title.to_lowercase(),
                    row.title,
                    row.artist,
                    row.mapper,
                    row.background,
                    row.title_original
                ])?;
            }
        }
        self.record(&tx, revision, rows.len())?;
        if cancel() {
            return Ok(false);
        }
        tx.commit()?;
        Ok(true)
    }

    pub(super) fn lazer(
        &self,
        grant: &GameSource,
        db: Option<&mut Connection>,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<(Vec<MapsetPreview>, usize), Error> {
        let root = Path::new(&grant.root);
        let Some(db) = db else {
            return Ok(osu_lazer::mapset_page_matching(
                root,
                |label| self.matches(label),
                self.offset,
                self.limit,
                cancel,
            )?);
        };
        let revision = osu_lazer::revision(root)?;
        let mut stopped = false;
        let cached = self.read_lazer(db, &revision, &mut || {
            stopped = cancel();
            stopped
        });
        if stopped {
            return Err(Error::Cancelled);
        }
        if let Ok(Some(page)) = cached {
            if osu_lazer::revision(root)? != revision {
                return Err(Error::Changed);
            }
            return Ok(page);
        }
        let mut rows = osu_lazer::mapset_catalog(root, &mut *cancel)?;
        if osu_lazer::revision(root)? != revision {
            return Err(Error::Changed);
        }
        rows.sort_unstable_by(|a, b| {
            a.set
                .title
                .cmp(&b.set.title)
                .then_with(|| a.set.id.cmp(&b.set.id))
        });
        checkpoint(cancel)?;
        // A competing writer or unavailable database can only lose this cache
        // update. The already verified rows still satisfy the current request.
        if matches!(self.store_lazer(db, &revision, &rows, cancel), Ok(false)) {
            return Err(Error::Cancelled);
        }
        if !self.query.is_empty() {
            rows.retain(|row| {
                stopped = stopped || cancel();
                !stopped && self.matches(&row.set.title)
            });
            if stopped {
                return Err(Error::Cancelled);
            }
        }
        let total = rows.len();
        Ok((
            rows.into_iter()
                .skip(self.offset)
                .take(self.limit)
                .collect(),
            total,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapset_alias_matches_cached_lazer_labels_before_paging() -> rusqlite::Result<()> {
        let mut db = Connection::open_in_memory()?;
        schema(&db)?;
        let lookup = Lookup {
            installation: "a",
            query: "senbonzakura".into(),
            offset: 1,
            limit: 1,
        };
        let rows: Vec<_> = ["01 - 千本桜", "02 - 千本桜", "03 - Other"]
            .into_iter()
            .enumerate()
            .map(|(i, s)| MapsetPreview {
                set: Mapset {
                    id: format!("{i:036}"),
                    title: s.into(),
                },
                title: "Thousand blossoms".into(),
                title_original: Some(s.into()),
                artist: "Example".into(),
                mapper: "Someone".into(),
                background: None,
            })
            .collect();
        assert!(lookup.store_lazer(&mut db, b"demo", &rows, &mut || false)?);
        assert!(lookup.matches(&rows[0].set.title));
        assert!(!alias_matches("Mira - Glass Harbor カメラ", "mira harbor"));
        assert!(alias_matches("Mira - Glass Harbor カメラ", "mira kamera"));
        assert!(lookup.read_lazer(&mut db, b"demo", &mut || true)?.is_none());
        assert_eq!(
            lookup.read_lazer(&mut db, b"demo", &mut || false)?,
            Some((vec![rows[1].clone()], 2))
        );
        Ok(())
    }

    #[test]
    fn empty_generation_is_distinct_from_a_miss_and_survives_cancellation() -> rusqlite::Result<()>
    {
        let mut db = Connection::open_in_memory()?;
        schema(&db)?;
        let lookup = Lookup {
            installation: "first",
            query: String::new(),
            offset: 0,
            limit: 40,
        };
        assert_eq!(lookup.read_lazer(&mut db, b"v1", &mut || false)?, None);
        assert!(lookup.store_lazer(&mut db, b"v1", &[], &mut || false)?);
        assert!(!lookup.store_lazer(&mut db, b"v2", &[], &mut || true)?);
        assert_eq!(lookup.read_lazer(&mut db, b"v2", &mut || false)?, None);
        assert_eq!(
            lookup.read_lazer(&mut db, b"v1", &mut || false)?,
            Some((vec![], 0))
        );
        let other = Lookup {
            installation: "second",
            query: String::new(),
            ..lookup
        };
        assert_eq!(other.read_lazer(&mut db, b"v1", &mut || false)?, None);
        assert!(other.store_lazer(&mut db, b"v1", &[], &mut || false)?);
        forget(&db, lookup.installation)?;
        assert_eq!(lookup.read_lazer(&mut db, b"v1", &mut || false)?, None);
        assert_eq!(
            other.read_lazer(&mut db, b"v1", &mut || false)?,
            Some((vec![], 0))
        );
        Ok(())
    }
}
