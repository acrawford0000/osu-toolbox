//! Read a bounded page, or resolve one current file by exact revision.
use super::{decode, details};
use crate::{
    Error, Profile, ReplayComparison, collections::sql, maps, ratings::CALCULATOR, sources,
};
use rusqlite::{Connection, params, params_from_iter};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

/// Indexed sort columns. All use the catalog's normalized display strings.
#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Sort {
    /// Order by artist, then revision.
    Artist,
    /// Order by title, retaining the original catalog order.
    #[default]
    Title,
    /// Order by the saved difficulty label, then revision.
    Difficulty,
}

/// Empty fields mean all songs, installations and collections. Each row is an
/// exact difficulty revision, even when several installations contain a copy.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Query {
    /// Match terms in artist, title, mapper, difficulty or revision.
    pub search: String,
    /// Compare indexed, native difficulty without score modifiers.
    pub comparisons: Vec<ReplayComparison>,
    /// Restrict results to copies installed for stable or lazer.
    pub kind: Option<String>,
    /// Native ruleset, independent of converted scores.
    pub mode: Option<u8>,
    /// Optional ID from [crate::GameSource::id].
    pub installation: String,
    /// Optional collection ID from [Profile::collections].
    pub collection: String,
    /// Reject stale membership when paging through an existing selection.
    pub collection_revision: Option<String>,
    /// Optional exact MD5, e.g. the revision of a particular score.
    pub revision: String,
    /// An exact revision anchoring a direct mapset search. Exclusive with `revision`.
    pub mapset: Option<String>,
    /// First result, zero based.
    pub offset: u32,
    /// Sort before paging. Defaults to title.
    pub sort: Sort,
    /// Reverse the entire order including revision tie-breaks.
    pub descending: bool,
    /// Page size, between 1 and 100.
    pub limit: u32,
}

