//! Build the installation and ruleset projections in the publication transaction.

use crate::{Error, collections::sql, maps::LocalMap, mapsets};
use rusqlite::{Connection, Row, params};
use std::{collections::HashMap, path::Path};

pub(super) fn set_key(installation: &str, map: &mut LocalMap) -> Option<String> {
    if installation.starts_with("stable-") {
        let parent = Path::new(&map.path).parent()?;
        // A loose map directly in Songs, and files under arbitrary nested
        // directories, are installed but do not establish a saved set.
        if parent.parent()? != Path::new(&map.root) {
            return None;
        }
        return Some(mapsets::key(installation, parent));
    }
    let id = map.lazer_set.take()?;
    (installation.starts_with("lazer-")
        && id.len() == 36
        && id != "00000000-0000-0000-0000-000000000000"
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        }))
    .then_some(id)
}

fn text<'a>(row: &'a Row<'_>, index: usize) -> Result<&'a str, Error> {
    row.get_ref(index)
        .map_err(sql)?
        .as_str()
        .map_err(|_| Error::Unmanaged)
}

// Only one revision and one entry per installation remain live. Multiple
// indistinguishable copies in different folders cannot select either set.
#[derive(Default)]
struct Revision {
    hash: String,
    title: String,
    mode: Option<u8>,
    locations: HashMap<String, Option<String>>,
}

pub(super) fn publish(tx: &Connection) -> Result<(), Error> {
    // Keep existing catalog tables and positional inserts compatible with
    // other hosts. Never migrate a read-only catalog just to browse it.
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS catalog_modes(
             hash TEXT PRIMARY KEY, mode INTEGER NOT NULL CHECK(mode BETWEEN 0 AND 3)
         ) WITHOUT ROWID;
         CREATE TABLE IF NOT EXISTS catalog_sets(
             installation TEXT NOT NULL, set_key TEXT NOT NULL, hash TEXT NOT NULL,
             PRIMARY KEY(installation,set_key,hash)
         ) WITHOUT ROWID;
         CREATE INDEX IF NOT EXISTS catalog_sets_by_hash ON catalog_sets(hash,installation,set_key);
         CREATE TABLE IF NOT EXISTS catalog_online(
             beatmap_id INTEGER NOT NULL, installation TEXT NOT NULL, hash TEXT NOT NULL,
             PRIMARY KEY(beatmap_id,installation,hash)
         ) WITHOUT ROWID;
         DELETE FROM catalog_online;
         CREATE TABLE IF NOT EXISTS catalog_order(
            hash TEXT PRIMARY KEY, artist TEXT NOT NULL, difficulty TEXT NOT NULL
         ) WITHOUT ROWID;
         CREATE INDEX IF NOT EXISTS by_catalog_artist ON catalog_order(artist,hash);
         CREATE INDEX IF NOT EXISTS by_catalog_difficulty ON catalog_order(difficulty,hash);
         DELETE FROM catalog_order;
         DELETE FROM catalog_modes;
         DELETE FROM catalog_sets;
         DELETE FROM catalog_revisions;
         DELETE FROM catalog_members;",
    )
    .map_err(sql)?;
    let mut order = tx
        .prepare("INSERT INTO catalog_order VALUES(?1,?2,?3)")
        .map_err(sql)?;
    let mut revision = tx
        .prepare("INSERT INTO catalog_revisions VALUES(?1,?2,?3)")
        .map_err(sql)?;
    let mut mode = tx
        .prepare("INSERT INTO catalog_modes VALUES(?1,?2)")
        .map_err(sql)?;
    let mut member = tx
        .prepare("INSERT INTO catalog_members VALUES(?1,?2,?3)")
        .map_err(sql)?;
    let mut online = tx
        .prepare("INSERT OR IGNORE INTO catalog_online VALUES(?1,?2,?3)")
        .map_err(sql)?;
    let mut set = tx
        .prepare("INSERT INTO catalog_sets VALUES(?1,?2,?3)")
        .map_err(sql)?;
    let mut finish = |item: &mut Revision| -> Result<(), Error> {
        if let Some(native @ 0..=3) = item.mode {
            mode.execute(params![item.hash, native]).map_err(sql)?;
        }
        for (installation, key) in item.locations.drain() {
            member
                .execute(params![installation, item.title, item.hash])
                .map_err(sql)?;
            if let Some(key) = key {
                set.execute(params![installation, key, item.hash])
                    .map_err(sql)?;
            }
        }
        Ok(())
    };
    let mut q = tx
        .prepare(
            "SELECT b.hash,b.data,g.installation,b.root,b.path
         FROM beatmap_files b JOIN catalog_roots g ON g.root=b.root
         ORDER BY b.hash,b.path",
        )
        .map_err(sql)?;
    let mut rows = q.query([]).map_err(sql)?;
    let mut item = Revision::default();
    while let Some(row) = rows.next().map_err(sql)? {
        let hash = text(row, 0)?;
        let mut map = super::decode(text(row, 1)?.as_bytes())?;
        let installation = text(row, 2)?;
        if map.hash != hash || map.root != text(row, 3)? || map.path != text(row, 4)? {
            return Err(Error::Unmanaged);
        }
        if item.hash != hash {
            finish(&mut item)?;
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
            order
                .execute(params![
                    hash,
                    map.artist.to_lowercase(),
                    map.difficulty.to_lowercase()
                ])
                .map_err(sql)?;
            item.hash = hash.to_owned();
            item.title = map.title.to_lowercase();
            item.mode = map.mode;
            revision
                .execute(params![hash, terms, item.title])
                .map_err(sql)?;
        } else if item.mode != map.mode {
            item.mode = None;
        }
        if let Some(id) = map.beatmap_id {
            online
                .execute(params![id, installation, hash])
                .map_err(sql)?;
        }
        let key = set_key(installation, &mut map);
        item.locations
            .entry(installation.to_owned())
            .and_modify(|known| {
                if *known != key {
                    *known = None;
                }
            })
            .or_insert(key);
    }
    finish(&mut item)
}
