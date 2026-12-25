//! Offline, partial-play performance. The caller supplies estimated score states
//! in judgement order. Recorded totals must never be distributed backwards.

use crate::Error;
use rosu_map::section::general::GameMode;
use rosu_pp::{Beatmap, Difficulty, any::ScoreState};
use serde::Deserialize;

/// A bounded attempt summary sampled at increasing object counts.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    mode: u8,
    mods: u32,
    rate: f64,
    lazer: bool,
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
    if progress.samples.is_empty()
        || progress.samples.len() > 4096
        || bytes.len() > 8 << 20
        || !(0.1..=4.0).contains(&progress.rate)
    {
        return Err(Error::Limit);
    }
    if cancelled() {
        return Err(Error::Cancelled);
    }
    // Apply the same line, slider expansion and geometry limits as playback.
    let mode = crate::beatmap_with_cancel(bytes, &cancelled)?.mode;
    if mode != progress.mode {
        return Err(Error::Invalid);
    }
    let map = Beatmap::from_bytes(bytes).map_err(|_| Error::Beatmap)?;
    if map.mode as u8 != progress.mode {
        return Err(Error::Invalid);
    }
    let difficulty = Difficulty::new()
        .mods(progress.mods)
        .clock_rate(progress.rate)
        .lazer(progress.lazer);
    let mut gradual = difficulty
        .checked_gradual_performance(&map)
        .map_err(|_| Error::Limit)?;
    let mut points = Vec::with_capacity(progress.samples.len());
    let mut previous = 0;
    let modern_holds = map.mode == GameMode::Mania && progress.lazer;
    for sample in &progress.samples {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        let advance = sample
            .passed
            .checked_sub(previous)
            .filter(|n| *n > 0)
            .ok_or(Error::Invalid)?;
        if sample.passed > 250_000
            || sample.combo > 250_000
            || sample.grades.iter().any(|&count| count > 250_000)
            || sample.ticks > 250_000
            || sample.ends > 250_000
            || sample.small_ticks > 250_000
            || advance as usize > gradual.len()
        {
            return Err(Error::Invalid);
        }
        let state = sample.state();
        let hits = state.total_hits(map.mode);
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
        let pp = gradual
            .nth(state, advance as usize - 1)
            .ok_or(Error::Invalid)?
            .pp();
        if !pp.is_finite() || pp < 0.0 {
            return Err(Error::Invalid);
        }
        points.push(pp);
        previous = sample.passed;
    }
    Ok(points)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(mode: u8, lazer: bool) -> (String, Progress) {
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
            })
            .collect();
        (
            map,
            Progress {
                mode,
                mods: 0,
                rate: 1.0,
                lazer,
                samples,
            },
        )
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