impl Default for Query {
    fn default() -> Self {
        Self {
            search: String::new(),
            comparisons: Vec::new(),
            kind: None,
            mode: None,
            installation: String::new(),
            collection: String::new(),
            collection_revision: None,
            revision: String::new(),
            mapset: None,
            offset: 0,
            sort: Sort::default(),
            descending: false,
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
    /// Native ruleset if known to this catalog.
    pub mode: Option<u8>,
    /// Preferred artist.
    pub artist: String,
    /// Preferred song title.
    pub title: String,
    /// Estimated romaji, kept separate from the original title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_reading: Option<String>,
    /// The separately supplied Latin title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_romanized: Option<String>,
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
    /// Otherwise eligible revisions missing a requested base value.
    pub unknown: u32,
    /// Results in title, revision order.
    pub items: Vec<Beatmap>,
}

pub(crate) fn revision(hash: &str) -> Result<String, Error> {
    osu_source::revision_md5(hash)
        .map(|_| hash.to_ascii_lowercase())
        .ok_or_else(|| Error::Operation("Expected a beatmap MD5".into()))
}

const MAX_SET_REVISIONS: u16 = 4096;

/// A recording's source client need not own the installed beatmap.
pub(crate) fn set_members(db: &Connection, anchor: &str) -> Result<Vec<[u8; 16]>, Error> {
    scoped_set_members(db, anchor, "", None)
}

fn scoped_set_members(
    db: &Connection,
    anchor: &str,
    installation: &str,
    kind: Option<&str>,
) -> Result<Vec<[u8; 16]>, Error> {
    let revision = osu_source::revision_md5(anchor)
        .ok_or_else(|| Error::Operation("Expected a beatmap MD5".into()))?;
    let mut out = vec![revision];
    if !super::has_set_projection(db)? {
        return Ok(out);
    }
    // Each included installation must establish set membership through the
    // exact anchor. A sibling found in some other set does not expand this one.
    let mut stmt = db
        .prepare(
            "SELECT DISTINCT siblings.hash FROM catalog_sets roots
             JOIN catalog_sets siblings USING(installation,set_key)
             WHERE roots.hash=?1
               AND (?2='' OR roots.installation=?2)
               AND (?3 IS NULL OR roots.installation GLOB (?3 || '-*'))
             LIMIT ?4",
        )
        .map_err(sql)?;
    let mut rows = stmt
        .query(params![
            anchor.to_ascii_lowercase(),
            installation,
            kind,
            MAX_SET_REVISIONS + 1
        ])
        .map_err(sql)?;
    while let Some(row) = rows.next().map_err(sql)? {
        let text: &str = row
            .get_ref(0)
            .map_err(sql)?
            .as_str()
            .map_err(|_| Error::Unmanaged)?;
        let id = osu_source::revision_md5(text).ok_or(Error::Unmanaged)?;
        if id != revision {
            if out.len() >= usize::from(MAX_SET_REVISIONS) {
                return Err(Error::Operation("Too many mapset revisions".into()));
            }
            out.push(id);
        }
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

pub(crate) fn lookup(db: &Connection, hash: &str) -> Result<Option<Beatmap>, Error> {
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
            mode: m.mode,
            artist: m.artist,
            title_reading: crate::readings::reading(&m.title),
            title_romanized: m
                .title_romanized
                .filter(|s| s.len() <= 512 && s != &m.title),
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
            || q.mode.is_some_and(|mode| mode > 3)
            || !matches!(q.kind.as_deref(), None | Some("stable" | "lazer"))
            || q.offset > 1_000_000
            || q.search.len() > 1024
            || (q.mapset.is_some() && !q.revision.is_empty())
            || q.installation.len() > 128
            || q.collection.len() > 64
            || q.search.split_whitespace().count() > 32
            || q.comparisons.len() > 64
            || q.comparisons.iter().any(|term| !term.valid())
        {
            return Err("Invalid beatmap query".to_owned().into());
        }
        self.check_folders()?;
        let db = self.read_published(false)?;
        let commit = sources::checked_value(&db, "catalog_commit")?;
        if commit.is_none() {
            return Err("Refresh the beatmap catalog before searching."
                .to_owned()
                .into());
        }
        let from = if q.installation.is_empty() {
            " FROM catalog_revisions r"
        } else if q.search.trim().is_empty() {
            " FROM catalog_members r"
        } else {
            " FROM catalog_members r JOIN catalog_revisions d USING(title,hash)"
        };
        let column = match q.sort {
            Sort::Title => None,
            Sort::Artist => Some("artist"),
            Sort::Difficulty => Some("difficulty"),
        };
        let direction = if q.descending { "DESC" } else { "ASC" };
        let mut filter = from.to_owned();
        if column.is_some() {
            // Older hosts can still publish a new title index without rebuilding
            // this projection. Never join against an earlier generation's keys.
            if sources::checked_value(&db, "catalog_order_commit")? != commit
                || !db.table_exists(None, "catalog_order").map_err(sql)?
            {
                return Err(Error::Operation(
                    "Refresh beatmaps to enable this order.".into(),
                ));
            }
            filter.push_str(" JOIN catalog_order sorting ON sorting.hash=r.hash");
        }
        let mut args = Vec::new();
        let numeric = !q.comparisons.is_empty();
        let indexed = numeric && db.table_exists(None, "catalog_details").map_err(sql)?;
        if indexed {
            filter.push_str(details::SEARCH_JOIN);
            args.extend([CALCULATOR.to_owned(), details::POLICY.to_owned()]);
        }
        filter.push_str(" WHERE 1");
        if !q.revision.is_empty() {
            filter.push_str(" AND r.hash=?");
            args.push(revision(&q.revision)?);
        }
        if let Some(anchor) = &q.mapset {
            let members = scoped_set_members(&db, anchor, &q.installation, q.kind.as_deref())?;
            filter.push_str(" AND r.hash IN (?");
            for _ in 1..members.len() {
                filter.push_str(",?");
            }
            filter.push(')');
            args.extend(
                members
                    .into_iter()
                    .map(|id| format!("{:032x}", u128::from_be_bytes(id))),
            );
        }
        if !q.installation.is_empty() {
            if !sources::list(&db)?.iter().any(|s| s.id() == q.installation) {
                return Err("Unknown installation".to_owned().into());
            }
            filter.push_str(" AND r.installation=?");
            args.push(q.installation.clone());
        }
        // SQLite otherwise drives the page from broad client/mode IN lists
        // and does random lookups and a sort. Unary + keeps title/hash order
        // available for those two predicates. Both operands are TEXT hashes.
        // Keep exact-revision and collection lookups indexable.
        if let Some(kind) = &q.kind {
            // A revision may have copies in several roots. Keep one row per
            // hash and constrain the same copy when an installation is set.
            if q.installation.is_empty() {
                filter.push_str(
                    " AND +r.hash IN (SELECT hash FROM catalog_members WHERE installation GLOB ?)",
                );
            } else {
                filter.push_str(" AND r.installation GLOB ?");
            }
            args.push(format!("{kind}-*"));
        }
        if let Some(mode) = q.mode {
            if !db.table_exists(None, "catalog_modes").map_err(sql)? {
                return Err("Refresh the beatmap catalog before filtering by mode."
                    .to_owned()
                    .into());
            }
            filter.push_str(" AND +r.hash IN (SELECT hash FROM catalog_modes WHERE mode=?)");
            args.push(mode.to_string());
        }
        if let Some(hashes) = self.copy_filter(&q.collection, q.collection_revision.as_deref())? {
            filter.push_str(" AND r.hash IN (SELECT value FROM json_each(?))");
            args.push(serde_json::to_string(&hashes).map_err(|_| Error::Unmanaged)?);
        } else {
            if let Some(expected) = &q.collection_revision {
                let current: bool = db
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM game_collections WHERE id=?1 AND revision=?2)",
                        [revision(&q.collection)?, revision(expected)?],
                        |row| row.get(0),
                    )
                    .map_err(sql)?;
                if !current {
                    return Err("The selected collection changed. Refresh collections."
                        .to_owned()
                        .into());
                }
            }
            if !q.collection.is_empty() {
                filter.push_str(
                    " AND r.hash IN (SELECT lower(hex(hash)) FROM collection_entries WHERE list=?)",
                );
                args.push(revision(&q.collection)?);
            }
        }
        if !q.search.trim().is_empty() {
            crate::readings::register(&db)?;
        }
        for term in q.search.split_whitespace() {
            filter.push_str(" AND (instr(terms,?)>0 OR (length(r.title)<length(CAST(r.title AS BLOB)) AND instr(title_alias(r.title),?)>0))");
            let word = term.to_lowercase();
            args.push(word.clone());
            args.push(word);
        }
        let order = match column {
            Some(key) => format!("sorting.{key} {direction},sorting.hash {direction}"),
            None => format!("r.title {direction},r.hash {direction}"),
        };
        if indexed {
            // Count across the full ordered scope while retaining only the requested page.
            let mut stmt = db
                .prepare(&format!(
                    "SELECT r.hash,{}{filter} ORDER BY {order}",
                    details::SEARCH_COLUMN
                ))
                .map_err(sql)?;
            let mut rows = stmt.query(params_from_iter(&args)).map_err(sql)?;
            let mut page = Page {
                total: 0,
                unknown: 0,
                items: Vec::with_capacity(q.limit as usize),
            };
            let range = q.offset..q.offset + q.limit;
            let mut scanned = 0;
            while let Some(row) = rows.next().map_err(sql)? {
                scanned += 1;
                if scanned > maps::MAX_MAPS {
                    return Err(Error::Unmanaged);
                }
                let data = row.get_ref(1).map_err(sql)?.as_str().ok();
                match details::matches(data, &q.comparisons) {
                    None => page.unknown += 1,
                    Some(false) => {}
                    Some(true) => {
                        if range.contains(&page.total) {
                            let hash = row
                                .get_ref(0)
                                .map_err(sql)?
                                .as_str()
                                .map_err(|_| Error::Unmanaged)?;
                            page.items.push(lookup(&db, hash)?.ok_or(Error::Unmanaged)?);
                        }
                        page.total += 1;
                    }
                }
            }
            return Ok(page);
        }
        let total = db
            .query_row(
                &format!("SELECT COUNT(*){filter}"),
                params_from_iter(&args),
                |row| row.get(0),
            )
            .map_err(sql)?;
        if numeric {
            return Ok(Page {
                total: 0,
                unknown: total,
                items: Vec::new(),
            });
        }
        let mut stmt = db
            .prepare(&format!(
                "SELECT r.hash{filter} ORDER BY {order} LIMIT ? OFFSET ?"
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
        Ok(Page {
            total,
            unknown: 0,
            items,
        })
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
        Ok(read_md5(&db, &roots, &hash, None)?)
    }
}

// Use the same authorized lookup for individual files and long-running jobs.
// A rejected copy also counts against a batch's aggregate read budget.
pub(crate) fn read_md5(
    db: &Connection,
    roots: &HashSet<PathBuf>,
    hash: &str,
    mut remaining: Option<&mut u64>,
) -> Result<Option<Vec<u8>>, String> {
    // A malformed or stale inventory can contain a great many copies of a
    // single revision. Keep cancellable batch jobs moving past bad copies.
    const LIMIT: &str = "Beatmap read limit reached. Resume to analyze the remaining maps.";
    let attempts = if remaining.is_some() { 64 } else { -1 };
    let mut paths = db
        .prepare_cached(
            "SELECT root,path FROM beatmap_files WHERE hash=?1 AND present=1 ORDER BY path LIMIT ?2",
        )
        .map_err(|e| e.to_string())?;
    let mut rows = paths
        .query(rusqlite::params![hash, attempts])
        .map_err(|e| e.to_string())?;
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        if remaining.as_deref() == Some(&0) {
            return Err(LIMIT.into());
        }
        let root: String = row.get(0).map_err(|e| e.to_string())?;
        let path: String = row.get(1).map_err(|e| e.to_string())?;
        let Some(bytes) = indexed_bytes(roots, Path::new(&root), Path::new(&path)) else {
            continue;
        };
        if let Some(left) = remaining.as_deref_mut() {
            let Some(rest) = left.checked_sub(bytes.len() as u64) else {
                *left = 0;
                return Err(LIMIT.into());
            };
            *left = rest;
        }
        if crate::lazer::matches_map(&bytes, "", hash) {
            return Ok(Some(bytes));
        }
    }
    Ok(None)
}

// Keep the matched grant for the whole read. Current indexes have canonical
// paths. Older entries may need the platform adapter to normalize an alias.
pub(super) fn indexed_bytes(
    roots: &HashSet<PathBuf>,
    recorded: &Path,
    path: &Path,
) -> Option<Vec<u8>> {
    let root = roots.get(recorded).or_else(|| {
        roots
            .iter()
            .find(|root| osu_media::matches_directory(root, recorded))
    })?;
    if !osu_media::pinned_directory(root) {
        return None;
    }
    if let Ok((bytes, _)) = osu_media::read_indexed_map(root, path) {
        return Some(bytes);
    }
    let canonical = osu_media::safe_file(root, path)?;
    if canonical == path || !osu_media::pinned_directory(root) {
        return None;
    }
    osu_media::read_indexed_map(root, &canonical)
        .ok()
        .map(|(bytes, _)| bytes)
}
