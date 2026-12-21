//! Query the committed score history before checking recording availability.
use super::{
    ReadBudget, ReplayAttempt, files_for_score, loose, media_stamp, metadata, playback_records,
};
use crate::{Error, Profile, collections::sql, sources};
use rusqlite::{Connection, functions::FunctionFlags, params};
use serde::Serialize;
use std::{
    borrow::Cow,
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::Path,
};

#[cfg(test)]
mod tests;

const PAGE: usize = 24;
const CANDIDATES: usize = 256;
const SEARCH_PROBE_BYTES: usize = 32 << 20;
const MOD_LABEL_CACHE: usize = 128;
const MAX_SET_REVISIONS: u16 = 4096;

/// Playable recordings selected from a bounded portion of the matching history.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplaySearchPage {
    /// Exact local score IDs or session-discovered loose export IDs.
    pub rows: Vec<ReplayAttempt>,
    /// Continue at this position, even after an empty page if candidates failed verification.
    pub next: Option<usize>,
    /// An installation is unavailable, its score index needs refreshing, or an export scan was incomplete.
    pub unavailable: bool,
    /// Loose exports are still being inspected. Repeat the current query from the first page.
    pub indexing: bool,
    /// Export inventory generation used for this page. Zero if no inventory was published.
    pub revision: u32,
}

/// Optional revision constraints, intersected before page boundaries.
#[derive(Default)]
pub struct ReplayScope<'a> {
    /// Exact replay beatmap MD5.
    pub hash: Option<&'a str>,
    /// Installed revision anchoring a mapset search, mutually exclusive with `hash`.
    pub mapset: Option<&'a str>,
    /// Shared collection ID and its expected revision.
    pub collection: Option<(&'a str, &'a str)>,
}

fn contains(members: &[u8], hash: &str) -> bool {
    osu_source::revision_md5(hash)
        .is_some_and(|id| members.as_chunks::<16>().0.binary_search(&id).is_ok())
}

fn set_members(db: &Connection, anchor: &str) -> Result<Vec<[u8; 16]>, Error> {
    let revision = osu_source::revision_md5(anchor).ok_or_else(filter_error)?;
    let mut out = vec![revision];
    if !crate::catalog::has_set_projection(db)? {
        return Ok(out);
    }
    // Each included installation must establish set membership through the
    // exact anchor. A sibling found in some other set does not expand this one.
    let mut stmt = db
        .prepare(
            "SELECT DISTINCT siblings.hash FROM catalog_sets roots
             JOIN catalog_sets siblings USING(installation,set_key)
             WHERE roots.hash=?1 LIMIT ?2",
        )
        .map_err(sql)?;
    let mut rows = stmt
        .query(params![anchor.to_ascii_lowercase(), MAX_SET_REVISIONS + 1])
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

struct Filter<'a> {
    query: Vec<String>,
    kind: Option<&'a str>,
    mode: Option<u8>,
    hash: Option<&'a str>,
}

impl<'a> Filter<'a> {
    fn new(
        query: &str,
        kind: Option<&'a str>,
        mode: Option<u8>,
        hash: Option<&'a str>,
    ) -> Result<Self, Error> {
        if query.len() > 256
            || kind.is_some_and(|s| !matches!(s, "stable" | "lazer"))
            || mode.is_some_and(|m| m > 3)
            || hash.is_some_and(|h| osu_source::revision_md5(h).is_none())
        {
            return Err(filter_error());
        }
        Ok(Self {
            query: fold(query).split_whitespace().map(str::to_owned).collect(),
            kind,
            mode,
            hash,
        })
    }

    fn matches(&self, export: &loose::Export) -> bool {
        let row = &export.attempt;
        self.kind.is_none_or(|kind| row.source == kind)
            && self.mode.is_none_or(|mode| row.mode == mode)
            && self
                .hash
                .is_none_or(|hash| hash.eq_ignore_ascii_case(&row.hash))
            && self
                .query
                .iter()
                .all(|term| export.search_text.contains(term))
    }
}

fn matches_metadata(
    terms: &[String],
    fields: &str,
    legacy_mods: Option<u32>,
    aliases_json: &str,
    mod_labels: &mut HashMap<u32, String>,
) -> bool {
    let fields = fold(fields);
    let missing = terms.iter().filter(|word| !fields.contains(word.as_str()));
    if missing.clone().next().is_none() {
        return true;
    }
    let mods = legacy_mods.map(|bits| {
        let label = || super::legacy_mod_text(bits).to_ascii_lowercase();
        if mod_labels.len() >= MOD_LABEL_CACHE {
            return mod_labels.get(&bits).map_or_else(
                || Cow::Owned(label()),
                |value| Cow::Borrowed(value.as_str()),
            );
        }
        Cow::Borrowed(mod_labels.entry(bits).or_insert_with(label).as_str())
    });
    let mut missing = missing.filter(|word| {
        mods.as_ref()
            .is_none_or(|mods| !mods.contains(word.as_str()))
    });
    if missing.clone().next().is_none() {
        return true;
    }
    if aliases_json.is_empty() || aliases_json == "[]" {
        return false;
    }
    let aliases = serde_json::from_str::<Vec<String>>(aliases_json).unwrap_or_default();
    let aliases = fold(&aliases.join(" "));
    missing.all(|word| aliases.contains(word.as_str()))
}

