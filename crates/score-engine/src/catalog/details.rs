//! Base attributes and no-mod SS estimates for an inspected local revision.
use crate::{
    Error, PlayedDifficulty, Profile, ReplayComparison, collections::sql,
    difficulty::snapshot_number, maps, ratings::CALCULATOR, sources,
};
use lazer_pp::{Beatmap, Difficulty, any::DifficultyAttributes, model::hit_object::HitObjectKind};
use rusqlite::{Connection, params};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{collections::VecDeque, sync::Mutex};

const CACHE_CAPACITY: usize = 128;
// Native callers can open more than one detail view. Keep just one map's file
// and difficulty calculation in flight in this process.
static RECENT: Mutex<VecDeque<([u8; 32], BeatmapDetails)>> = Mutex::new(VecDeque::new());

/// Base map settings and native lazer performance estimates for one exact revision.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BeatmapDetails {
    /// Native game mode, independent of conversions in saved scores.
    pub mode: u8,
    /// Circle size or mania column count.
    pub cs: f32,
    /// Approach rate.
    pub ar: f32,
    /// Overall difficulty.
    pub od: f32,
    /// Health drain.
    pub hp: f32,
    /// Lowest tempo from uninherited timing points.
    pub bpm_min: Option<f64>,
    /// Highest tempo from uninherited timing points.
    pub bpm_max: Option<f64>,
    /// Native no-mod span from the first object head through the last object end, in milliseconds.
    pub length_ms: Option<f64>,
    /// No-mod lazer star rating, if calculable.
    pub stars: Option<f64>,
    /// Estimated lazer PP at full combo and 100% accuracy with no mods.
    pub ss_pp: Option<f64>,
}

