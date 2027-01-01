//! Compact installed-difficulty snapshots. Indices are valid only for their
//! original publication and title/hash sort. Individual lookups always use MD5.
use super::{Beatmap, details, query::lookup, tags};
use crate::{
    Error, PlayedDifficulty, Profile, ReplayComparison, collections::sql,
    difficulty::snapshot_number, maps, ratings::CALCULATOR, sources,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::Path};

pub(crate) fn set_context(
    db: &Connection,
    hash: &str,
    installation: &str,
) -> Result<Option<(String, String)>, Error> {
    if !super::has_set_projection(db)? {
        return Ok(None);
    }
    db.query_row(
        "SELECT installation,min(set_key) FROM catalog_sets
         WHERE hash=?1 AND (?2='' OR installation=?2)
         GROUP BY installation HAVING COUNT(*)=1 ORDER BY installation LIMIT 1",
        params![hash, installation],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()
    .map_err(sql)
}

const LIMIT: usize = maps::MAX_MAPS;

/// The shared text, installation and collection scope. Mode and tag filters
/// are applied over the compact snapshot, including secondary tag matches.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AtlasFilter {
    /// Space-separated words. All must match a display field or tag.
    pub search: String,
    /// Opaque folder grant.
    pub installation: String,
    /// Exact collection ID.
    pub collection: String,
    /// Native, unmodified settings and stars. Unknown values never match.
    pub comparisons: Vec<ReplayComparison>,
}

// With a comparison present at most 30 bits are needed for text. Use
// the spare bit to distinguish unindexed maps from out-of-range values.
const ELIGIBLE: u32 = 1 << 31;
const UNKNOWN: u32 = 1 << 30;

fn base_mask(data: Option<&str>, comparisons: &[ReplayComparison]) -> u32 {
    let Some(item) = data.and_then(details::decode) else {
        return UNKNOWN;
    };
    if item.stars.is_none() && comparisons.iter().any(ReplayComparison::needs_rating) {
        return UNKNOWN;
    }
    let stats = PlayedDifficulty {
        ar: snapshot_number(item.ar),
        od: snapshot_number(item.od),
        cs: snapshot_number(item.cs),
        hp: snapshot_number(item.hp),
    };
    if comparisons
        .iter()
        .all(|c| c.matches(item.stars, Some(stats)))
    {
        ELIGIBLE
    } else {
        0
    }
}

/// One page of directly related revisions in one verified local set.
#[derive(Serialize)]
pub struct DifficultySet {
    /// Installation used for membership. Empty if membership is unknown.
    pub installation: String,
    /// Total number of distinct revisions in this set.
    pub total: usize,
    /// Up to 100 revisions. Includes the selected revision on the first page.
    pub items: Vec<Beatmap>,
}

fn generation(db: &Connection) -> Result<Option<String>, Error> {
    let Some(commit) = sources::checked_value(db, "catalog_commit")? else {
        return Ok(None);
    };
    let mut state = md5::Context::new();
    state.consume(commit.as_bytes());
    state.consume(sources::checked_value(db, "beatmap_tag_generation")?.unwrap_or_default());
    Ok(Some(with_collections(db, state)?))
}

pub(super) fn with_collections(db: &Connection, mut state: md5::Context) -> Result<String, Error> {
    let mut q = db
        .prepare("SELECT id,revision,ordinal FROM game_collections ORDER BY id")
        .map_err(sql)?;
    let mut rows = q.query([]).map_err(sql)?;
    while let Some(row) = rows.next().map_err(sql)? {
        for idx in [0, 1] {
            state.consume(
                row.get_ref(idx)
                    .map_err(sql)?
                    .as_bytes()
                    .map_err(|_| Error::Unmanaged)?,
            );
        }
        state.consume(row.get::<_, i64>(2).map_err(sql)?.to_le_bytes());
    }
    Ok(format!("{:x}", state.finalize()))
}

fn valid(hash: &str) -> Result<(), Error> {
    osu_source::revision_md5(hash)
        .ok_or(Error::Unmanaged)
        .map(|_| ())
}

impl Profile {
    fn atlas_reader(&self, token: &str) -> Result<Connection, Error> {
        self.check_folders()?;
        let db = self.read_published(false)?;
        if generation(&db)?.as_deref() != Some(token) {
            return Err(Error::Operation("Atlas snapshot expired".into()));
        }
        Ok(db)
    }

