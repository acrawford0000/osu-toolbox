//! Offline, partial-play performance. The caller supplies estimated score states
//! in judgement order. Recorded totals must never be distributed backwards.

use crate::Error;
use rosu_map::section::general::GameMode;
use rosu_pp::{
    Beatmap, Difficulty,
    any::{DifficultyAttributes, ScoreState},
};
use serde::{
    Deserialize, Deserializer,
    de::{self, SeqAccess, Visitor},
};
use std::fmt;

const MAX_SAMPLES: usize = 4096;
fn read_samples<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Sample>, D::Error> {
    struct Checkpoints;
    impl<'de> Visitor<'de> for Checkpoints {
        type Value = Vec<Sample>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "at most {MAX_SAMPLES} checkpoints")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut samples = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(MAX_SAMPLES));
            while let Some(item) = seq.next_element()? {
                if samples.len() == MAX_SAMPLES {
                    return Err(de::Error::invalid_length(MAX_SAMPLES + 1, &self));
                }
                samples.push(item);
            }
            Ok(samples)
        }
    }
    deserializer.deserialize_seq(Checkpoints)
}

/// Native ruleset and recorded, fixed clock rate shared by both charts.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DifficultySettings {
    mode: u8,
    mods: u32,
    rate: f64,
    lazer: bool,
    #[serde(default)]
    classic_slider: bool,
}

/// A bounded attempt summary sampled at nondecreasing object counts.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    #[serde(flatten)]
    settings: DifficultySettings,
    #[serde(deserialize_with = "read_samples")]
    samples: Vec<Sample>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Sample {
    passed: u32,
    combo: u32,
    // Miss, 50, 100, 300, Katu and Geki in replay viewer grade order.
    grades: [u32; 6],
    ticks: u32,
    ends: u32,
    small_ticks: u32,
    #[serde(default)]
    judged_slider_parts: Option<[u32; 2]>,
}

impl Sample {
    fn state(&self) -> ScoreState {
        let [misses, n50, n100, n300, n_katu, n_geki] = self.grades;
        ScoreState {
            max_combo: self.combo,
            osu_large_tick_hits: self.ticks,
            osu_small_tick_hits: self.small_ticks,
            slider_end_hits: self.ends,
            n_geki,
            n_katu,
            n300,
            n100,
            n50,
            misses,
            legacy_total_score: None,
        }
    }
}

fn prepare(
    bytes: &[u8],
    settings: &DifficultySettings,
    cancelled: &impl Fn() -> bool,
) -> Result<(Beatmap, Difficulty, crate::Beatmap), Error> {
    if bytes.len() > 8 << 20 || !(0.1..=4.0).contains(&settings.rate) {
        return Err(Error::Limit);
    }
    if cancelled() {
        return Err(Error::Cancelled);
    }
    // Apply the same line, slider expansion and geometry limits as playback.
    let chart = crate::beatmap_with_cancel(bytes, cancelled)?;
    if chart.mode != settings.mode {
        return Err(Error::Invalid);
    }
    let map = Beatmap::from_bytes(bytes).map_err(|_| Error::Beatmap)?;
    if map.mode as u8 != settings.mode {
        return Err(Error::Invalid);
    }
    if map.mode == GameMode::Catch {
        // Overlapping sliders and showers independently expand to tiny
        // droplets / bananas. rosu-pp 4.0.1 advances shower times in f32
        // where adding 1ms at 2^24 ms could stop making progress.
        let mut total = 0.0;
        for object in &chart.objects {
            total += object.end - object.time;
            if total > 6_000_000.0
                || (matches!(object.kind.as_str(), "spinner" | "hold")
                    && object.time.abs().max(object.end.abs()) >= 16_777_216.0)
            {
                return Err(Error::Limit);
            }
        }
    }
    let mut mods = rosu_mods::GameModsIntermode::from_bits(settings.mods);
    if settings.classic_slider {
        if !settings.lazer || map.mode != GameMode::Osu {
            return Err(Error::Invalid);
        }
        mods.insert(rosu_mods::GameModIntermode::Classic);
    }
    let difficulty = Difficulty::new()
        .mods(mods)
        .clock_rate(settings.rate)
        .lazer(settings.lazer);
    Ok((map, difficulty, chart))
}

