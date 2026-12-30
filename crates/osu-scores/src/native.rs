//! Native chart calculation shared by the 2026 score overlay, catalog and verifier.
//! A declined chart or mod combination leaves the caller's checked Gemini path available.

use crate::Hits;
use parsecore::{Beatmap, Mod, Mods};

/// An unmodified chart, decoded once for all attempts on this revision.
pub struct Chart(Beatmap);

/// Computed once per ruleset, mod configuration and scoring origin.
#[derive(Clone, Copy)]
pub struct Difficulty(parsecore::Difficulty);

/// Slider judgements in the native osu!standard score.
#[derive(Default, Clone, Copy)]
pub struct Sliders {
    /// Ticks and repeats hit.
    pub hit: u32,
    /// Ticks and repeats missed.
    pub missed: u32,
    /// Successful slider ends.
    pub tails: u32,
}

/// A completed play. Accuracy is the recorded percentage, not a value reconstructed
/// with today's slider weights. Projections recompute it from their revised hits.
pub struct Play {
    /// Head judgements. Catch already counts missed droplets in misses.
    pub hits: Hits,
    /// Highest achieved combo.
    pub combo: u32,
    /// Legacy score points for slider break estimation.
    pub raw_score: u32,
    /// Original accuracy in percent when available.
    pub accuracy: Option<f64>,
    /// Required for native lazer standard plays.
    pub sliders: Option<Sliders>,
}

/// Bound allocations and path subdivision before invoking the parser. In particular,
/// is_extreme() may itself evaluate paths with missing lengths. Leave unusually
/// complex charts to the existing checked decoder.
fn within_budget(bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes.len() > 4 << 20 || std::str::from_utf8(bytes).is_err() {
        return false;
    }
    let mut path_budget = 120_000;
    for (i, line) in bytes
        .split(|&b| matches!(b, b'\n' | b'\r'))
        .filter(|l| !l.is_empty())
        .enumerate()
    {
        if i >= 100_000 || line.len() > 16_384 || line.contains(&0) {
            return false;
        }
        if !line.contains(&b'|') {
            continue;
        }
        let separators = line.iter().filter(|&&b| b == b'|').count();
        if separators > 128 || separators > path_budget {
            return false;
        }
        path_budget -= separators;
    }
    true
}

impl Chart {
    /// Require the same mode, object count and chart timeline as the bounded reader.
    /// The legacy offset is stored separately by rosu and applied on read by ParseCore.
    #[must_use]
    pub fn decode(bytes: &[u8], reference: &lazer_pp::Beatmap) -> Option<Self> {
        if reference.is_convert
            || reference.hit_objects.is_empty()
            || reference.hit_objects.len() > 100_000
            || !within_budget(bytes)
            || reference.check_suspicion().is_err()
        {
            return None;
        }
        let map = Beatmap::from_bytes(bytes);
        // Overlapping catch spinners can generate many objects while the last end
        // time still looks reasonable. Budget cumulative time before expanding any.
        let mut remaining_ms = 50_000_000.0;
        for object in &map.objects {
            if let parsecore::Kind::Spinner(ms) | parsecore::Kind::Hold(ms) = object.kind {
                if !(0.0..=remaining_ms).contains(&ms) {
                    return None;
                }
                remaining_ms -= ms;
            }
        }
        let offset = if reference.version < 5 { 24.0 } else { 0.0 };
        if map.mode as u8 != reference.mode as u8
            || map.objects.len() != reference.hit_objects.len()
            || !map
                .objects
                .iter()
                .zip(&reference.hit_objects)
                .all(|(a, b)| (a.time - (b.start_time + offset)).abs() < 0.001)
            || map.is_extreme()
        {
            return None;
        }
        Some(Self(map))
    }

    /// Rate this chart in its own mode. Accept only default settings on the named mods.
    /// The caller handles configured mods and conversions separately.
    pub fn difficulty<'a>(
        &self,
        mode: u8,
        lazer: bool,
        acronyms: impl IntoIterator<Item = &'a str>,
    ) -> Option<Difficulty> {
        if self.0.mode as u8 != mode {
            return None;
        }
        let mut mods = Mods::none();
        for acronym in acronyms {
            match acronym {
                "NM" => continue,
                "CL" if !lazer => continue,
                "HD" | "HR" | "DT" | "NC" | "NF" | "FL" | "SO" | "HT" => {
                    mods.add(Mod::find(acronym, self.0.mode)?)
                }
                _ => return None,
            }
        }
        if !lazer {
            mods.add(Mod::Classic);
        }
        if mods.clash().is_some() {
            return None;
        }
        let d = self.0.difficulty(self.0.mode, &mods).ok()?;
        (d.stars().is_finite() && d.max_combo() > 0).then_some(Difficulty(d))
    }

    /// Same native no-mod result as the score queue, including the same eligibility checks.
    #[must_use]
    pub fn unmodified(bytes: &[u8], reference: &lazer_pp::Beatmap) -> Option<Difficulty> {
        Self::decode(bytes, reference)?.difficulty(reference.mode as u8, true, [])
    }
}

impl Difficulty {
    /// Star rating with the selected mods applied.
    #[must_use]
    pub fn stars(&self) -> f64 {
        self.0.stars()
    }
    /// Maximum attainable combo.
    #[must_use]
    pub fn max_combo(&self) -> u32 {
        self.0.max_combo()
    }
    /// PP for a perfect play with this exact configuration.
    #[must_use]
    pub fn perfect_pp(&self) -> f64 {
        self.0.pp(&self.0.perfect_score())
    }