    /// Read the complete installed atlas without touching score records or game files.
    /// Four little-endian bytes give the JSON header length (publication and tag
    /// dictionary), followed by the header then 20-byte records in title/hash order.
    /// Each record stores a 16-byte MD5, mode (255 unknown), provenance (0 none,
    /// 1 community, 2 estimate) and a little-endian 16-bit tag-list index.
    /// An empty response means the catalog has never been published.
    ///
    /// # Errors
    /// Returns an error for invalid, oversized or inaccessible catalog data.
    pub fn beatmap_atlas(&self) -> Result<Vec<u8>, Error> {
        self.check_folders()?;
        let db = self.read_published(false)?;
        let Some(token) = generation(&db)? else {
            return Ok(Vec::new());
        };
        let n = db
            .query_row("SELECT COUNT(*) FROM catalog_revisions", [], |r| {
                r.get::<_, u32>(0)
            })
            .map_err(sql)? as usize;
        if n > LIMIT {
            return Err(Error::Unmanaged);
        }
        let mut records = Vec::with_capacity(20 * n + 4096);
        let mut names = HashMap::new();
        let mut dict_bytes = 0;
        tags::visit_installed(&db, |hash, mode, origin, labels| {
            let key = osu_source::revision_md5(hash).ok_or(Error::Unmanaged)?;
            let index = if let Some(&id) = names.get(labels) {
                id
            } else {
                dict_bytes += labels.iter().map(|s| s.len() + 3).sum::<usize>();
                if dict_bytes > 4 << 20 {
                    return Err(Error::Unmanaged);
                }
                let id = u16::try_from(names.len()).map_err(|_| Error::Unmanaged)?;
                names.insert(labels.to_vec(), id);
                id
            };
            records.extend_from_slice(&key);
            records.push(mode.unwrap_or(255));
            records.push(match origin {
                None => 0,
                Some(tags::PatternSource::Community) => 1,
                Some(tags::PatternSource::Estimated) => 2,
            });
            records.extend_from_slice(&index.to_le_bytes());
            Ok(())
        })?;
        if records.len() != 20 * n {
            return Err(Error::Unmanaged);
        }
        let mut tags = vec![Vec::new(); names.len()];
        for (names, id) in names {
            tags[usize::from(id)] = names;
        }
        let header = serde_json::to_vec(&serde_json::json!({"token":token,"tags":tags}))
            .map_err(|_| Error::Unmanaged)?;
        let size = u32::try_from(header.len()).map_err(|_| Error::Unmanaged)?;
        // Reserve a single transport buffer and slide records once after the
        // variable-size vocabulary is known.
        records.resize(n * 20 + header.len() + 4, 0);
        records.copy_within(..n * 20, 4 + header.len());
        records[..4].copy_from_slice(&size.to_le_bytes());
        records[4..4 + header.len()].copy_from_slice(&header);
        self.check_folders()?;
        Ok(records)
    }

