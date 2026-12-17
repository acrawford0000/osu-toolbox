//! Read a bounded page, or resolve one current file by exact revision.
use super::decode;
use crate::{Error, Profile, collections::sql, maps, sources};
use rusqlite::{Connection, params_from_iter};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Empty fields mean all songs, installations and collections. Each row is an
/// exact difficulty revision, even when several installations contain a copy.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Query {
    /// Match terms in artist, title, mapper, difficulty or revision.
    pub search: String,
    /// Optional ID from [crate::GameSource::id].
    pub installation: String,
    /// Optional collection ID from [Profile::collections].
    pub collection: String,
    /// Optional exact MD5, e.g. the revision of a particular score.
    pub revision: String,
    /// First result, zero based.
    pub offset: u32,
    /// Page size, between 1 and 100.
    pub limit: u32,
}

impl Default for Query {
    fn default() -> Self {
        Self {
            search: String::new(),
            installation: String::new(),
            collection: String::new(),
            revision: String::new(),
            offset: 0,
            limit: 40,
        }
    }
}

/// An indexed revision. Paths stay native. Treat media references as hints.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Beatmap {
    /// Original difficulty MD5 for score, song and collection lookup.
    pub revision: String,
    /// Preferred artist.
    pub artist: String,
    /// Preferred song title.
    pub title: String,
    /// Saved difficulty name.
    pub difficulty: String,
    /// Creator of this difficulty.
    pub mapper: String,
    /// Every installation with an indexed copy of this difficulty.
    pub installations: Vec<String>,
    /// An audio reference was indexed. Use [Profile::song_bytes] for playback.
    pub has_audio: bool,
    /// A background reference was indexed.
    pub has_background: bool,
}

/// A single page with an exact count from the same committed snapshot.
#[derive(Debug, Serialize)]
pub struct Page {
    /// Total number of matching distinct revisions.
    pub total: u32,
    /// Results in title, revision order.
    pub items: Vec<Beatmap>,
}

fn revision(hash: &str) -> Result<String, Error> {
    osu_source::revision_md5(hash)
        .map(|_| hash.to_ascii_lowercase())
        .ok_or_else(|| Error::Operation("Expected a beatmap MD5".into()))
}

fn lookup(db: &Connection, hash: &str) -> Result<Option<Beatmap>, Error> {
    let mut q = db
        .prepare_cached(
            "SELECT b.data,r.installation FROM beatmap_files b
        JOIN catalog_roots r ON b.root=r.root WHERE b.hash=?1 AND b.present=1
        ORDER BY r.installation,b.path",
        )
        .map_err(sql)?;
    let mut rows = q.query([hash]).map_err(sql)?;
    let mut entry: Option<Beatmap> = None;
    while let Some(row) = rows.next().map_err(sql)? {
        let grant: String = row.get(1).map_err(sql)?;
        let m = decode(
            row.get_ref(0)
                .map_err(sql)?
                .as_bytes()
                .map_err(|_| Error::Unmanaged)?,
        )?;
        let item = entry.get_or_insert_with(|| Beatmap {
            revision: hash.to_owned(),
            artist: m.artist,
            title: m.title,
            difficulty: m.difficulty,
            mapper: m.mapper,
            installations: Vec::new(),
            has_audio: false,
            has_background: false,
        });
        if item.installations.last() != Some(&grant) {
            item.installations.push(grant);
        }
        item.has_audio |= m.audio.is_some();
        item.has_background |= m.background.is_some();
    }
    Ok(entry)
}

impl Profile {
    /// Build or update the local beatmap, music and collection catalog without
    /// importing scores. An existing score scan already performs this work.
    ///
    /// # Errors
    /// Returns a storage, authorization or writer conflict error.
    pub fn refresh_beatmaps(&self) -> Result<crate::MusicReport, Error> {
        self.refresh_music()
    }

    /// Search committed revisions without materializing the entire library.
    /// Use [Profile::open_shared] with the Toolbox folder registry in each app.
    ///
    /// # Errors
    /// Indicates a missing initial scan, stale scope, invalid query or DB error.
    pub fn beatmaps(&self, q: &Query) -> Result<Page, Error> {
        if !(1..=100).contains(&q.limit)
            || q.offset > 1_000_000
            || q.search.len() > 1024
            || q.installation.len() > 128
            || q.collection.len() > 64
            || q.search.split_whitespace().count() > 32
        {
            return Err("Invalid beatmap query".to_owned().into());
        }
        self.check_folders()?;
        let db = self.read_published(false)?;
        if sources::checked_value(&db, "catalog_commit")?.is_none() {
            return Err("Refresh the beatmap catalog before searching."
                .to_owned()
                .into());
        }
        let mut filter = String::from(if q.installation.is_empty() {
            " FROM catalog_revisions r WHERE 1"
        } else if q.search.trim().is_empty() {
            " FROM catalog_members r WHERE 1"
        } else {
            " FROM catalog_members r JOIN catalog_revisions d USING(title,hash) WHERE 1"
        });
        let mut args = Vec::new();
        if !q.revision.is_empty() {
            filter.push_str(" AND r.hash=?");
            args.push(revision(&q.revision)?);
        }
        if !q.installation.is_empty() {
            if !sources::list(&db)?.iter().any(|s| s.id() == q.installation) {
                return Err("Unknown installation".to_owned().into());
            }
            filter.push_str(" AND r.installation=?");
            args.push(q.installation.clone());
        }
        if !q.collection.is_empty() {
            filter.push_str(
                " AND r.hash IN (SELECT lower(hex(hash)) FROM collection_entries WHERE list=?)",
            );
            args.push(revision(&q.collection)?);
        }
        for term in q.search.split_whitespace() {
            filter.push_str(" AND instr(terms,?)>0");
            args.push(term.to_lowercase());
        }
        let total = db
            .query_row(
                &format!("SELECT COUNT(*){filter}"),
                params_from_iter(&args),
                |row| row.get(0),
            )
            .map_err(sql)?;
        let mut stmt = db
            .prepare(&format!(
                "SELECT r.hash{filter} ORDER BY r.title,r.hash LIMIT ? OFFSET ?"
            ))
            .map_err(sql)?;
        args.push(q.limit.to_string());
        args.push(q.offset.to_string());
        let mut rows = stmt.query(params_from_iter(&args)).map_err(sql)?;
        let mut items = Vec::with_capacity(q.limit as usize);
        while let Some(row) = rows.next().map_err(sql)? {
            let hash: String = row.get(0).map_err(sql)?;
            items.push(lookup(&db, &hash)?.ok_or(Error::Unmanaged)?);
        }
        Ok(Page { total, items })
    }

    /// Read one still-installed difficulty, trying other copies if a file was
    /// removed or edited since indexing. Never substitute a different revision.
    ///
    /// # Errors
    /// Reports invalid hashes and storage errors.
    pub fn beatmap_bytes(&self, hash: &str) -> Result<Option<Vec<u8>>, Error> {
        let hash = revision(hash)?;
        self.check_folders()?;
        let db = self.read_published(false)?;
        let roots = maps::media_roots(&db)?;
        Ok(maps::find_cached(&db, &hash, |map| {
            let path = maps::resolve_cached(&roots, Some(&map.root), Path::new(&map.path))?;
            let bytes = osu_media::read_map(&path).ok()?;
            (format!("{:x}", md5::compute(&bytes)) == hash).then_some(bytes)
        })?)
    }
}
