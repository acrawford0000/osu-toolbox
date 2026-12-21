//! Base attributes and no-mod SS estimates for an inspected local revision.
use crate::{Error, Profile};
use lazer_pp::{Beatmap, Difficulty, any::DifficultyAttributes, model::hit_object::HitObjectKind};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{collections::VecDeque, sync::Mutex};

const CACHE_CAPACITY: usize = 128;
// Native callers can open more than one detail view. Keep just one map's file
// and difficulty calculation in flight in this process.
static RECENT: Mutex<VecDeque<([u8; 32], BeatmapDetails)>> = Mutex::new(VecDeque::new());

/// Base map settings and native lazer performance estimates for one exact revision.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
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
    /// Read verified map bytes and calculate its details on demand.
    ///
    /// Call from a background worker. A missing or unreadable revision returns
    /// `None`. Recently computed values stay in memory, and a live authorized
    /// copy is still required for each request.
    ///
    /// # Errors
    /// Reports invalid revision hashes, unavailable storage and concurrent requests.
    pub fn beatmap_details(&self, revision: &str) -> Result<Option<BeatmapDetails>, Error> {
        let mut cache = RECENT
            .try_lock()
            .map_err(|_| Error::Operation("A beatmap detail is already being read".into()))?;
        let Some(bytes) = self.beatmap_bytes(revision)? else {
            return Ok(None);
        };
        let key: [u8; 32] = Sha256::digest(&bytes).into();
        if let Some(index) = cache.iter().position(|(cached, _)| *cached == key)
            && let Some(entry) = cache.remove(index)
        {
            let details = entry.1;
            cache.push_back(entry);
            return Ok(Some(details));
        }
        let details = inspect(&bytes);
        if let Some(details) = details {
            if cache.len() == CACHE_CAPACITY {
                cache.pop_front();
            }
            cache.push_back((key, details));
        }
        Ok(details)
    }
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
    if let Ok(attrs) = Difficulty::new().lazer(true).checked_calculate(&map)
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
        use lazer_pp::osu::{OsuHitResults, OsuScoreState};

        let bytes = b"osu file format v14\n\n[Difficulty]\nSliderMultiplier:1\nSliderTickRate:1\n\n[TimingPoints]\n0,500,4,0,0,100,1,0\n\n[HitObjects]\n64,192,500,2,0,L|384:192,1,320\n320,96,2500,1,0\n";
        let map = Beatmap::from_bytes(bytes).unwrap();
        let attrs = Difficulty::new()
            .lazer(true)
            .checked_calculate_for_mode::<lazer_pp::osu::Osu>(&map)
            .unwrap();
        assert_eq!((attrs.n_sliders, attrs.n_large_ticks), (1, 3));
        let state = OsuScoreState {
            max_combo: attrs.max_combo,
            hitresults: OsuHitResults {
                n300: 2,
                large_tick_hits: 3,
                slider_end_hits: 1,
                ..OsuHitResults::default()
            },
            legacy_total_score: None,
        };
        let expected = attrs
            .performance()
            .lazer(true)
            .state(state)
            .calculate()
            .unwrap()
            .pp;
        assert_eq!(inspect(bytes).unwrap().ss_pp, Some(expected));
    }
}