pub(super) fn fold(text: &str) -> String {
    let mut folded = text.to_lowercase();
    if folded.contains(['\u{27}', '\u{2019}']) {
        folded.retain(|ch| !matches!(ch, '\u{27}' | '\u{2019}'));
    }
    folded
}

impl Profile {
    /// Search installed stable and lazer recordings offline.
    ///
    /// Loose exports are searched by filename, player and available catalog metadata.
    /// The origin filter accepts `history` and `exports`, or omit it for both.
    /// Shared score history is filtered before the availability checks. Continue at
    /// the returned offset until it is absent. Begin again at zero after a rescan,
    /// installation change or change to the filters.
    ///
    /// # Errors
    /// Rejects invalid filters or offsets, changed grants and unavailable profile storage.
    pub fn search_replays(
        &self,
        query: &str,
        kind: Option<&str>,
        mode: Option<u8>,
        hash: Option<&str>,
        origin: Option<&str>,
        offset: usize,
    ) -> Result<ReplaySearchPage, Error> {
        self.search_scoped_replays(
            query,
            kind,
            mode,
            ReplayScope {
                hash,
                ..ReplayScope::default()
            },
            origin,
            offset,
        )
    }

    /// Search recordings in a published collection, mapset, or exact revision.
    /// Both exported files and imported scores use the same packed membership.
    ///
    /// # Errors
    /// As for [Self::search_replays], also rejects a changed collection.
    pub fn search_scoped_replays(
        &self,
        query: &str,
        kind: Option<&str>,
        mode: Option<u8>,
        scope: ReplayScope<'_>,
        origin: Option<&str>,
        offset: usize,
    ) -> Result<ReplaySearchPage, Error> {
        let filter = Filter::new(query, kind, mode, scope.hash)?;
        if scope.mapset.is_some_and(|anchor| {
            scope.hash.is_some() || osu_source::revision_md5(anchor).is_none()
        }) {
            return Err(filter_error());
        }
        if origin.is_some_and(|s| !matches!(s, "history" | "exports")) {
            return Err(Error::Operation("Invalid replay search origin".into()));
        }
        let _ = i64::try_from(
            offset
                .checked_add(CANDIDATES + PAGE)
                .ok_or_else(offset_error)?,
        )
        .map_err(|_| offset_error())?;
        self.check_folders()?;
        let mut members = scope
            .collection
            .map(|(id, version)| self.collection_members(id, version))
            .transpose()?;
        if let Some(anchor) = scope.mapset {
            let catalog = self.read_published(false)?;
            let mut set = set_members(&catalog, anchor)?;
            if let Some(collection) = &members {
                let ids = collection.as_chunks::<16>().0;
                set.retain(|id| ids.binary_search(id).is_ok());
            }
            members = Some(set.into_flattened());
        }
        let mut reader = self.music_reader()?;
        let db = reader.transaction().map_err(sql)?;
        let sources = sources::list(&db)?;
        let exports = if origin == Some("history") {
            loose::ExportSnapshot::default()
        } else {
            self.replay_exports(&sources)?
        };
        let (revision, indexing) = (exports.revision, exports.indexing);
        let unavailable = exports.unavailable
            || origin != Some("exports")
                && sources
                    .iter()
                    .filter(|s| kind.is_none_or(|k| s.kind == k))
                    .any(|s| stale_source(&db, s));
        let mut rows = Vec::with_capacity(PAGE);
        let mut export_count = 0;
        let mut seen = HashSet::new();
        for row in exports
            .rows
            .iter()
            .filter(|e| {
                filter.matches(e)
                    && members
                        .as_ref()
                        .is_none_or(|m| contains(m, &e.attempt.hash))
                    && seen.insert((&e.attempt.source, e.identity))
            })
            .map(|e| &e.attempt)
        {
            if export_count >= offset {
                if rows.len() == PAGE {
                    return Ok(ReplaySearchPage {
                        rows,
                        next: Some(offset + PAGE),
                        unavailable,
                        indexing,
                        revision,
                    });
                }
                rows.push(row.clone());
            }
            export_count += 1;
        }
        if origin == Some("exports") {
            return Ok(ReplaySearchPage {
                rows,
                next: None,
                unavailable,
                indexing,
                revision,
            });
        }
        let next = search_history(
            &db,
            &sources,
            filter,
            members,
            offset.saturating_sub(export_count),
            &mut rows,
        )?
        .map(|cursor| cursor + export_count);
        Ok(ReplaySearchPage {
            rows,
            next,
            unavailable,
            indexing,
            revision,
        })
    }