    /// Return actual and projected full-combo PP. Reject incomplete plays and
    /// inconsistent judgements before changing any counts for the projection.
    ///
    /// # Errors
    /// Returns a displayable explanation for missing or inconsistent score data.
    pub fn performance(&self, play: &Play) -> Result<(f64, f64), &'static str> {
        use parsecore::Difficulty::*;
        let legacy = self.0.mods().has(Mod::Classic);
        let max = self.0.perfect_hits();
        let h = play.hits;
        let [great, ok, meh, perfect, good, miss] =
            [h.n300, h.n100, h.n50, h.n_geki, h.n_katu, h.misses].map(u64::from);
        let complete = match self.0 {
            Osu(_) => great + ok + meh + miss == u64::from(max.great),
            Taiko(_) => great + ok + miss == u64::from(max.great),
            Catch(_) => {
                great <= u64::from(max.great)
                    && ok <= u64::from(max.large_tick_hit)
                    && great + ok + miss == u64::from(max.great) + u64::from(max.large_tick_hit)
                    && meh + good == u64::from(max.small_tick_hit)
            }
            Mania(_) => great + ok + meh + perfect + good + miss == u64::from(max.perfect),
        };
        if !complete {
            return Err("Incomplete play or judgments do not match this map");
        }
        let mut hits = parsecore::Hits {
            great: h.n300,
            ok: h.n100,
            meh: h.n50,
            miss: h.misses,
            ..Default::default()
        };
        match self.0 {
            Osu(_) if !legacy => {
                let s = play
                    .sliders
                    .ok_or("Rescan lazer to recover complete slider statistics")?;
                // Some historical lazer scores counted ends as large ticks.
                let ticks = u64::from(s.hit) + u64::from(s.missed);
                let expected = u64::from(max.large_tick_hit);
                let old_layout = s.tails == 0 && ticks == expected + u64::from(max.slider_tail_hit);
                if s.tails > max.slider_tail_hit || (ticks != expected && !old_layout) {
                    return Err("Incomplete slider statistics or judgments do not match this map");
                }
                hits.large_tick_hit = s.hit;
                hits.large_tick_miss = s.missed;
                hits.slider_tail_hit = s.tails;
            }
            Catch(_) => {
                hits.ok = 0;
                hits.meh = 0;
                hits.large_tick_hit = h.n100;
                hits.small_tick_hit = h.n50;
                hits.small_tick_miss = h.n_katu;
            }
            Mania(_) => {
                hits.perfect = h.n_geki;
                hits.good = h.n_katu;
            }
            Taiko(_) => hits.meh = 0,
            Osu(_) => {}
        }
        let accuracy = |h: &parsecore::Hits| {
            // Only osu!standard uses Score.accuracy. Other modes evaluate the judgements directly.
            let (tick, tail) = if legacy { (0., 0.) } else { (30., 150.) };
            let earned = 300. * f64::from(h.great)
                + 100. * f64::from(h.ok)
                + 50. * f64::from(h.meh)
                + tick * f64::from(h.large_tick_hit)
                + tail * f64::from(h.slider_tail_hit);
            let possible = 300. * f64::from(max.great)
                + tick * f64::from(max.large_tick_hit)
                + tail * f64::from(max.slider_tail_hit);
            if possible > 0. { earned / possible } else { 0. }
        };
        let actual = parsecore::Score {
            hits,
            combo: play.combo,
            accuracy: play
                .accuracy
                .filter(|percent| (0.0..=100.0).contains(percent))
                .map_or_else(|| accuracy(&hits), |v| v / 100.),
            classic_points: legacy.then_some(u64::from(play.raw_score)),
        };
        match self.0 {
            Catch(_) => {
                hits.great = max.great;
                hits.large_tick_hit = max.large_tick_hit;
            }
            Mania(_) => hits.perfect += hits.miss,
            Osu(_) | Taiko(_) => hits.great += hits.miss,
        }
        hits.miss = 0;
        if matches!(self.0, Osu(_)) && !legacy {
            hits.large_tick_hit = max.large_tick_hit;
            hits.large_tick_miss = 0;
            hits.slider_tail_hit = max.slider_tail_hit;
        }
        let fc = parsecore::Score {
            hits,
            combo: self.0.max_combo(),
            accuracy: accuracy(&hits),
            classic_points: None,
        };
        let (pp, projected) = (self.0.pp(&actual), self.0.pp(&fc));
        if !pp.is_finite() || !projected.is_finite() {
            return Err("Calculation produced invalid values");
        }
        Ok((pp, projected))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_applies_before_chart_expansion() {
        assert!(!within_budget(&[0xff]));
        assert!(!within_budget(b"chart\0"));
        assert!(!within_budget(&vec![b'a'; (4 << 20) + 1]));
        assert!(!within_budget(&[b'|'; 129]));
        assert!(within_budget(&[b'|'; 128]));
        assert!(within_budget(&[b'a'; 16_384]));
        assert!(!within_budget(&[b'a'; 16_385]));
        assert!(within_budget(&b"object\r".repeat(100_000)));
        assert!(!within_budget(&b"object\r\n".repeat(100_001)));
    }

    #[test]
    fn overlapping_spinners_share_the_duration_limit() {
        let mut bytes = b"osu file format v14\n[General]\nMode:2\n[HitObjects]\n".to_vec();
        bytes.extend_from_slice(b"256,192,1000,8,0,30001000\n256,192,2000,8,0,30002000\n");
        let map = lazer_pp::Beatmap::from_bytes(&bytes).expect("valid catch chart");
        assert!(Chart::decode(&bytes, &map).is_none());
    }
}