/// Calculate one seekable series of estimated PP for a native ruleset.
///
/// # Errors
/// Returns [`Error::Invalid`] for incompatible or inconsistent states,
/// [`Error::Limit`] for excessive work, [`Error::Beatmap`] for malformed maps
/// and [`Error::Cancelled`] when a different replay supersedes this job.
pub fn live_performance(
    bytes: &[u8],
    progress: &Progress,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<f64>, Error> {
    if progress.samples.is_empty() || progress.samples.len() > MAX_SAMPLES {
        return Err(Error::Limit);
    }
    let (map, difficulty, _) = prepare(bytes, &progress.settings, &cancelled)?;
    let mut gradual = difficulty
        .clone()
        .checked_gradual_difficulty(&map)
        .map_err(|_| Error::Limit)?;
    let mut points = Vec::with_capacity(progress.samples.len());
    let objects = gradual.len();
    let mut consumed = 0;
    let mut previous = 0;
    let mut prefix = None;
    let modern_holds = map.mode == GameMode::Mania && progress.settings.lazer;
    // Different mania lanes can be judged out of chart order. A short hold
    // can finish before an earlier tap expires, even within a single chord.
    let holds = if modern_holds {
        map.hit_objects.iter().filter(|o| o.is_hold_note()).count()
    } else {
        0
    };
    for sample in &progress.samples {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        let advance = sample.passed.checked_sub(previous).ok_or(Error::Invalid)?;
        if !(1..=250_000).contains(&sample.passed)
            || sample.combo > 250_000
            || sample.grades.iter().any(|&count| count > 250_000)
            || sample.ticks > 250_000
            || sample.ends > 250_000
            || sample.small_ticks > 250_000
            || sample.passed as usize > objects
        {
            return Err(Error::Invalid);
        }
        let state = sample.state();
        let hits = if map.mode == GameMode::Catch {
            state.n300 + state.n100 + state.misses
        } else {
            state.total_hits(map.mode)
        };
        // Mania hold tails are separate lazer grades but the gradual
        // difficulty cursor advances only once per source note.
        let max_grades = if modern_holds {
            2 * sample.passed
        } else {
            sample.passed
        };
        if !(sample.passed..=max_grades).contains(&hits)
            || (map.mode != GameMode::Osu && sample.ticks + sample.ends + sample.small_ticks > 0)
        {
            return Err(Error::Invalid);
        }
        // Ticks and releases update a prefix without advancing the difficulty cursor.
        if advance > 0 {
            let passed = sample.passed as usize;
            // rosu-pp 4.0.1 visits the first two raw taiko objects even
            // when they are rolls or swells. Its advertised length only
            // includes circles. Calculate the last one or two directly.
            let mut target = passed;
            if map.mode == GameMode::Taiko {
                for obj in map.hit_objects.iter().take(2) {
                    if !obj.is_circle() {
                        target += 1;
                    }
                }
                if passed == 1 && map.hit_objects[0].is_circle() {
                    target = 1;
                }
            }
            prefix = if target > objects
                || (map.mode == GameMode::Taiko && map.hit_objects.len() <= 2)
            {
                Some(
                    difficulty
                        .clone()
                        .passed_objects(sample.passed)
                        .calculate(&map),
                )
            } else {
                let result = gradual.nth(target - consumed - 1);
                consumed = target;
                result
            };
        }
        let mut attrs = prefix.clone().ok_or(Error::Invalid)?;
        match &mut attrs {
            // rosu-pp otherwise fills unjudged hold tails with perfect hits.
            DifficultyAttributes::Mania(a) if modern_holds => {
                let releases = hits - sample.passed;
                if releases as usize > holds {
                    return Err(Error::Invalid);
                }
                a.n_hold_notes = releases;
            }
            // A passed lazer slider head is a timed judgement. Keep its
            // head in the accuracy denominator and exclude future parts.
            DifficultyAttributes::Osu(a)
                if progress.settings.lazer && !progress.settings.classic_slider =>
            {
                if let Some([ticks, ends]) = sample.judged_slider_parts {
                    if ticks > 250_000
                        || ends > sample.passed
                        || ticks < sample.ticks
                        || ends < sample.ends
                    {
                        return Err(Error::Invalid);
                    }
                    let pending = a.n_sliders.saturating_sub(ends);
                    let future_ticks = a.n_large_ticks.saturating_sub(ticks);
                    a.n_circles += pending;
                    a.n_sliders -= pending;
                    a.n_large_ticks -= future_ticks;
                    a.max_combo = a.max_combo.saturating_sub(pending + future_ticks);
                }
            }
            // Tiny droplets belong to the interval between two combo objects.
            DifficultyAttributes::Catch(a) => a.n_tiny_droplets = state.n50 + state.n_katu,
            _ => {}
        }
        let pp = attrs
            .performance()
            .state(state)
            .difficulty(difficulty.clone())
            .passed_objects(sample.passed)
            .calculate()
            .pp();
        if !pp.is_finite() || pp < 0.0 {
            return Err(Error::Invalid);
        }
        points.push(pp);
        previous = sample.passed;
    }
    Ok(points)
}

mod strain;
pub use strain::difficulty_timeline;

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn fixture(mode: u8, lazer: bool) -> (String, Progress) {
        let map = format!(
            "osu file format v14\n[General]\nMode:{mode}\n[Difficulty]\nCircleSize:4\nOverallDifficulty:6\n[TimingPoints]\n0,500,4,1,0,100,1,0\n[HitObjects]\n64,192,1000,1,0\n192,192,1200,1,0\n320,192,1400,1,0\n448,192,1600,1,0\n"
        );
        let samples = [1, 4]
            .into_iter()
            .map(|passed| Sample {
                passed,
                combo: passed,
                grades: [0, 0, 0, passed, 0, 0],
                ticks: 0,
                ends: 0,
                small_ticks: 0,
                judged_slider_parts: None,
            })
            .collect();
        (
            map,
            Progress {
                settings: DifficultySettings {
                    mode,
                    mods: 0,
                    rate: 1.0,
                    lazer,
                    classic_slider: false,
                },
                samples,
            },
        )
    }

    #[test]
    fn bound_catch_expansion_before_starting_either_calculation() {
        let (chart, input) = fixture(2, false);
        for shower in [
            "64,192,16777216,8,0,16777217",
            "64,192,16777216,128,0,16777217:0:0:0:0:",
            "64,192,2000,8,0,3202000\n64,192,2100,8,0,3202100",
        ] {
            let map = format!("{chart}{shower}\n");
            assert!(matches!(
                prepare(map.as_bytes(), &input.settings, &|| false),
                Err(Error::Limit)
            ));
        }
    }

    #[test]
    fn final_checkpoint_matches_full_calculation_in_every_native_mode() {
        for mode in 0..=3 {
            for lazer in [false, true] {
                let (map, input) = fixture(mode, lazer);
                let timeline = live_performance(map.as_bytes(), &input, || false)
                    .expect("valid synthetic play");
                let map = Beatmap::from_bytes(map.as_bytes()).expect("valid synthetic map");
                let expected = map
                    .performance()
                    .lazer(lazer)
                    .n300(4)
                    .combo(4)
                    .calculate()
                    .pp();
                assert_eq!(timeline.len(), 2);
                assert!(
                    (timeline[1] - expected).abs() < 1e-6,
                    "{mode}: {timeline:?} {expected}"
                );
            }
        }
    }

    #[test]
    fn a_lazer_mania_release_grades_the_same_difficulty_object() {
        let (chart, mut input) = fixture(3, true);
        let chart = chart.replace("448,192,1600,1,0", "448,192,1600,128,0,2000:0:0:0:0:");
        input.samples[1].grades[3] += 1;
        let values = live_performance(chart.as_bytes(), &input, || false)
            .expect("four notes and one nested release");
        let expected = Beatmap::from_bytes(chart.as_bytes())
            .expect("valid native mania hold")
            .performance()
            .lazer(true)
            .n300(5)
            .calculate()
            .pp();
        assert!((values[1] - expected).abs() < 1e-6);
        input.samples[1].grades[3] = 9;
        assert_eq!(
            live_performance(chart.as_bytes(), &input, || false),
            Err(Error::Invalid)
        );
    }

    #[test]
    fn catch_tiny_droplets_do_not_advance_objects() {
        for lazer in [true, false] {
            let (chart, mut input) = fixture(2, lazer);
            let chart = chart.replace("448,192,1600,1,0", "448,192,1600,2,0,L|308:192,1,140");
            let map = Beatmap::from_bytes(chart.as_bytes()).expect("catch slider");
            let DifficultyAttributes::Catch(attrs) = Difficulty::new().lazer(lazer).calculate(&map)
            else {
                panic!("catch")
            };
            assert!(attrs.n_tiny_droplets >= 2);
            input.samples.push(Sample {
                passed: 4,
                combo: 4,
                grades: [0, 1, 0, 4, 1, 0],
                ticks: 0,
                ends: 0,
                small_ticks: 0,
                judged_slider_parts: None,
            });
            let combo = attrs.n_fruits + attrs.n_droplets;
            input.samples.push(Sample {
                passed: combo,
                combo,
                grades: [
                    0,
                    attrs.n_tiny_droplets - 1,
                    attrs.n_droplets,
                    attrs.n_fruits,
                    1,
                    0,
                ],
                ticks: 0,
                ends: 0,
                small_ticks: 0,
                judged_slider_parts: None,
            });
            let pp = live_performance(chart.as_bytes(), &input, || false)
                .expect("fruit, tiny droplets and next fruit");
            let expected = map
                .performance()
                .lazer(lazer)
                .state(input.samples[3].state())
                .calculate()
                .pp();
            assert!(pp[2] < pp[1]);
            assert!((pp[3] - expected).abs() < 1e-6);
        }
    }

    #[test]
    fn lazer_slider_ends_reuse_the_head_difficulty() {
        for classic in [true, false] {
            let (chart, mut input) = fixture(0, true);
            let chart = chart.replace("448,192,1600,1,0", "448,192,1600,2,0,L|308:192,1,140");
            let map = Beatmap::from_bytes(chart.as_bytes()).expect("slider");
            input.settings.classic_slider = classic;
            let mut mods = rosu_mods::GameModsIntermode::from_bits(0);
            if classic {
                mods.insert(rosu_mods::GameModIntermode::Classic);
            }
            input.samples.push(Sample {
                passed: 4,
                combo: 5,
                grades: [0, 0, 0, 4, 0, 0],
                ticks: u32::from(classic),
                ends: u32::from(!classic),
                small_ticks: u32::from(classic),
                judged_slider_parts: None,
            });
            let pp = live_performance(chart.as_bytes(), &input, || false).expect("slider end");
            let expected = map
                .performance()
                .lazer(true)
                .mods(mods)
                .state(input.samples[2].state())
                .calculate()
                .pp();
            assert!((pp[2] - expected).abs() < 1e-6);
            assert!(pp[2] > pp[1]);
            if !classic {
                // Treating an unplayed end as a miss would drop PP at the head.
                input.samples[1].judged_slider_parts = Some([0, 0]);
                input.samples[2].judged_slider_parts = Some([0, 1]);
                let live =
                    live_performance(chart.as_bytes(), &input, || false).expect("pending end");
                assert!(live[1] > pp[1]);
                assert!((live[2] - expected).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn pending_lazer_mania_tails_do_not_grant_perfect_hits() {
        let (chart, mut input) = fixture(3, true);
        let chart = chart.replace("320,192,1400,1,0", "320,192,1400,128,0,2000:0:0:0:0:");
        let map = Beatmap::from_bytes(chart.as_bytes()).expect("hold before tap");
        input.samples[1].grades = [0, 0, 1, 0, 0, 3];
        input.samples.push(Sample {
            passed: 4,
            combo: 5,
            grades: [0, 0, 1, 0, 0, 4],
            ticks: 0,
            ends: 0,
            small_ticks: 0,
            judged_slider_parts: None,
        });
        let pp = live_performance(chart.as_bytes(), &input, || false).expect("pending hold");
        let mut attrs = Difficulty::new().lazer(true).calculate(&map);
        let DifficultyAttributes::Mania(a) = &mut attrs else {
            panic!("mania")
        };
        a.n_hold_notes = 0;
        let expected = attrs
            .performance()
            .lazer(true)
            .state(input.samples[1].state())
            .calculate()
            .pp();
        assert!((pp[1] - expected).abs() < 1e-6);
        assert!(pp[2] > pp[1]);
    }

    #[test]
    fn taiko_initial_swell_does_not_hide_the_last_hit() {
        let (chart, input) = fixture(1, true);
        let chart = chart.replace("[HitObjects]", "[HitObjects]\n256,192,100,8,0,800");
        let map = Beatmap::from_bytes(chart.as_bytes()).expect("taiko swell");
        let pp = live_performance(chart.as_bytes(), &input, || false).expect("taiko play");
        let expected = map
            .performance()
            .lazer(true)
            .state(input.samples[1].state())
            .calculate()
            .pp();
        assert!((pp[1] - expected).abs() < 1e-6, "{} vs {expected}", pp[1]);
    }

    #[test]
    fn a_short_mania_hold_can_finish_before_an_earlier_tap_is_judged() {
        let (chart, mut input) = fixture(3, true);
        let chart = chart.replace("192,192,1200,1,0", "192,192,1001,128,0,1031:0:0:0:0:");
        input.samples[0].grades[3] += 1;
        input.samples[1].grades[3] += 1;
        let pp = live_performance(chart.as_bytes(), &input, || false)
            .expect("a hold in another lane was judged first");
        assert_eq!(pp.len(), 2);
    }

    #[test]
    fn rejects_fabricated_tails_and_oversized_checkpoint_arrays() {
        let (chart, mut input) = fixture(3, true);
        input.samples[1].grades[3] = 5;
        assert_eq!(
            live_performance(chart.as_bytes(), &input, || false),
            Err(Error::Invalid)
        );
        let sample = serde_json::json!({"passed":1,"combo":1,"grades":[0,0,0,1,0,0],"ticks":0,"ends":0,"smallTicks":0});
        let input = serde_json::json!({"mode":0,"lazer":true,"mods":0,"rate":1,"samples":vec![sample;MAX_SAMPLES+1]});
        let error = serde_json::from_value::<Progress>(input).expect_err("bounded wire input");
        assert!(error.to_string().contains("4096"));
    }

    #[test]
    fn rejects_spoofed_progress_excess_work_and_cancelled_jobs() {
        let (map, mut input) = fixture(0, false);
        let bytes = map.as_bytes();
        assert_eq!(
            live_performance(bytes, &input, || true),
            Err(Error::Cancelled)
        );
        input.samples[1].grades[3] = u32::MAX;
        assert_eq!(
            live_performance(bytes, &input, || false),
            Err(Error::Invalid)
        );
        input.samples.clear();
        assert_eq!(live_performance(bytes, &input, || false), Err(Error::Limit));
    }
}
