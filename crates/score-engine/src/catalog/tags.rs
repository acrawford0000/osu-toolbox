//! Gameplay tags belong to the original difficulty. Score mods and conversions
//! never create new tag records. The installed catalog needs no score history.
mod cache;
mod community;
#[cfg(test)]
mod tests;

use crate::{Error, Profile, collections::sql, library, maps, scan, sources};
use rayon::prelude::*;
use rusqlite::Connection;
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashSet},
    path::PathBuf,
};

/// Origin of every tag in one [PatternTag].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PatternSource {
    /// Explicit gameplay tags from the osu! community.
    Community,
    /// Model output for a difficulty with no community gameplay labels.
    Estimated,
}

/// Gameplay labels for one exact native revision.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct PatternTag {
    /// Lowercase MD5 after projecting verified lazer SHA aliases.
    pub revision: String,
    /// Native osu! ruleset number, from 0 through 3.
    pub mode: u8,
    /// Provenance shared by all names in this item.
    pub source: PatternSource,
    /// Full gameplay tag names including the category.
    pub tags: Vec<String>,
}

/// Why a played revision has no applicable gameplay labels.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PatternGap {
    /// Cache lookup found no current result. No file check was requested.
    #[default]
    Pending,
    /// No approved copy supplied the exact revision during this analysis.
    Unavailable,
    /// Verified bytes were declined by the parser or feature extractor.
    Unsupported,
    /// A current estimate exists but has no confident labels.
    LowConfidence,
    /// All plays were conversions from another native ruleset.
    Converted,
}

/// One bounded result across the distinct revisions in an imported history.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PatternTags {
    /// Classifier version. A change invalidates estimates, including abstentions.
    pub version: &'static str,
    /// UTC date of the latest community snapshot used, in YYYY-MM-DD format.
    pub community_version: String,
    /// Only revisions with labels, sorted by MD5.
    pub items: Vec<PatternTag>,
    /// Untagged MD5, known native mode and reason. Unresolved SHA IDs stay in the worker.
    pub gaps: Vec<(String, Option<u8>, PatternGap)>,
    /// Distinct played revisions including unresolved lazer SHA-256 identifiers.
    pub total: u32,
    /// Unresolved revisions. In a cache-only query this includes maps awaiting analysis.
    pub missing: u32,
    /// Verified maps for which the model returned no confident labels.
    pub abstained: u32,
    /// Revisions played only as conversions.
    pub converted: u32,
    /// Model evaluations avoided, including cached abstentions.
    pub reused: u32,
    /// The caller cancelled. No partial result is returned.
    pub cancelled: bool,
}

#[derive(Default)]
struct Revision {
    played: u8,
    native: Option<u8>,
    // An empty community list records a confirmed removal at that snapshot.
    // Keep the estimate independent so it can resurface even while offline.
    community: Option<(i64, Vec<String>)>,
    estimate: Option<Vec<String>>,
    changed: Option<PatternSource>,
    // Read failures belong to this analysis only. A later run may find another copy.
    gap: PatternGap,
}

type Revisions = BTreeMap<String, Revision>;

impl Revision {
    fn converted(&self) -> bool {
        // Installed maps have no play filter. Only score queries exclude conversions.
        self.played != 0
            && self
                .native
                .is_some_and(|mode| self.played & (1 << mode) == 0)
    }

    fn needs_file(&self) -> bool {
        !self.converted() && (self.native.is_none() || (!self.tagged() && self.estimate.is_none()))
    }

    fn tagged(&self) -> bool {
        self.community
            .as_ref()
            .is_some_and(|(_, tags)| !tags.is_empty())
    }

    fn classify(&mut self, bytes: &[u8]) {
        if self.tagged() {
            if let Some(mode @ 0..=3) = osu_patterns::mode(bytes) {
                self.native = Some(mode);
                self.changed = Some(PatternSource::Community);
            } else {
                self.gap = PatternGap::Unsupported;
            }
        } else if let Some((mode @ 0..=3, tags)) = osu_patterns::predict(bytes) {
            self.native = Some(mode);
            self.estimate = Some(tags);
            self.changed = Some(PatternSource::Estimated);
        } else {
            self.gap = PatternGap::Unsupported;
        }
    }
}