    /// Return a word-match mask per revision in the same order as beatmap_atlas.
    /// The high bit indicates eligibility. For numeric queries only, bit 30
    /// marks missing base values within the installation and collection.
    ///
    /// # Errors
    /// Rejects invalid or stale filters, changed catalogs and storage errors.
    pub fn beatmap_matches(&self, token: &str, q: &AtlasFilter) -> Result<Vec<u8>, Error> {
        if q.search.len() > 1024 || q.installation.len() > 128 || q.collection.len() > 64 {
            return Err(Error::Unmanaged);
        }
        let terms: Vec<_> = q.search.split_whitespace().map(str::to_lowercase).collect();
        if terms.len() + q.comparisons.len() > 31 || q.comparisons.iter().any(|term| !term.valid())
        {
            return Err(Error::Unmanaged);
        }
        let db = self.atlas_reader(token)?;
        let copy = self.copy_filter(&q.collection, None)?;
        let game = if copy.is_some() {
            ""
        } else {
            q.collection.as_str()
        };
        if game.len() > 32 {
            return Err(Error::Unmanaged);
        }
        let members = copy
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|_| Error::Unmanaged)?;
        let numeric = !q.comparisons.is_empty();
        let indexed = numeric && db.table_exists(None, "catalog_details").map_err(sql)?;
        // One ordered scan. Plain text never reads the optional detail cache.
        let (column, join) = if indexed {
            (
                "CASE WHEN length(CAST(d.data AS BLOB))<2048 AND length(d.sha)=32 THEN d.data END",
                "LEFT JOIN catalog_details d ON d.hash=r.hash AND d.calculator=?4 AND d.policy=?5",
            )
        } else {
            ("NULL", "")
        };
        let mut stmt=db.prepare(&format!("SELECT r.terms,
          (?1='' OR EXISTS(SELECT 1 FROM catalog_members m WHERE m.installation=?1 AND m.title=r.title AND m.hash=r.hash))
          AND (?2='' OR r.hash IN (SELECT lower(hex(hash)) FROM collection_entries WHERE list=?2))
          AND (?3 IS NULL OR r.hash IN (SELECT value FROM json_each(?3))), {column}
          FROM catalog_revisions r {join} ORDER BY r.title,r.hash")).map_err(sql)?;
        let mut rows = if indexed {
            stmt.query(params![
                q.installation,
                game,
                members,
                CALCULATOR,
                details::POLICY
            ])
        } else {
            stmt.query(params![q.installation, game, members])
        }
        .map_err(sql)?;
        let mut result = Vec::new();
        while let Some(row) = rows.next().map_err(sql)? {
            if result.len() >= LIMIT * 4 {
                return Err(Error::Unmanaged);
            }
            let mut mask = 0u32;
            if row.get::<_, bool>(1).map_err(sql)? {
                mask = if numeric {
                    base_mask(row.get_ref(2).map_err(sql)?.as_str().ok(), &q.comparisons)
                } else {
                    ELIGIBLE
                };
                let text = row
                    .get_ref(0)
                    .map_err(sql)?
                    .as_str()
                    .map_err(|_| Error::Unmanaged)?;
                for (idx, term) in terms.iter().enumerate() {
                    if text.contains(term) {
                        mask |= 1 << idx;
                    }
                }
            }
            result.extend_from_slice(&mask.to_le_bytes());
        }
        Ok(result)
    }

    /// Resolve at most 100 visible records from the current publication.
    ///
    /// # Errors
    /// Rejects invalid or expired revisions and oversized requests.
    pub fn beatmap_rows(&self, token: &str, ids: &[String]) -> Result<Vec<Beatmap>, Error> {
        if ids.len() > 100 {
            return Err(Error::Unmanaged);
        }
        let db = self.atlas_reader(token)?;
        ids.iter()
            .map(|id| {
                valid(id)?;
                lookup(&db, id)?.ok_or(Error::Unmanaged)
            })
            .collect()
    }

    /// Resolve a verified set, preferring the installation being browsed.
    /// Never union different folders merely because they share a difficulty.
    ///
    /// # Errors
    /// Rejects expired snapshots, unrecognized revisions and invalid offsets.
    pub fn difficulty_set(
        &self,
        token: &str,
        hash: &str,
        installation: &str,
        offset: usize,
    ) -> Result<DifficultySet, Error> {
        valid(hash)?;
        if installation.len() > 128 || offset > LIMIT {
            return Err(Error::Unmanaged);
        }
        let db = self.atlas_reader(token)?;
        let context = set_context(&db, hash, installation)?;
        let Some((source, key)) = context else {
            let item = lookup(&db, hash)?.ok_or(Error::Unmanaged)?;
            return Ok(DifficultySet {
                installation: String::new(),
                total: 1,
                items: if offset == 0 { vec![item] } else { Vec::new() },
            });
        };
        let mut stmt = db
            .prepare(
                "SELECT hash,count(*) OVER() FROM catalog_sets WHERE installation=?1 AND set_key=?2
            ORDER BY (hash=?3) DESC,hash LIMIT 100 OFFSET ?4",
            )
            .map_err(sql)?;
        let mut rows = stmt
            .query(params![
                source,
                key,
                hash,
                u32::try_from(offset).map_err(|_| Error::Unmanaged)?
            ])
            .map_err(sql)?;
        let mut items = Vec::new();
        let mut total = 0;
        while let Some(row) = rows.next().map_err(sql)? {
            total = row.get::<_, u32>(1).map_err(sql)? as usize;
            let id = row
                .get_ref(0)
                .map_err(sql)?
                .as_str()
                .map_err(|_| Error::Unmanaged)?;
            items.push(lookup(&db, id)?.ok_or(Error::Unmanaged)?);
        }
        if total == 0 {
            return Err(Error::Unmanaged);
        }
        Ok(DifficultySet {
            installation: source,
            total,
            items,
        })
    }

    /// Read a bounded cover from an authorized copy of one installed map.
    ///
    /// # Errors
    /// Returns an error for stale grants or a malformed revision.
    pub fn beatmap_cover(&self, hash: &str) -> Result<Option<Vec<u8>>, Error> {
        valid(hash)?;
        self.check_folders()?;
        let db = self.read_published(false)?;
        if sources::checked_value(&db, "catalog_commit")?.is_none()
            || !db
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM catalog_revisions WHERE hash=?1)",
                    [hash],
                    |r| r.get::<_, bool>(0),
                )
                .map_err(sql)?
        {
            return Ok(None);
        }
        let roots = maps::media_roots(&db)?;
        Ok(maps::find_cached(&db, hash, |map| {
            let file =
                maps::resolve_cached(&roots, Some(&map.root), Path::new(map.background.as_ref()?))?;
            osu_media::read_file(&file, 3 << 20).ok()
        })?)
    }
}