impl Profile {
    /// Index native, unmodified difficulty for all published revisions in resumable batches.
    ///
    /// Run on a blocking worker. Return true from the callback to stop after
    /// the current batch. Unavailable or unsupported maps remain unindexed.
    ///
    /// # Errors
    /// Rejects unpublished catalogs, changed grants, conflicting writers,
    /// excessive work and storage errors.
    ///
    /// # Examples
    /// ```
    /// # fn example(profile: &score_engine::Profile) -> Result<(), score_engine::Error> {
    /// let stopped = profile.index_beatmap_details(|done, total| done >= 16 && done < total)?;
    /// # Ok(()) }
    /// ```
    pub fn index_beatmap_details(
        &self,
        mut stop: impl FnMut(usize, usize) -> bool,
    ) -> Result<bool, Error> {
        self.check_folders()?;
        let _job = self.writer()?;
        let _publisher = self.catalog_writer()?;
        let files = self.read_published(false)?;
        if sources::checked_value(&files, "catalog_commit")?.is_none() {
            return Err(Error::Operation(
                "Refresh the beatmap library first.".into(),
            ));
        }
        let total = files
            .query_row("SELECT count(*) FROM catalog_revisions", [], |r| {
                r.get::<_, u32>(0)
            })
            .map_err(sql)? as usize;
        if total > maps::MAX_MAPS {
            return Err(Error::Unmanaged);
        }
        if stop(0, total) {
            return Ok(true);
        }
        let roots = maps::media_roots(&files)?;
        // Release the read snapshot before publishing batches. The writer
        // leases pin this inventory while WAL checkpoints remain possible.
        files.execute_batch("COMMIT").map_err(sql)?;
        let mut db = self.catalog_connection()?;
        let mut indexed = db.table_exists(None, "catalog_details").map_err(sql)?;
        let mut remaining = 32_u64 << 30;
        let mut after = String::new();
        let mut done = 0;
        let mut page = files
            .prepare("SELECT hash FROM catalog_revisions WHERE hash>?1 ORDER BY hash LIMIT 16")
            .map_err(sql)?;
        while done < total {
            self.check_folders()?;
            let mut additions = Vec::with_capacity(16);
            let mut rows = page.query([&after]).map_err(sql)?;
            let before = done;
            let start_budget = remaining;
            while let Some(row) = rows.next().map_err(sql)? {
                // Count rejected copies too. Recheck cancellation and grants
                // before starting another revision after 16 MiB of reads.
                if start_budget - remaining >= 16 << 20 {
                    break;
                }
                let hash = row
                    .get_ref(0)
                    .map_err(sql)?
                    .as_str()
                    .map_err(|_| Error::Unmanaged)?;
                osu_source::revision_md5(hash).ok_or(Error::Unmanaged)?;
                after.clear();
                after.push_str(hash);
                done += 1;
                if indexed && cached(&db, hash, None).is_some() {
                    continue;
                }
                let Some(bytes) = super::read_md5(&files, &roots, hash, Some(&mut remaining))?
                else {
                    continue;
                };
                // Apply the bounded chart preflight before mass calculation.
                if osu_patterns::mode(&bytes).is_some()
                    && let Some(item) = inspect(&bytes)
                {
                    additions.push((hash.to_owned(), Sha256::digest(&bytes).into(), item));
                }
            }
            drop(rows);
            if done == before || done > total {
                return Err(Error::Unmanaged);
            }
            self.check_folders()?;
            if !additions.is_empty() {
                save(&mut db, &additions).map_err(sql)?;
                indexed = true;
            }
            if stop(done, total) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Read verified map bytes and calculate its details on demand.
    ///
    /// Call from a background worker. A missing or unreadable revision returns
    /// `None`. Recently computed values stay in memory, and a live authorized
    /// copy is still required for each request.
    ///
    /// # Errors
    /// Reports invalid revision hashes and unavailable storage.
    pub fn beatmap_details(&self, revision: &str) -> Result<Option<BeatmapDetails>, Error> {
        Ok(self
            .detail_batch(&[revision.to_owned()], false)?
            .pop()
            .flatten())
    }

    /// Read up to 16 map previews in request order using one authorized snapshot.
    /// A matching inventory stamp suffices for a preview. Playback and explicit
    /// inspection still require verified file content.
    /// # Errors
    /// Rejects invalid hashes, oversized requests and unavailable storage.
    pub fn beatmap_card_details(
        &self,
        revisions: &[String],
    ) -> Result<Vec<Option<BeatmapDetails>>, Error> {
        self.detail_batch(revisions, true)
    }

    fn detail_batch(
        &self,
        revisions: &[String],
        previews: bool,
    ) -> Result<Vec<Option<BeatmapDetails>>, Error> {
        if revisions.len() > 16 {
            return Err(Error::Operation("Too many map previews".into()));
        }
        let hashes = revisions
            .iter()
            .map(|h| super::query::revision(h))
            .collect::<Result<Vec<_>, _>>()?;
        let mut recent = RECENT.lock().map_err(|_| Error::Busy)?;
        self.check_folders()?;
        let db = self.read_published(false)?;
        let roots = crate::maps::media_roots(&db)?;
        let shared = db
            .table_exists(Some("main"), "catalog_revisions")
            .unwrap_or(false);
        let enabled = shared && db.table_exists(None, "catalog_details").unwrap_or(false);
        let mut output = Vec::with_capacity(hashes.len());
        let mut additions = Vec::new();
        let mut budget = 64_u64 << 20;
        for hash in hashes {
            if previews
                && enabled
                && let Some((_, item)) = cached(&db, &hash, None)
                && live(&db, &roots, &hash)
            {
                output.push(Some(item));
                continue;
            }
            let read = if previews {
                if budget == 0 {
                    None
                } else {
                    match super::read_md5(&db, &roots, &hash, Some(&mut budget)) {
                        Err(_) if budget == 0 => None,
                        result => result?,
                    }
                }
            } else {
                super::read_md5(&db, &roots, &hash, None)?
            };
            let Some(bytes) = read else {
                output.push(None);
                continue;
            };
            let key: [u8; 32] = Sha256::digest(&bytes).into();
            let saved = enabled.then(|| cached(&db, &hash, Some(&key))).flatten();
            let value = if let Some(index) = recent.iter().position(|(k, _)| k == &key) {
                recent.remove(index).map(|(_, v)| v)
            } else {
                saved.map(|(_, v)| v).or_else(|| inspect(&bytes))
            };
            if let Some(item) = value {
                if recent.len() == CACHE_CAPACITY {
                    recent.pop_front();
                }
                recent.push_back((key, item));
                if shared && saved.is_none() {
                    additions.push((hash, key, item));
                }
            }
            output.push(value);
        }
        drop(db);
        drop(recent);
        if !additions.is_empty()
            && let Ok(mut writer) = self.catalog_connection()
        {
            // Optional acceleration. Never make a successful read depend on a writer.
            let _ = save(&mut writer, &additions);
        }
        Ok(output)
    }
}

pub(super) const POLICY: &str = "native-nomod-details-v3";

// Both ordered search paths use the same bounded, versioned projection.
pub(super) const SEARCH_COLUMN: &str =
    "CASE WHEN length(CAST(base.data AS BLOB))<2048 AND length(base.sha)=32 THEN base.data END";
pub(super) const SEARCH_JOIN: &str =
    " LEFT JOIN catalog_details base ON base.hash=r.hash AND base.calculator=? AND base.policy=?";

pub(super) fn matches(data: Option<&str>, comparisons: &[ReplayComparison]) -> Option<bool> {
    let item = decode(data?)?;
    if item.stars.is_none() && comparisons.iter().any(ReplayComparison::needs_rating) {
        return None;
    }
    let stats = PlayedDifficulty {
        ar: snapshot_number(item.ar),
        od: snapshot_number(item.od),
        cs: snapshot_number(item.cs),
        hp: snapshot_number(item.hp),
    };
    Some(
        comparisons
            .iter()
            .all(|c| c.matches(item.stars, Some(stats))),
    )
}

fn cached(
    db: &Connection,
    hash: &str,
    key: Option<&[u8; 32]>,
) -> Option<([u8; 32], BeatmapDetails)> {
    let mut query = db
        .prepare_cached(
            "SELECT sha,data FROM catalog_details WHERE hash=?1 AND calculator=?2 AND policy=?3
         AND length(CAST(data AS BLOB))<2048 AND length(sha)=32",
        )
        .ok()?;
    let (digest, data): ([u8; 32], String) = query
        .query_row(params![hash, CALCULATOR, POLICY], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .ok()?;
    if key.is_some_and(|k| k != &digest) {
        return None;
    }
    decode(&data).map(|item| (digest, item))
}

pub(super) fn decode(data: &str) -> Option<BeatmapDetails> {
    let item: BeatmapDetails = serde_json::from_str(data).ok()?;
    (item.mode <= 3
        && [item.ar, item.od, item.hp, item.cs]
            .iter()
            .all(|n| n.is_finite())
        && [item.length_ms, item.stars, item.ss_pp]
            .into_iter()
            .flatten()
            .all(|n| n.is_finite() && n >= 0.0)
        && match (item.bpm_min, item.bpm_max) {
            (Some(lo), Some(hi)) => lo > 0.0 && hi >= lo && hi.is_finite(),
            (None, None) => true,
            _ => false,
        })
    .then_some(item)
}

fn live(
    db: &Connection,
    roots: &std::collections::HashSet<std::path::PathBuf>,
    hash: &str,
) -> bool {
    let Ok(mut q) = db.prepare_cached(
        "SELECT root,path,stamp FROM beatmap_files WHERE hash=?1 AND present=1 LIMIT 64",
    ) else {
        return false;
    };
    let Ok(rows) = q.query_map([hash], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    }) else {
        return false;
    };
    for (root, path, stamp) in rows.flatten() {
        let root = std::path::Path::new(&root);
        let path = std::path::Path::new(&path);
        if roots.contains(root)
            && osu_media::pinned_directory(root)
            && osu_media::safe_file(root, path).as_deref() == Some(path)
            && let Ok(current) = crate::library::stamp(path)
            && stamp.starts_with(&format!("{}:{current}:", crate::maps::FILE_INDEX_VERSION))
        {
            return true;
        }
    }
    false
}

fn save(db: &mut Connection, items: &[(String, [u8; 32], BeatmapDetails)]) -> rusqlite::Result<()> {
    db.busy_timeout(std::time::Duration::from_millis(25))?;
    let tx = db.transaction()?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS catalog_details(
        hash TEXT NOT NULL, calculator TEXT NOT NULL, policy TEXT NOT NULL, sha BLOB NOT NULL,
        data TEXT NOT NULL, PRIMARY KEY(hash,calculator,policy)) WITHOUT ROWID",
    )?;
    for (hash, key, item) in items {
        if let Ok(data) = serde_json::to_string(item) {
            tx.execute(
                "INSERT OR REPLACE INTO catalog_details SELECT ?1,?2,?3,?4,?5
                WHERE EXISTS(SELECT 1 FROM catalog_revisions WHERE hash=?1)",
                params![hash, CALCULATOR, POLICY, key, data],
            )?;
        }
    }
    tx.commit()
}

fn inspect(bytes: &[u8]) -> Option<BeatmapDetails> {
    let map = Beatmap::from_bytes(bytes).ok()?;
    if [map.cs, map.ar, map.od, map.hp]
        .iter()
        .any(|x| !x.is_finite())
    {
        return None;
    }
    let bpm = map
        .timing_points
        .iter()
        .map(lazer_pp::model::control_point::TimingPoint::bpm)
        .filter(|&value| value.is_finite() && value > 0.0);
    let (bpm_min, bpm_max) = bpm.fold((None::<f64>, None::<f64>), |(min, max), value| {
        (
            Some(min.map_or(value, |previous| previous.min(value))),
            Some(max.map_or(value, |previous| previous.max(value))),
        )
    });
    let mut details = BeatmapDetails {
        mode: map.mode as u8,
        // Match the calculator's native mania column count.
        cs: if map.mode as u8 == 3 {
            map.cs.round_ties_even().max(1.0)
        } else {
            map.cs
        },
        ar: map.ar,
        od: map.od,
        hp: map.hp,
        bpm_min,
        bpm_max,
        length_ms: playable_length(&map, bytes),
        stars: None,
        ss_pp: None,
    };
    if map.hit_objects.is_empty() {
        return Some(details);
    }
    if let Some(attrs) = osu_scores::native::Chart::unmodified(bytes, &map) {
        details.stars = Some(attrs.stars());
        let pp = attrs.perfect_pp();
        details.ss_pp = pp.is_finite().then_some(pp);
    } else if let Ok(attrs) = Difficulty::new().lazer(true).checked_calculate(&map)
        && attrs.max_combo() > 0
    {
        let stars = attrs.stars();
        details.stars = stars.is_finite().then_some(stars);
        let pp = perfect(attrs);
        details.ss_pp = pp.is_finite().then_some(pp);
    }
    Some(details)
}

fn playable_length(map: &Beatmap, bytes: &[u8]) -> Option<f64> {
    // The PP parser already supplies exact hold and spinner durations. For
    // maps with sliders, use the shared geometry reader's repeat, tempo and SV
    // handling instead of implementing their tails a second time.
    if map.hit_objects.iter().any(|object| object.is_slider()) {
        let decoded = osu_replay::beatmap(bytes).ok()?;
        return span(
            decoded
                .objects
                .iter()
                .map(|object| (object.time, object.end)),
        );
    }
    span(map.hit_objects.iter().map(|object| {
        let duration = match &object.kind {
            HitObjectKind::Spinner(spinner) => spinner.duration,
            HitObjectKind::Hold(hold) => hold.duration,
            HitObjectKind::Circle | HitObjectKind::Slider(_) => 0.0,
        };
        (object.start_time, object.start_time + duration)
    }))
}

fn span(objects: impl IntoIterator<Item = (f64, f64)>) -> Option<f64> {
    let mut first = f64::INFINITY;
    let mut last = f64::NEG_INFINITY;
    for (head, tail) in objects {
        if !head.is_finite() || !tail.is_finite() || tail < head {
            return None;
        }
        first = first.min(head);
        last = last.max(tail);
    }
    let duration = last - first;
    duration.is_finite().then_some(duration)
}

fn perfect(attrs: DifficultyAttributes) -> f64 {
    let combo = attrs.max_combo();
    let slider_hits = match &attrs {
        DifficultyAttributes::Osu(osu) => Some((osu.n_large_ticks, osu.n_sliders)),
        _ => None,
    };
    let mut performance = attrs
        .performance()
        .lazer(true)
        .accuracy(100.0)
        .combo(combo)
        .misses(0);
    if let Some((ticks, tails)) = slider_hits {
        performance = performance.large_tick_hits(ticks).slider_end_hits(tails);
    }
    performance.calculate().pp()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_card_round_trips_exact_stats() -> rusqlite::Result<()> {
        let mut db = Connection::open_in_memory()?;
        db.execute_batch("CREATE TABLE catalog_revisions(hash TEXT); INSERT INTO catalog_revisions VALUES('map')")?;
        let mut item = inspect(b"osu file format v14\n[Difficulty]\nCircleSize:4\n").unwrap();
        for i in 1..100 {
            item.stars = Some(f64::from(i) / 7.0);
            item.ss_pp = Some(100.0 / f64::from(i));
            save(&mut db, &[("map".into(), [1; 32], item)])?;
            assert_eq!(cached(&db, "map", None), Some(([1; 32], item)));
        }
        Ok(())
    }

    const TIMING: &str = "0,500,4,0,0,100,1,0\n250,-20,4,0,0,100,0,0\n1000,375,4,0,0,100,1,0";

    #[test]
    fn reports_native_base_values_and_ss_in_all_four_modes() {
        for mode in 0..=3 {
            let cs = if mode == 3 { 4.5 } else { 4.0 };
            let map = format!(
                "osu file format v14\n\n[General]\nMode:{mode}\n\n[Difficulty]\nCircleSize:{cs}\nHPDrainRate:0\nOverallDifficulty:8\nApproachRate:9.5\n\n[TimingPoints]\n{TIMING}\n\n[HitObjects]\n64,192,500,1,0\n320,192,875,1,0\n192,192,1250,1,0\n448,192,1625,1,0\n"
            );
            let details = inspect(map.as_bytes()).unwrap();
            assert_eq!(details.mode, mode);
            assert_eq!(
                (details.cs, details.ar, details.od, details.hp),
                (4.0, 9.5, 8.0, 0.0)
            );
            assert_eq!(
                (details.bpm_min, details.bpm_max),
                (Some(120.0), Some(160.0))
            );
            assert!(details.stars.is_some_and(|value| value > 0.0));
            assert!(details.ss_pp.is_some_and(|value| value > 0.0));
        }
    }

    #[test]
    fn omits_projections_for_maps_without_objects_or_timing() {
        let empty = inspect(b"osu file format v14\n\n[Difficulty]\nCircleSize:4\n").unwrap();
        assert_eq!(
            (
                empty.bpm_min,
                empty.bpm_max,
                empty.stars,
                empty.ss_pp,
                empty.length_ms
            ),
            (None, None, None, None, None)
        );
    }

    #[test]
    fn playable_length_follows_repeating_slider_beyond_later_tap() {
        let bytes = b"osu file format v14\n\n[Difficulty]\nSliderMultiplier:1\nSliderTickRate:1\n\n[TimingPoints]\n0,500,4,0,0,100,1,0\n900,-50,4,0,0,100,0,0\n\n[HitObjects]\n64,192,500,1,0\n64,192,1000,2,0,L|384:192,3,320\n320,96,1600,1,0\n";
        let length = inspect(bytes).unwrap().length_ms.unwrap();
        assert!((length - 2900.0).abs() < 0.001);
    }

    #[test]
    fn playable_length_includes_earlier_hold_and_spinner_ends() {
        let mania = b"osu file format v14\n\n[General]\nMode:3\n\n[Difficulty]\nCircleSize:4\n\n[TimingPoints]\n0,500,4,0,0,100,1,0\n\n[HitObjects]\n64,192,600,1,0\n192,192,750,128,0,2200:0:0:0:0:\n320,96,1000,1,0\n";
        assert_eq!(inspect(mania).unwrap().length_ms, Some(1600.0));
        let standard = b"osu file format v14\n\n[TimingPoints]\n0,500,4,0,0,100,1,0\n\n[HitObjects]\n64,192,500,1,0\n256,192,600,8,0,1800\n320,96,1100,1,0\n";
        assert_eq!(inspect(standard).unwrap().length_ms, Some(1300.0));
        assert_eq!(span([(900.0, 900.0)]), Some(0.0));
        assert_eq!(span([(900.0, f64::NAN)]), None);
    }

    #[test]
    fn ss_pp_includes_every_standard_slider_tick_and_tail() {
        let bytes = b"osu file format v14\n\n[Difficulty]\nSliderMultiplier:1\nSliderTickRate:1\n\n[TimingPoints]\n0,500,4,0,0,100,1,0\n\n[HitObjects]\n64,192,500,2,0,L|384:192,1,320\n320,96,2500,1,0\n";
        // Official 2026.1223.1-lazer, two great hits, three large ticks and one tail.
        let result = inspect(bytes).unwrap();
        assert!((result.stars.unwrap() - 0.08474428911926055).abs() < 1e-10);
        assert!((result.ss_pp.unwrap() - 4.007582394482291).abs() < 1e-9);
    }
}