    /// Open a score or loose export found by [Self::search_replays].
    ///
    /// # Errors
    /// Rejects invalid export IDs, changed grants and unavailable profile storage.
    pub fn open_replay_result(
        &self,
        id: &str,
        kind: Option<&str>,
    ) -> Result<Option<Vec<u8>>, Error> {
        if kind.is_some_and(|s| !matches!(s, "stable" | "lazer")) {
            return Err(Error::Operation("Invalid replay source".into()));
        }
        let Some(key) = id.strip_prefix("export:") else {
            let Some(kind) = kind else {
                return self.replay_bytes(id);
            };
            self.check_folders()?;
            let mut reader = self.music_reader()?;
            let db = reader.transaction().map_err(sql)?;
            let mut rows = playback_records(&db, id)?;
            rows.retain(|score| score.source == kind);
            return Ok(super::local_bytes(
                &db,
                id,
                &rows,
                &mut ReadBudget::default(),
            )?);
        };
        if key.len() != 64
            || !key
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err(Error::Operation("Invalid replay export ID".into()));
        }
        self.check_folders()?;
        let reader = self.music_reader()?;
        let exports = self.replay_exports(&sources::list(&reader)?)?;
        Ok(exports
            .rows
            .iter()
            .find(|e| e.attempt.id == id && kind.is_none_or(|source| source == e.attempt.source))
            .and_then(loose::Export::open))
    }
}

fn offset_error() -> Error {
    Error::Operation("Invalid replay search offset".into())
}

fn filter_error() -> Error {
    Error::Operation("Invalid replay search filter".into())
}

fn stale_source(db: &Connection, source: &sources::GameSource) -> bool {
    if !source.is_readable() {
        return true;
    }
    let root = Path::new(&source.root);
    let install = sources::key(&source.kind, root);
    if source.kind == "lazer" {
        let indexed = metadata(db, &format!("replay_stamp:{install}"));
        return !media_stamp(root).is_ok_and(|value| indexed.as_ref() == Some(&value));
    }
    osu_media::safe_file(root, Path::new("scores.db")).is_some_and(|db_path| {
        let indexed = metadata(db, &format!("stable_stamp:{install}"));
        !crate::library::stamp(&db_path)
            .is_ok_and(|stamp| indexed.is_some_and(|v| v.contains(&format!("|{stamp}|catalog:"))))
    })
}

