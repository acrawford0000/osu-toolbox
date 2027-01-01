//! Profile-backed, paged song lookup. No decoded audio or score rows in this index.
use crate::{
    Error, Profile,
    collections::{self, sql},
    library, maps, replays, scan, sources,
};
use rayon::prelude::*;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::Path};

/// An opaque revision and display fields, suitable for any Toolbox window.
#[derive(Debug, Serialize)]
pub struct Song {
    /// MD5 of an installed difficulty with this audio.
    pub id: String,
    /// The map's preferred title.
    pub title: String,
    /// Estimated romaji, separate from the original and supplied title.
    #[serde(rename = "titleReading", skip_serializing_if = "Option::is_none")]
    pub title_reading: Option<String>,
    /// Mapper-provided title, when present on the indexed revision.
    #[serde(rename = "titleRomanized", skip_serializing_if = "Option::is_none")]
    pub title_romanized: Option<String>,
    /// Artist from the map.
    pub artist: String,
}

/// A page of unique local tracks, with a total for queue navigation.
#[derive(Debug, Serialize)]
pub struct SongPage {
    /// Count of matching audio references.
    pub total: u32,
    /// Changes when the song catalog or selected collection changes.
    pub revision: String,
    /// Up to 100 matching tracks.
    pub tracks: Vec<Song>,
}

/// A query also serves as a compact playback queue description.
#[derive(Default, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SongQuery {
    /// Space-separated title and artist terms.
    pub search: String,
    /// Empty for all music, otherwise an opaque collection key.
    pub collection: String,
    /// Zero-based offset in this order.
    pub offset: usize,
    /// Page size from 1 to 100.
    pub limit: usize,
    /// Zero for normal order, otherwise a fixed shuffle order for this queue.
    pub seed: u32,
}

/// Nonfatal scan warnings. Diagnostics and local paths remain native.
#[derive(Debug, Serialize)]
pub struct MusicReport {
    /// Number of unavailable installations or indexing warnings.
    pub warnings: usize,
}

pub(super) fn schema(c: &Connection) -> Result<(), String> {
    c.execute_batch("
        CREATE TABLE IF NOT EXISTS music_songs(
           asset TEXT PRIMARY KEY,hash TEXT NOT NULL,title TEXT NOT NULL,artist TEXT NOT NULL,
           terms TEXT NOT NULL,random_key INTEGER NOT NULL);
        CREATE INDEX IF NOT EXISTS song_order ON music_songs(title COLLATE NOCASE,artist COLLATE NOCASE,asset);
        CREATE INDEX IF NOT EXISTS song_shuffle ON music_songs(random_key);
        CREATE TABLE IF NOT EXISTS music_maps(hash TEXT PRIMARY KEY,asset TEXT NOT NULL) WITHOUT ROWID;"
    ).map_err(|e|e.to_string())
}

// Stream the existing map index, grouping difficulties by their audio reference.
// Duplicate revisions across installations choose the first available copy.
// No directory traversal, game database decoding or audio hashing at query time.
fn projection(
    tx: &Connection,
    session: &scan::Session<'_>,
    mut visit: impl FnMut(&maps::LocalMap, &str, &str, u32) -> Result<(), String>,
) -> Result<String, String> {
    let roots = maps::media_roots(tx)?;
    // Stable maps store canonical paths. The picker can omit a Windows verbatim
    // prefix or use a macOS alias. Always validate files under a granted root.
    let canonical: HashMap<_, _> = roots
        .iter()
        .filter_map(|root| Some((osu_media::directory(root)?, root)))
        .collect();
    let mut read = tx
        .prepare("SELECT data FROM beatmap_files WHERE present=1 ORDER BY hash,path")
        .map_err(|e| e.to_string())?;
    let mut rows = read
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    let mut n = 0usize;
    let mut previous = String::new();
    let mut revision = md5::Context::new();
    loop {
        session.control.checkpoint("Indexing music", n, 0)?;
        let batch = rows
            .by_ref()
            .take(512)
            .map(|row| {
                let encoded = row.map_err(|e| e.to_string())?;
                serde_json::from_str::<maps::LocalMap>(&encoded).map_err(|e| e.to_string())
            })
            .collect::<Result<Vec<_>, _>>()?;
        if batch.is_empty() {
            break;
        }
        n += batch.len();
        // Probe audio in parallel. Keep the SQL order so a duplicate revision
        // always selects the same first playable copy, even across batches.
        let checked: Vec<_> = session.pool.install(|| {
            batch
                .par_chunk_by(|a, b| a.hash == b.hash)
                .filter(|group| group[0].hash != previous)
                .filter_map(|group| {
                    group.iter().find_map(|map| {
                        let audio = Path::new(map.audio.as_deref()?);
                        let file = if let Some(root) = canonical.get(Path::new(&map.root)) {
                            maps::safe_file(root, audio)
                        } else {
                            maps::resolve_cached(&roots, Some(&map.root), audio)
                        }?;
                        Some((map, md5::compute(file.as_os_str().as_encoded_bytes())))
                    })
                })
                .collect()
        });
        for (map, digest) in checked {
            let asset = format!("{digest:x}");
            let random =
                u32::from_le_bytes([digest[0], digest[1], digest[2], digest[3]]) & 0x7fff_ffff;
            let terms = format!(
                "{} {} {} {}",
                map.title,
                map.artist,
                map.title_romanized.as_deref().unwrap_or_default(),
                map.artist_romanized.as_deref().unwrap_or_default()
            )
            .to_lowercase();
            // Include every difficulty mapping, even those sharing a song. A
            // collection can reference a different difficulty of the same set.
            for field in [&map.hash, &asset, &map.title, &map.artist, &terms] {
                revision.consume(field.len().to_le_bytes());
                revision.consume(field.as_bytes());
            }
            visit(map, &asset, &terms, random)?;
            previous.clone_from(&map.hash);
        }
    }
    session.control.checkpoint("Indexing music", n, n)?;
    Ok(format!("{:x}", revision.finalize()))
}

