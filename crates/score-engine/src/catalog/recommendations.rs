//! Read-only, revision-specific stable scoring scenarios for PP Recommender.
use super::{PatternSource, query::indexed_bytes, tags};
use crate::{Error, Profile, collections::sql, maps};
use lazer_pp::{Beatmap, Difficulty};
use osu_scores::{Hits, Ruleset};
use serde::Serialize;
use std::{
    collections::{BTreeSet, HashSet},
    path::{Path, PathBuf},
};

/// A calculated play. Accuracy reflects the discrete hit counts, in percent.
#[derive(Debug, Serialize)]
pub struct Estimate {
    /// Attainable percentage.
    pub accuracy: f64,
    /// Performance points before account weighting.
    pub pp: f64,
}

/// The fixed NM 98/99/100%, HD 98% and NM 98% one-miss presets.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    /// Online difficulty ID.
    pub id: u32,
    /// Online set ID.
    pub set: u32,
    /// Exact lowercase MD5.
    pub revision: String,
    /// Native ruleset.
    pub mode: u8,
    /// Song title.
    pub title: String,
    /// Offline estimate for local display only. Excluded from pool exports.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_reading: Option<String>,
    /// Supplied Latin metadata for local display only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_romanized: Option<String>,
    /// Song artist.
    pub artist: String,
    /// Difficulty name.
    pub difficulty: String,
    /// Unmodified star rating.
    pub stars: f64,
    /// Full combo.
    pub max_combo: u32,
    /// Community or inferred pattern names.
    pub tags: Vec<String>,
    /// Source of the displayed tags.
    pub origin: PatternSource,
    /// Missing values indicate unsupported scenarios.
    pub estimates: Vec<Option<Estimate>>,
    /// Clients with the same revision in the index.
    pub clients: Vec<&'static str>,
}

/// Project a verified native difficulty for use by both the pool builder and local reader.
/// Returns no candidate on rejected charts or missing online identity.
///
/// ```
/// assert!(score_engine::catalog::recommendations::project(b"").is_none());
/// ```
#[must_use]
pub fn project(bytes: &[u8]) -> Option<Candidate> {
    calculate(bytes, None, false)
}

fn calculate(
    bytes: &[u8],
    cached: Option<(PatternSource, Vec<String>)>,
    local: bool,
) -> Option<Candidate> {
    let meta = osu_media::parse(bytes).ok()?;
    let id = meta.beatmap_id?;
    let set = meta.set_id?;
    let mode = meta.mode;
    if [&meta.title, &meta.artist, &meta.difficulty]
        .into_iter()
        .any(|s| s.trim().is_empty() || s.len() > 512 || s.chars().any(char::is_control))
        || osu_patterns::mode(bytes)? != mode
    {
        return None;
    }
    let map = Beatmap::from_bytes(bytes).ok()?;
    if map.mode as u8 != mode || map.hit_objects.is_empty() {
        return None;
    }
    let attrs = Difficulty::new()
        .lazer(false)
        .checked_calculate(&map)
        .ok()?;
    let stars = attrs.stars();
    let max_combo = attrs.max_combo();
    if !stars.is_finite() || stars <= 0.0 || stars > 100.0 || !(1..=1_000_000).contains(&max_combo)
    {
        return None;
    }
    let estimate = |accuracy: f64, mods: u32, misses: u32| -> Option<Estimate> {
        let combo = if misses == 0 {
            max_combo
        } else {
            max_combo.checked_mul(4)? / 5
        };
        if mode != 3 && combo == 0 {
            return None;
        }
        let d = if mods == 0 {
            attrs.clone()
        } else {
            Difficulty::new()
                .lazer(false)
                .mods(mods)
                .checked_calculate(&map)
                .ok()?
        };
        let mut calc = d
            .performance()
            .lazer(false)
            .mods(mods)
            .accuracy(accuracy)
            .combo(combo)
            .misses(misses);
        let state = calc.checked_generate_state().ok()?;
        if state.misses != misses || (mode != 3 && state.max_combo != combo) {
            return None;
        }
        let hits = Hits {
            n300: state.n300,
            n100: state.n100,
            n50: state.n50,
            n_geki: state.n_geki,
            n_katu: state.n_katu,
            misses,
        };
        let accuracy = hits.stable_accuracy(Ruleset::try_from(mode).ok()?)?;
        let pp = calc.state(state).checked_calculate().ok()?.pp();
        ((0.0..=1_000_000.).contains(&pp) && (misses == 0 || accuracy < 100.0))
            .then_some(Estimate { accuracy, pp })
    };
    let estimates = vec![
        estimate(98., 0, 0),
        estimate(99., 0, 0),
        estimate(100., 0, 0),
        estimate(98., 8, 0),
        estimate(98., 0, 1),
    ];
    let (origin, tags) = cached
        .or_else(|| {
            tags::labels(None, std::slice::from_ref(&meta.hash))
                .ok()?
                .remove(&meta.hash)
        })
        .unwrap_or_else(|| {
            let names = osu_patterns::predict(bytes)
                .filter(|(native, _)| *native == mode)
                .map(|(_, v)| v)
                .unwrap_or_default();
            (PatternSource::Estimated, names)
        });
    if estimates.iter().all(Option::is_none)
        || tags.len() > 64
        || tags
            .iter()
            .any(|s| s.trim().is_empty() || s.len() > 128 || s.chars().any(char::is_control))
    {
        return None;
    }
    Some(Candidate {
        id,
        set,
        revision: meta.hash,
        mode,
        title_reading: if local {
            crate::readings::reading(&meta.title)
        } else {
            None
        },
        title_romanized: meta.title_romanized.filter(|s| {
            local && s != &meta.title && s.len() <= 512 && !s.chars().any(char::is_control)
        }),
        title: meta.title,
        artist: meta.artist,
        difficulty: meta.difficulty,
        stars,
        max_combo,
        tags,
        origin,
        estimates,
        clients: vec![],
    })
}