/// Look up only the requested hashes in the caller's already open transaction.
pub(super) fn labels(
    db: Option<&Connection>,
    hashes: &[String],
) -> Result<BTreeMap<String, (PatternSource, Vec<String>)>, Error> {
    let mut rows: Revisions = hashes
        .iter()
        .map(|hash| (hash.clone(), Revision::default()))
        .collect();
    cache::load(None, &mut rows)?;
    if let Some(db) = db {
        cache::load_snapshot(db, &mut rows)?;
    }
    Ok(rows
        .into_iter()
        .filter_map(|(hash, row)| {
            if let Some((_, values)) = row.community
                && !values.is_empty()
            {
                return Some((hash, (PatternSource::Community, values)));
            }
            row.estimate
                .map(|values| (hash, (PatternSource::Estimated, values)))
        })
        .collect())
}

/// Visit every installed revision in title and hash order on the caller's snapshot.
pub(super) fn visit_installed(
    db: &Connection,
    mut visit: impl FnMut(&str, Option<u8>, Option<PatternSource>, &[String]) -> Result<(), Error>,
) -> Result<(), Error> {
    cache::installed(db, None, |hash, record| {
        match (record.community, record.estimate) {
            (Some((_, tags)), _) if !tags.is_empty() => {
                visit(hash, record.native, Some(PatternSource::Community), &tags)
            }
            (_, Some(tags)) if !tags.is_empty() => {
                visit(hash, record.native, Some(PatternSource::Estimated), &tags)
            }
            _ => visit(hash, record.native, None, &[]),
        }
    })
}

// Mirror the worker's canonical scores and verified SHA projection. Avoid
// deserializing calculator data, aliases, replays and artwork for this query.
fn played(profile: &Profile) -> Result<(Revisions, usize), Error> {
    let mut db = profile.music_reader()?;
    let tx = db.transaction().map_err(sql)?;
    library::check_size(&tx)?;
    let mut query = tx.prepare(
        "WITH plays AS (
           SELECT id, lower(json_extract(data,'$.mapHash')) AS hash,
                  json_extract(data,'$.mode') AS mode, json_extract(data,'$.source') AS client
           FROM scores
         )
         SELECT CASE length(p.hash) WHEN 64 THEN v.md5 ELSE p.hash END, p.mode,
                CASE WHEN p.client='lazer' AND length(p.hash)=64
                     AND p.hash NOT GLOB '*[^0-9a-f]*' THEN p.hash END
         FROM plays p LEFT JOIN verified_revisions v
           ON p.client='lazer' AND length(p.hash)=64 AND p.hash NOT GLOB '*[^0-9a-f]*' AND v.sha=p.hash
         WHERE p.mode IN (0,1,2,3) AND length(p.hash) IN (32,64)
           AND NOT EXISTS (
             SELECT 1 FROM score_links l JOIN scores c ON c.id=l.canonical_id
             WHERE l.alias_id=p.id AND NOT EXISTS
               (SELECT 1 FROM score_links a WHERE a.alias_id=c.id))",
    ).map_err(sql)?;
    let mut rows = query.query([]).map_err(sql)?;
    let mut revisions = Revisions::new();
    let mut unresolved = HashSet::new();
    while let Some(row) = rows.next().map_err(sql)? {
        let Some(mut hash) = row.get::<_, Option<String>>(0).map_err(sql)? else {
            if let Some(sha) = row.get::<_, Option<String>>(2).map_err(sql)?
                && sha.len() == 64
                && sha.bytes().all(|byte| byte.is_ascii_hexdigit())
            {
                unresolved.insert(sha);
            }
            continue;
        };
        if osu_source::revision_md5(&hash).is_none() {
            continue;
        }
        hash.make_ascii_lowercase();
        let mode: u8 = row.get(1).map_err(sql)?;
        let record = revisions.entry(hash).or_default();
        record.played |= 1 << mode;
        // There is no conversion into standard. Other rulesets need evidence
        // from the exact .osu bytes, even when the community labeled the map.
        if mode == 0 {
            record.native = Some(0);
        }
    }
    Ok((revisions, unresolved.len()))
}