// Audio can disappear or arrive separately from the .osu file. Only probe it
// during an inventory pass. A match needs no write to the music tables.
pub(super) fn is_current(db: &Connection, session: &scan::Session<'_>) -> Result<bool, String> {
    let saved = sources::checked_value(db, "music_revision")?;
    Ok(saved == Some(projection(db, session, |_, _, _, _| Ok(()))?))
}

pub(super) fn rebuild(
    tx: &rusqlite::Transaction<'_>,
    session: &scan::Session<'_>,
) -> Result<(), String> {
    tx.execute_batch("DELETE FROM music_maps; DELETE FROM music_songs;")
        .map_err(|e| e.to_string())?;
    let mut insert = tx
        .prepare("INSERT OR IGNORE INTO music_songs VALUES(?1,?2,?3,?4,?5,?6)")
        .map_err(|e| e.to_string())?;
    let mut link = tx
        .prepare("INSERT OR IGNORE INTO music_maps VALUES(?1,?2)")
        .map_err(|e| e.to_string())?;
    let revision = projection(tx, session, |map, asset, terms, random| {
        insert
            .execute(params![
                asset, map.hash, map.title, map.artist, terms, random
            ])
            .map_err(|e| e.to_string())?;
        link.execute(params![map.hash, asset])
            .map_err(|e| e.to_string())?;
        Ok(())
    })?;
    tx.execute(
        "INSERT OR REPLACE INTO metadata VALUES('music_revision',?1)",
        [revision],
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT OR REPLACE INTO metadata VALUES('music_generation',?1)",
        [sources::value(tx, "map_index_generation").unwrap_or_default()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

impl Profile {
    pub(super) fn music_reader(&self) -> Result<Connection, Error> {
        Self::reader_at(self.database())
    }
    pub(super) fn reader_at(path: &Path) -> Result<Connection, Error> {
        let db = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY
                | OpenFlags::SQLITE_OPEN_NO_MUTEX
                | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )
        .map_err(sql)?;
        db.busy_timeout(std::time::Duration::from_secs(2))
            .map_err(sql)?;
        // Large sorts can spill to disk without retaining a second library in RAM.
        db.pragma_update(None, "temp_store", "FILE").map_err(sql)?;
        crate::catalog::overlay::attach(&db, path)?;
        Ok(db)
    }

    /// Update the shared on-disk map, audio and collection indexes without loading scores.
    ///
    /// # Errors
    /// Rejects a competing write, storage or scan failure.
    pub fn refresh_music(&self) -> Result<MusicReport, Error> {
        self.refresh_beatmaps_with(&scan::BeatmapRefresh::default())
    }

    /// Refresh the shared beatmap catalog on a blocking worker without importing scores.
    ///
    /// Pass a new [handle](crate::BeatmapRefresh) for each attempt. Cancellation
    /// leaves the last published snapshot readable by every host.
    ///
    /// # Errors
    /// Returns [`Error::Busy`] for competing jobs or a reused handle, an
    /// [`Error::Operation`] on cancellation, or a storage, grant or scan error.
    pub fn refresh_beatmaps_with(&self, job: &scan::BeatmapRefresh) -> Result<MusicReport, Error> {
        let ctl = job.start()?;
        self.edit_media(|| {
            let _publisher = self.catalog_writer()?;
            ctl.checkpoint("Preparing beatmaps", 0, 0)?;
            self.seed_catalog()?;
            let (report, refresh) = self.index_music(ctl)?;
            if refresh.incomplete {
                return Err(Error::Operation(
                    "Lazer media indexing did not finish. The previous catalog was preserved."
                        .into(),
                ));
            }
            job.begin_publish()?;
            self.publish_catalog(false, &refresh)?;
            Ok(report)
        })
    }

    fn index_music(
        &self,
        ctl: &scan::Controller,
    ) -> Result<(MusicReport, crate::catalog::Refresh), Error> {
        let mut db = library::db(self.database())?;
        let sources = sources::list(&db)?;
        let session = scan::Session::new(ctl)?;
        let mut warnings = 0;
        let mut refresh = crate::catalog::Refresh::default();
        for source in sources.iter().filter(|s| s.kind == "stable") {
            ctl.checkpoint("Checking stable collections", 0, 0)?;
            if !source.available()
                || collections::stable(&db, Path::new(&source.root), ctl, &mut refresh).is_err()
            {
                refresh.keep_collections.push(source.id());
                warnings += 1;
            }
        }
        ctl.checkpoint("Checking lazer libraries", 0, 0)?;
        if replays::refresh_lazer_with_control(self.database(), ctl, &mut refresh).is_err() {
            warnings += 1;
        }
        ctl.checkpoint("Finding beatmaps", 0, 0)?;
        warnings += maps::index_files(&mut db, None, false, &session)?.len();
        Ok((MusicReport { warnings }, refresh))
    }

    /// Query unique songs from disk. The same seed yields the same order across pages.
    ///
    /// # Errors
    /// Rejects oversized requests, stale collections and corrupt projections.
    pub fn songs(&self, q: &SongQuery) -> Result<SongPage, Error> {
        if !(1..=100).contains(&q.limit)
            || q.offset > 1_000_000
            || q.search.len() > 1024
            || (!q.collection.is_empty() && osu_source::revision_md5(&q.collection).is_none())
        {
            return Err("Invalid song page".to_string().into());
        }
        self.check_folders()?;
        let filtered = !q.collection.is_empty();
        let tx = self.read_published(!filtered)?;
        let mut args = Vec::<rusqlite::types::Value>::new();
        let mut from = " FROM music_songs s ".to_string();
        let mut revision = sources::value(&tx, "music_revision").unwrap_or_default();
        if filtered {
            let membership: String = tx
                .query_row(
                    "SELECT revision FROM game_collections WHERE id=?1",
                    [&q.collection],
                    |row| row.get(0),
                )
                .map_err(|_| "Collection unavailable".to_string())?;
            revision.push_str(&membership);
            args.push(q.collection.clone().into());
            from.push_str("JOIN (SELECT m.asset,min(e.position) AS ordinal FROM collection_entries e
                JOIN music_maps m ON m.hash=lower(hex(e.hash)) WHERE e.list=? GROUP BY m.asset) selected ON selected.asset=s.asset ");
        }
        for (i, term) in q.search.split_whitespace().enumerate() {
            if i == 0 {
                crate::readings::register(&tx)?;
            }
            if i >= 32 {
                return Err("Too many search terms".to_string().into());
            }
            from.push_str(if i == 0 { " WHERE " } else { " AND " });
            from.push_str("(instr(s.terms,?)>0 OR (length(s.title)<length(CAST(s.title AS BLOB)) AND instr(title_alias(s.title),?)>0))");
            let word = term.to_lowercase();
            args.push(word.clone().into());
            args.push(word.into());
        }
        let total: u32 = tx
            .query_row(
                &format!("SELECT count(*){from}"),
                rusqlite::params_from_iter(&args),
                |r| r.get(0),
            )
            .map_err(sql)?;
        let query = if q.seed != 0 {
            // Sort two integers per match, never a copy of every song's display
            // metadata. Look up text only for the final page. Song rowids are
            // assigned in stable hash/path order on each catalog rebuild.
            args.insert(0, ((i64::from(q.seed) * 2 + 1) & 0x7fff_ffff).into());
            format!(
                "WITH picked AS MATERIALIZED (
                   SELECT s.rowid AS id, ((s.random_key * ?) & 2147483647) AS k
                   {from} ORDER BY k,id LIMIT ? OFFSET ?
                 )
                 SELECT s.hash,s.title,s.artist FROM picked p
                 JOIN music_songs s ON s.rowid=p.id ORDER BY p.k,p.id"
            )
        } else {
            let order = if filtered {
                "selected.ordinal,s.asset"
            } else {
                "s.title COLLATE NOCASE,s.artist COLLATE NOCASE,s.asset"
            };
            format!("SELECT s.hash,s.title,s.artist{from} ORDER BY {order} LIMIT ? OFFSET ?")
        };
        args.extend([
            i64::try_from(q.limit).map_err(|e| e.to_string())?.into(),
            i64::try_from(q.offset).map_err(|e| e.to_string())?.into(),
        ]);
        let tracks = tx
            .prepare(&query)
            .map_err(sql)?
            .query_map(rusqlite::params_from_iter(args), |r| {
                let id: String = r.get(0)?;
                let title: String = r.get(1)?;
                let title_reading = crate::readings::reading(&title);
                let title_romanized = if !title.is_ascii() {
                    tx.prepare_cached(
                        "SELECT json_extract(data,'$.title_romanized') FROM beatmap_files
                         WHERE hash=?1 AND present=1 ORDER BY path LIMIT 1",
                    )?
                    .query_row([&id], |row| row.get::<_, Option<String>>(0))
                    .optional()?
                    .flatten()
                    .filter(|name| name.len() <= 512 && name != &title)
                } else {
                    None
                };
                Ok(Song {
                    id,
                    title,
                    title_reading,
                    title_romanized,
                    artist: r.get(2)?,
                })
            })
            .map_err(sql)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(sql)?;
        Ok(SongPage {
            total,
            revision,
            tracks,
        })
    }
}