fn search_history(
    db: &Connection,
    sources: &[sources::GameSource],
    filter: Filter<'_>,
    members: Option<Vec<u8>>,
    offset: usize,
    output: &mut Vec<ReplayAttempt>,
) -> Result<Option<usize>, Error> {
    let scope = if filter.hash.is_some() {
        "lower(json_extract(s.data,'$.mapHash')) IN (
            SELECT lower(?1) UNION ALL SELECT sha FROM verified_revisions WHERE md5=lower(?1))"
    } else {
        "?1 IS NULL"
    };
    let membership = if let Some(members) = members {
        db.create_scalar_function(
            "in_replay_membership",
            1,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
            move |ctx| {
                Ok(ctx
                    .get_raw(0)
                    .as_str_or_null()?
                    .is_some_and(|hash| contains(&members, hash)))
            },
        )
        .map_err(sql)?;
        "in_replay_membership(CASE length(json_extract(s.data,'$.mapHash'))
          WHEN 64 THEN (SELECT md5 FROM verified_revisions WHERE sha=lower(json_extract(s.data,'$.mapHash')))
          ELSE json_extract(s.data,'$.mapHash') END)"
    } else {
        "1"
    };
    let matches = if filter.query.is_empty() {
        "1"
    } else {
        let terms = filter.query;
        let mod_labels = RefCell::new(HashMap::new());
        db.create_scalar_function(
            "matches_replay",
            3,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
            move |ctx| {
                Ok(matches_metadata(
                    &terms,
                    ctx.get_raw(0).as_str()?,
                    ctx.get(1)?,
                    ctx.get_raw(2).as_str_or_null()?.unwrap_or_default(),
                    &mut mod_labels.borrow_mut(),
                ))
            },
        )
        .map_err(sql)?;
        "matches_replay(concat_ws(' ',
            json_extract(s.data,'$.title'), json_extract(s.data,'$.titleRomanized'),
            json_extract(s.data,'$.artist'), json_extract(s.data,'$.artistRomanized'),
            json_extract(s.data,'$.difficulty'), json_extract(s.data,'$.player'),
            json_extract(s.data,'$.modsDisplay'), json_extract(s.data,'$.date')),
            CASE WHEN trim(coalesce(json_extract(s.data,'$.modsDisplay'),''))=''
                THEN json_extract(s.data,'$.mods') END,
            json_extract(s.data,'$.playerAliases'))"
    };

    let mut statements = db
        .prepare(&format!(
            "SELECT s.id FROM scores s WHERE {scope} AND {membership}
         AND (?2 IS NULL OR json_extract(s.data,'$.mode')=?2)
         AND (?3 IS NULL OR json_extract(s.data,'$.source')=?3 OR EXISTS (
             SELECT 1 FROM score_links a JOIN scores other ON other.id=a.alias_id
             WHERE a.canonical_id=s.id AND json_extract(other.data,'$.source')=?3))
         AND NOT EXISTS (SELECT 1 FROM score_links WHERE alias_id=s.id)
         AND {matches}
         ORDER BY json_extract(s.data,'$.date') COLLATE BINARY DESC,s.id
         LIMIT ?4 OFFSET ?5"
        ))
        .map_err(sql)?;
    let mut ids = statements
        .query(params![
            filter.hash,
            filter.mode,
            filter.kind,
            i64::try_from(CANDIDATES + 1).map_err(|_| offset_error())?,
            i64::try_from(offset).map_err(|_| offset_error())?
        ])
        .map_err(sql)?;
    let available: Vec<&sources::GameSource> = sources.iter().filter(|s| s.available()).collect();
    let mut cursor = offset;
    let mut budget = ReadBudget::default();
    let mut probe_bytes = SEARCH_PROBE_BYTES;
    while let Some(row) = ids.next().map_err(sql)? {
        if cursor - offset == CANDIDATES || output.len() == PAGE {
            return Ok(Some(cursor));
        }
        cursor += 1;
        let id: String = row.get(0).map_err(sql)?;
        let mut records = playback_records(db, &id)?;
        if records.is_empty() {
            continue;
        }
        if let Some(source) = matched_source(
            db,
            &records,
            &available,
            filter.kind,
            &mut budget,
            &mut probe_bytes,
        )? {
            let mut entry = ReplayAttempt::from(records.swap_remove(0));
            entry.source = source;
            output.push(entry);
        } else if budget.exhausted() || probe_bytes == 0 {
            // Retry the candidate with a fresh budget on the next page, except
            // when one pathological score exhausted the page all by itself.
            return Ok(Some(if cursor - offset == 1 {
                cursor
            } else {
                cursor - 1
            }));
        }
    }
    Ok(None)
}

fn matched_source(
    db: &Connection,
    records: &[crate::library::Score],
    sources: &[&sources::GameSource],
    kind: Option<&str>,
    budget: &mut ReadBudget,
    probe_bytes: &mut usize,
) -> Result<Option<String>, Error> {
    for score in records
        .iter()
        .filter(|s| kind.is_none_or(|k| s.source == k))
    {
        for file in files_for_score(db, score, sources.iter().copied()) {
            if loose::inspect(&file, probe_bytes, |header, _| {
                matches_header(header, score).then_some(())
            })
            .is_some()
            {
                return Ok(Some(score.source.clone()));
            }
        }
    }
    let Some(first) = records.first() else {
        return Ok(None);
    };
    if kind.is_some_and(|kind| kind != first.source) {
        return Ok(None);
    }
    let available = crate::online_replays::saved_bytes(db, &first.id, records, budget)?.is_some();
    Ok(available.then(|| first.source.clone()))
}

fn matches_header(header: osu_replay::wire::Header<'_>, score: &crate::library::Score) -> bool {
    let ticks = i128::from(header.ticks);
    let Some(parsed) = chrono::DateTime::parse_from_rfc3339(&score.date).ok() else {
        return false;
    };
    let date = i128::from(parsed.timestamp()) * 10_000_000
        + i128::from(parsed.timestamp_subsec_nanos() / 100)
        + 621_355_968_000_000_000;
    u8::from(header.mode) == score.mode
        && ticks.div_euclid(10_000).abs_diff(date.div_euclid(10_000)) <= 1
        && header
            .hash
            .is_some_and(|h| h.eq_ignore_ascii_case(&score.map_hash))
        && score.combo == u32::from(header.combo)
        && score.n300 == header.hits.n300
        && score.n100 == header.hits.n100
        && score.n50 == header.hits.n50
        && score.misses == header.hits.misses
        && (score.mode != 3 || score.n_geki == header.hits.n_geki)
        && (!matches!(score.mode, 2 | 3) || score.n_katu == header.hits.n_katu)
        && (score.source != "stable"
            || (header.player == Some(&score.player) && header.score == score.raw_score))
}