impl PatternTags {
    fn new(count: usize, unresolved: usize) -> Result<Self, Error> {
        Ok(Self {
            version: osu_patterns::VERSION,
            community_version: community::DATE.to_owned(),
            items: Vec::new(),
            gaps: Vec::new(),
            total: u32::try_from(count).map_err(|_| Error::Unmanaged)?,
            missing: u32::try_from(unresolved).map_err(|_| Error::Unmanaged)?,
            abstained: 0,
            converted: 0,
            reused: 0,
            cancelled: false,
        })
    }

    fn finish(mut self, revisions: Revisions) -> Result<Self, Error> {
        // Each gap tuple fits in 64 bytes. Reserve that per MD5 first, then
        // charge the additional tag payload only for revisions with labels.
        let limit = || Error::Operation("Gameplay tags exceed the response limit".into());
        let mut budget = (32_usize << 20)
            .checked_sub(revisions.len().saturating_mul(64))
            .ok_or_else(limit)?;
        let mut latest = community::UPDATED;
        for (revision, record) in revisions {
            if let Some((updated, _)) = &record.community {
                latest = latest.max(*updated);
            }
            if record.converted() {
                self.converted += 1;
                self.gaps
                    .push((revision, record.native, PatternGap::Converted));
                continue;
            }
            let Some(mode) = record.native else {
                self.missing += 1;
                self.gaps.push((revision, None, record.gap));
                continue;
            };
            let (source, tags) = match (record.community, record.estimate) {
                (Some((_, tags)), _) if !tags.is_empty() => (PatternSource::Community, tags),
                (_, Some(tags)) => {
                    if record.changed != Some(PatternSource::Estimated) {
                        self.reused += 1;
                    }
                    if tags.is_empty() {
                        self.abstained += 1;
                        self.gaps
                            .push((revision, Some(mode), PatternGap::LowConfidence));
                        continue;
                    }
                    (PatternSource::Estimated, tags)
                }
                (_, None) => {
                    self.missing += 1;
                    self.gaps.push((revision, Some(mode), record.gap));
                    continue;
                }
            };
            // Names come from a finite ASCII vocabulary with no JSON escapes.
            let cost = 64 + tags.iter().map(|tag| tag.len() + 3).sum::<usize>();
            budget = budget.checked_sub(cost).ok_or_else(limit)?;
            self.items.push(PatternTag {
                revision,
                mode,
                source,
                tags,
            });
        }
        self.community_version = community::date(latest);
        Ok(self)
    }
}

impl Profile {
    /// Return bundled community tags and current cached results without scanning game folders.
    ///
    /// # Errors
    /// Returns a storage error for an unreadable or oversized history or catalog.
    pub fn cached_pattern_tags(&self) -> Result<PatternTags, Error> {
        let (mut revisions, unresolved) = played(self)?;
        let report = PatternTags::new(revisions.len() + unresolved, unresolved)?;
        if revisions.is_empty() {
            return Ok(report);
        }
        let path = super::checked_path(self.catalog_home()?)?;
        let cache = path.is_file().then(|| Self::reader_at(&path)).transpose()?;
        cache::load(cache.as_ref(), &mut revisions)?;
        report.finish(revisions)
    }

