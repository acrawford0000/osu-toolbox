//! The shared catalog stores derived labels only. A republished map index,
//! interrupted import or missing installation cannot erase exact revision work.
use super::{PatternSource, Revision, Revisions, community};
use crate::{Error, collections::sql};
use rusqlite::{Connection, params};

// This value cannot be a tag. An ordinary blank or invalid CSV is never
// interpreted as confirmation that a community label was removed.
const REMOVED: &str = "[]";

pub(super) fn initialize(db: &Connection) -> Result<(), Error> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS pattern_community(
             hash TEXT PRIMARY KEY, updated INTEGER NOT NULL,
             mode INTEGER CHECK(mode BETWEEN 0 AND 3), tags TEXT NOT NULL
         ) WITHOUT ROWID;
         CREATE TABLE IF NOT EXISTS pattern_estimates(
             hash TEXT NOT NULL, version TEXT NOT NULL,
             mode INTEGER NOT NULL CHECK(mode BETWEEN 0 AND 3), tags TEXT NOT NULL,
             PRIMARY KEY(hash,version)
         ) WITHOUT ROWID;",
    )
    .map_err(sql)
}

pub(super) fn load(db: Option<&Connection>, revisions: &mut Revisions) -> Result<(), Error> {
    for (hash, record) in revisions.iter_mut() {
        if let Some(tags) = community::bundled(hash) {
            record.community = Some((community::UPDATED, tags));
            record.changed = Some(PatternSource::Community);
        }
    }
    let Some(db) = db else {
        return Ok(());
    };
    let tx = db.unchecked_transaction().map_err(sql)?;
    let ready: bool = tx
        .query_row(
            "SELECT count(*)=2 FROM sqlite_master WHERE type='table'
         AND name IN ('pattern_estimates','pattern_community')",
            [],
            |r| r.get(0),
        )
        .map_err(sql)?;
    if !ready {
        return Ok(());
    }
    let mut query = tx
        .prepare(
            "SELECT c.updated,c.mode,c.tags,e.mode,e.tags FROM (SELECT ?1 AS hash) k
         LEFT JOIN pattern_community c ON c.hash=k.hash AND c.updated BETWEEN ?2 AND ?3
             AND length(CAST(c.tags AS BLOB)) BETWEEN 1 AND 2048
         LEFT JOIN pattern_estimates e ON e.hash=k.hash AND e.version=?4
             AND length(CAST(e.tags AS BLOB))<=2048",
        )
        .map_err(sql)?;
    let latest = community::latest();
    // Check aggregate bytes before expanding potentially damaged CSV rows
    // into many owned strings. Current model results fit well below this.
    let mut remaining = 32_usize << 20;
    for (hash, record) in revisions {
        let mut rows = query
            .query(params![
                hash,
                community::UPDATED,
                latest,
                osu_patterns::VERSION
            ])
            .map_err(sql)?;
        let row = rows.next().map_err(sql)?.ok_or(Error::Unmanaged)?;
        for column in [2, 4] {
            if let Ok(csv) = row.get_ref(column).map_err(sql)?.as_bytes() {
                remaining = remaining.checked_sub(csv.len()).ok_or_else(|| {
                    Error::Operation("Gameplay tag cache exceeds the read limit".into())
                })?;
            }
        }
        if let Ok(updated) = row.get::<_, i64>(0)
            && let Some(tags) = community_tags(row)
            && (updated > community::UPDATED
                || matches!(&record.community, Some((_, bundled)) if *bundled == tags))
        {
            record.community = Some((updated, tags));
            record.native = record.native.or_else(|| mode(row, 1));
            record.changed = None;
        }
        if let Some(mode) = mode(row, 3)
            && record.native.is_none_or(|known| known == mode)
            && let Some(tags) = decode(row, 4)
        {
            record.native = Some(mode);
            record.estimate = Some(tags);
        }
    }
    Ok(())
}

fn community_tags(row: &rusqlite::Row<'_>) -> Option<Vec<String>> {
    if row.get_ref(2).ok()?.as_str().ok()? == REMOVED {
        Some(Vec::new())
    } else {
        decode(row, 2).filter(|tags| !tags.is_empty())
    }
}

fn mode(row: &rusqlite::Row<'_>, column: usize) -> Option<u8> {
    row.get::<_, u8>(column).ok().filter(|&mode| mode <= 3)
}

fn decode(row: &rusqlite::Row<'_>, column: usize) -> Option<Vec<String>> {
    let csv = row.get_ref(column).ok()?.as_str().ok()?;
    if csv.ends_with(',') {
        return None;
    }
    let mut tags = Vec::new();
    for name in csv.split_terminator(',') {
        if !community::known(name) || tags.iter().any(|tag| tag == name) {
            return None;
        }
        tags.push(name.to_owned());
    }
    Some(tags)
}

pub(super) fn save<'a>(
    db: &mut Connection,
    rows: impl Iterator<Item = (&'a String, &'a Revision)>,
) -> Result<(), Error> {
    let mut changes = rows
        .filter_map(|(hash, entry)| Some((hash, entry, entry.changed?)))
        .peekable();
    if changes.peek().is_none() {
        return Ok(());
    }
    let tx = db.transaction().map_err(sql)?;
    for (hash, record, source) in changes {
        match source {
            PatternSource::Community => {
                let (stamp, tags) = record.community.as_ref().ok_or(Error::Unmanaged)?;
                let csv = if tags.is_empty() {
                    REMOVED.to_owned()
                } else {
                    tags.join(",")
                };
                tx.prepare_cached(
                    "INSERT INTO pattern_community VALUES(?1,?2,?3,?4)
                     ON CONFLICT(hash) DO UPDATE SET updated=excluded.updated,
                         mode=coalesce(excluded.mode,mode),tags=excluded.tags
                     WHERE excluded.updated>=updated",
                )
                .map_err(sql)?
                .execute(params![hash, stamp, record.native, csv])
                .map_err(sql)?;
            }
            PatternSource::Estimated => {
                let tags = record.estimate.as_ref().ok_or(Error::Unmanaged)?;
                tx.prepare_cached("INSERT OR REPLACE INTO pattern_estimates VALUES(?1,?2,?3,?4)")
                    .map_err(sql)?
                    .execute(params![
                        hash,
                        osu_patterns::VERSION,
                        record.native,
                        tags.join(",")
                    ])
                    .map_err(sql)?;
            }
        }
    }
    tx.commit().map_err(sql)
}