// Verify each client independently. Never infer a second live copy from an index row alone.
fn copies(
    db: &rusqlite::Connection,
    roots: &HashSet<PathBuf>,
    hash: &str,
    budget: &mut u64,
) -> Result<(Option<Vec<u8>>, Vec<&'static str>), Error> {
    let mut q=db.prepare_cached("SELECT r.installation,b.root,b.path FROM beatmap_files b JOIN catalog_roots r ON r.root=b.root WHERE b.present=1 AND b.hash=?1 ORDER BY r.installation,b.path LIMIT 64").map_err(sql)?;
    let mut rows = q.query([hash]).map_err(sql)?;
    let mut clients = Vec::new();
    let mut first = None;
    while let Some(row) = rows.next().map_err(sql)? {
        let grant: String = row.get(0).map_err(sql)?;
        let kind = if grant.starts_with("stable-") {
            "stable"
        } else if grant.starts_with("lazer-") {
            "lazer"
        } else {
            continue;
        };
        if clients.contains(&kind) {
            continue;
        }
        let root: String = row.get(1).map_err(sql)?;
        let path: String = row.get(2).map_err(sql)?;
        let Some(bytes) = indexed_bytes(roots, Path::new(&root), Path::new(&path)) else {
            continue;
        };
        *budget = budget
            .checked_sub(bytes.len() as u64)
            .ok_or_else(|| Error::Operation("PP read limit".into()))?;
        if crate::lazer::matches_map(&bytes, "", hash) {
            first.get_or_insert(bytes);
            clients.push(kind);
        }
        if clients.len() == 2 {
            break;
        }
    }
    clients.sort_unstable_by(|a, b| b.cmp(a));
    Ok((first, clients))
}

impl Profile {
    /// Confirm a difficulty still belongs to the requested client scope before dispatch.
    /// # Errors
    /// Reports invalid revisions, changed grants or a failed catalog read.
    pub fn pp_installed(&self, hash: &str, id: u32, set: u32, client: &str) -> Result<bool, Error> {
        self.check_folders()?;
        let db = self.read_published(false)?;
        let (bytes, clients) = copies(
            &db,
            &maps::media_roots(&db)?,
            &super::query::revision(hash)?,
            &mut (16_u64 << 20),
        )?;
        Ok((client == "both" || clients.contains(&client))
            && bytes
                .and_then(|b| osu_media::parse(&b).ok())
                .is_some_and(|m| {
                    m.beatmap_id == Some(id) && m.set_id == Some(set) && m.hash == hash
                }))
    }