    /// Resolve gameplay tags on a blocking worker, reusing completed estimates.
    ///
    /// The callback receives (processed, total). Return true to cancel. Retrying
    /// reuses every completed batch, even when the originating host has closed.
    ///
    /// # Errors
    /// Returns [Error::Busy] for a conflicting writer. Also reports inaccessible
    /// storage, invalid grants and exceeded work or response limits.
    ///
    /// # Examples
    /// ```
    /// # fn example(profile: &score_engine::Profile) -> Result<(), score_engine::Error> {
    /// let result = profile.pattern_tags(|_, _| false)?;
    /// assert!(result.items.len() <= result.total as usize);
    /// # Ok(()) }
    /// ```
    pub fn pattern_tags(
        &self,
        mut progress: impl FnMut(usize, usize) -> bool,
    ) -> Result<PatternTags, Error> {
        self.check_folders()?;
        let _job = self.writer()?;
        let _publisher = self.catalog_writer()?;
        self.check_folders()?;
        let (mut revisions, unresolved) = played(self)?;
        let total = revisions.len() + unresolved;
        let mut report = PatternTags::new(total, unresolved)?;
        report.cancelled = progress(unresolved, total);
        if report.cancelled || revisions.is_empty() {
            return Ok(report);
        }

        let mut cache = self.catalog_connection()?;
        cache::initialize(&cache)?;
        cache::load(Some(&cache), &mut revisions)?;
        let files = self.read_published(false)?;
        if community::refresh(&files, community::Scope::Played(&mut revisions), || {
            progress(unresolved, total)
        })? {
            report.cancelled = true;
            return Ok(report);
        }
        // Both writer leases protect the selected index. Release the read
        // snapshot before the first batch so WAL checkpoints can still run.
        files.execute_batch("COMMIT").map_err(sql)?;
        self.check_folders()?;
        cache::save(
            &mut cache,
            revisions.iter().map(|(hash, entry)| (hash.as_str(), entry)),
        )?;

        let mut pending: Vec<_> = revisions
            .iter_mut()
            .filter(|(_, entry)| entry.needs_file())
            .map(|(hash, entry)| {
                // Also covers installations with no readable roots.
                entry.gap = PatternGap::Unavailable;
                (hash.as_str(), entry)
            })
            .collect();
        let mut done = total - pending.len();
        if progress(done, total) {
            report.cancelled = true;
            return Ok(report);
        }
        if pending.is_empty() {
            return report.finish(revisions);
        }
        // A shared publication can predate a newly adopted host's index or
        // omit a private recovery. Never combine the two sets of file grants.
        let published = sources::checked_value(&files, "catalog_commit")?.is_some();
        let mut indexes = vec![(maps::media_roots(&files)?, files)];
        if published {
            let local = self.music_reader()?;
            indexes.push((maps::media_roots(&local)?, local));
        }
        indexes.retain(|(roots, _)| !roots.is_empty());
        if indexes.is_empty() {
            if progress(total, total) {
                report.cancelled = true;
                return Ok(report);
            }
            return report.finish(revisions);
        }
        let control = scan::Controller::default();
        let mut analysis = Analysis::new(self, &control, indexes, cache)?;
        if analysis.run(&mut pending, |n| {
            done += n;
            progress(done, total)
        })? {
            report.cancelled = true;
            return Ok(report);
        }
        report.finish(revisions)
    }

    /// Analyze the published beatmap catalog without loading score history.
    ///
    /// Run on a blocking worker. The callback receives (processed, total) and
    /// can return true to cancel. The result is true if cancelled. Completed
    /// batches remain available to other apps and to [Self::pattern_tags].
    ///
    /// # Errors
    /// Returns [Error::Busy] for a conflicting writer. Also reports an unpublished
    /// or inaccessible catalog, changed folder grants and exceeded work limits.
    ///
    /// # Examples
    /// ```
    /// # fn example(profile: &score_engine::Profile) -> Result<(), score_engine::Error> {
    /// let cancelled = profile.analyze_beatmaps(|_, _| false)?;
    /// assert!(!cancelled);
    /// # Ok(()) }
    /// ```
    pub fn analyze_beatmaps(
        &self,
        mut progress: impl FnMut(usize, usize) -> bool,
    ) -> Result<bool, Error> {
        self.check_folders()?;
        let _job = self.writer()?;
        let _publisher = self.catalog_writer()?;
        self.check_folders()?;
        let files = self.read_published(false)?;
        if sources::checked_value(&files, "catalog_commit")?.is_none() {
            return Err("Refresh the beatmap catalog before analyzing maps."
                .to_owned()
                .into());
        }
        let total = files
            .query_row("SELECT count(*) FROM catalog_revisions", [], |row| {
                row.get::<_, u32>(0)
            })
            .map_err(sql)? as usize;
        if total > maps::MAX_MAPS {
            return Err(Error::Unmanaged);
        }
        let cancelled = progress(0, total);
        if cancelled || total == 0 {
            return Ok(cancelled);
        }
        files.execute_batch("COMMIT").map_err(sql)?;
        let mut cache = self.catalog_connection()?;
        cache::initialize(&cache)?;
        if community::refresh(&files, community::Scope::Installed(&mut cache), || {
            progress(0, total)
        })? {
            return Ok(true);
        }
        let control = scan::Controller::default();
        let indexes = vec![(maps::media_roots(&files)?, files)];
        let mut analysis = Analysis::new(self, &control, indexes, cache)?;
        let mut after = String::new();
        let mut done = 0;
        let mut page = Vec::with_capacity(256);
        while done < total {
            self.check_folders()?;
            page.clear();
            cache::installed(&analysis.cache, Some(&after), |hash, record| {
                page.push((hash.to_owned(), record));
                Ok(())
            })?;
            let (last, _) = page.last().ok_or(Error::Unmanaged)?;
            after.clone_from(last);
            cache::save(
                &mut analysis.cache,
                page.iter().map(|(hash, entry)| (hash.as_str(), entry)),
            )?;
            let count = page.len();
            let mut pending: Vec<_> = page
                .iter_mut()
                .filter(|(_, entry)| entry.needs_file())
                .map(|(hash, entry)| (hash.as_str(), entry))
                .collect();
            done += count - pending.len();
            if progress(done, total)
                || analysis.run(&mut pending, |n| {
                    done += n;
                    progress(done, total)
                })?
            {
                return Ok(true);
            }
        }
        self.check_folders()?;
        Ok(false)
    }
}

struct Analysis<'a> {
    profile: &'a Profile,
    indexes: Vec<(HashSet<PathBuf>, Connection)>,
    cache: Connection,
    session: scan::Session<'a>,
    remaining: u64,
}

impl<'a> Analysis<'a> {
    fn new(
        profile: &'a Profile,
        control: &'a scan::Controller,
        indexes: Vec<(HashSet<PathBuf>, Connection)>,
        cache: Connection,
    ) -> Result<Self, Error> {
        Ok(Self {
            profile,
            indexes,
            cache,
            session: scan::Session::new(control)?,
            remaining: 32_u64 << 30,
        })
    }

    fn run(
        &mut self,
        mut rest: &mut [(&str, &mut Revision)],
        mut progress: impl FnMut(usize) -> bool,
    ) -> Result<bool, Error> {
        // The connection stays on this thread. Bound in-flight map bytes to
        // 16 MiB plus one checked file, independent of revision count.
        while !rest.is_empty() {
            self.profile.check_folders()?;
            let mut batch = Vec::with_capacity(32);
            let mut n = 0;
            let before = self.remaining;
            for (hash, entry) in rest.iter_mut().take(32) {
                entry.changed = None;
                for (roots, db) in &self.indexes {
                    if let Some(bytes) =
                        super::read_md5(db, roots, hash, Some(&mut self.remaining))?
                    {
                        batch.push((&mut **entry, bytes));
                        break;
                    }
                }
                n += 1;
                if before - self.remaining >= 16 << 20 {
                    break;
                }
            }
            self.session.pool.install(|| {
                batch
                    .into_par_iter()
                    .for_each(|(entry, bytes)| entry.classify(&bytes));
            });
            self.profile.check_folders()?;
            let (finished, next) = rest.split_at_mut(n);
            cache::save(
                &mut self.cache,
                finished.iter().map(|(key, entry)| (*key, &**entry)),
            )?;
            rest = next;
            if progress(n) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