    /// Stage an exact-revision pool from the published index without scanning or importing.
    /// Up to 96 additional indexed charts and 256 explicitly requested revisions are considered.
    /// ```no_run
    /// # fn read(p: &score_engine::Profile) -> Result<(),score_engine::Error> {
    /// let pool = p.pp_candidates(0, &[], || false)?;
    /// # Ok(()) }
    /// ```
    /// # Errors
    /// Returns a catalog error for missing publication, denied access, cancellation or bad input.
    pub fn pp_candidates(
        &self,
        mode: u8,
        revisions: &[String],
        cancel: impl Fn() -> bool,
    ) -> Result<Vec<Candidate>, Error> {
        if mode > 3 || revisions.len() > 256 {
            return Err(Error::Unmanaged);
        }
        self.check_folders()?;
        let db = self.read_published(false)?;
        let commit = crate::sources::checked_value(&db, "catalog_commit")?;
        if commit.is_none()
            || crate::sources::checked_value(&db, "catalog_online_commit")? != commit
            || !super::has_set_projection(&db)?
            || !db.table_exists(None, "catalog_online").map_err(sql)?
        {
            return Err(Error::Operation("Refresh the beatmap library first".into()));
        }
        let mut selected = revisions
            .iter()
            .map(|r| super::query::revision(r))
            .collect::<Result<BTreeSet<_>, _>>()?;

        let mut stmt=db.prepare("SELECT DISTINCT o.hash FROM catalog_online o JOIN catalog_modes m ON m.hash=o.hash WHERE m.mode=?1 AND o.beatmap_id>0 ORDER BY o.hash LIMIT 96").map_err(sql)?;
        for row in stmt
            .query_map([mode], |r| r.get::<_, String>(0))
            .map_err(sql)?
        {
            selected.insert(row.map_err(sql)?);
        }
        let hashes: Vec<_> = selected.into_iter().collect();
        let mut labels = tags::labels(Some(&db), &hashes)?;
        let roots = maps::media_roots(&db)?;
        let mut budget = 96_u64 << 20;
        let mut output = Vec::new();
        for hash in hashes {
            if cancel() {
                return Err(Error::Operation("Cancelled".into()));
            }
            let (bytes, clients) = copies(&db, &roots, &hash, &mut budget)?;
            let Some(bytes) = bytes else { continue };
            let Some(mut candidate) = calculate(&bytes, labels.remove(&hash), true) else {
                continue;
            };
            if candidate.mode != mode || candidate.revision != hash {
                continue;
            }
            candidate.clients = clients;
            if !candidate.clients.is_empty() {
                output.push(candidate);
            }
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::copies;
    use rusqlite::Connection;
    use std::{collections::HashSet, fs};

    #[test]
    fn stale_copy_does_not_imply_a_second_installation() -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let db = Connection::open_in_memory()?;
        db.execute_batch("CREATE TABLE catalog_roots(installation TEXT, root TEXT);
                          CREATE TABLE beatmap_files(root TEXT, path TEXT, hash TEXT, present INTEGER);")?;
        let mut roots = HashSet::new();
        let bytes = b"synthetic chart";
        let hash = format!("{:x}", md5::compute(bytes));
        for kind in ["stable", "lazer"] {
            let dir = temp.path().join(kind);
            fs::create_dir(&dir)?;
            let root = dir.canonicalize()?;
            let path = root.join("synthetic.osu");
            fs::write(&path, bytes)?;
            let folder = root.to_string_lossy();
            db.execute(
                "INSERT INTO catalog_roots VALUES(?1, ?2)",
                [&format!("{kind}-1"), folder.as_ref()],
            )?;
            db.execute(
                "INSERT INTO beatmap_files VALUES(?1, ?2, ?3, 1)",
                [folder.as_ref(), path.to_string_lossy().as_ref(), &hash],
            )?;
            roots.insert(root);
        }
        let mut budget = 1024;
        assert_eq!(
            copies(&db, &roots, &hash, &mut budget)?.1,
            ["stable", "lazer"]
        );
        fs::write(temp.path().join("stable/synthetic.osu"), b"changed")?;
        assert_eq!(copies(&db, &roots, &hash, &mut budget)?.1, ["lazer"]);
        assert!(copies(&db, &roots, &hash, &mut 1).is_err());
        Ok(())
    }
}
