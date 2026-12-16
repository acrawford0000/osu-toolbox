//! Ruleset-specific checks. Behaviour and thresholds follow Naxesss and contributors'
//! Mapset Verifier 2.2 (73662af6, GPL-3.0), independently expressed over the shared
//! verifier model. Keep cross-difficulty comparisons within the same ruleset.

use crate::timing::drain;
use crate::{Asset, Level, Map, Object, Output, Point};
pub(crate) use advanced::{Rating, rating};
use std::collections::BTreeMap;

mod advanced;
mod catch;
mod geometry;
mod mania;
mod settings;
mod skin;
mod standard;
mod taiko;

#[cfg(test)]
mod tests;

#[cfg(test)]
fn run(maps: &[Map], files: &[Asset], out: &mut Output, cancelled: &dyn Fn() -> bool) {
    let ratings = advanced::ratings(maps, files, out, cancelled);
    run_with_ratings(maps, files, out, cancelled, &ratings);
}

pub(crate) fn run_with_ratings(
    maps: &[Map],
    files: &[Asset],
    out: &mut Output,
    cancelled: &dyn Fn() -> bool,
    ratings: &BTreeMap<usize, Rating>,
) {
    out.stars
        .extend(ratings.iter().map(|(&index, rating)| (index, rating.stars)));
    for mode in 0..=3 {
        if cancelled() || out.truncated {
            return;
        }
        let spread: Vec<_> = maps.iter().filter(|m| m.mode == mode).collect();
        if spread.is_empty() {
            continue;
        }
        for map in &spread {
            settings::run(map, out);
        }
        skin::run(mode, &spread, maps.iter().any(|m| m.mode == 0), files, out);
        match mode {
            0 => standard::run(&spread, out, cancelled),
            1 => taiko::run(&spread, files, out, cancelled),
            2 => catch::run(&spread, out, cancelled),
            3 => mania::run(&spread, files, out, cancelled),
            _ => {}
        }
    }
    advanced::run(maps, ratings, out, cancelled);
}

fn hundredth(value: f64) -> f64 {
    (value * 100.0).round_ties_even() / 100.0
}

fn point_at(m: &Map, time: f64) -> Option<&Point> {
    let i = m.timing.partition_point(|p| p.time <= time);
    m.timing.get(i.saturating_sub(1))
}

fn mark(m: &Map, out: &mut Output, checks: &[&'static str]) {
    for &check in checks {
        out.ran(check, Some(m.index));
    }
}

fn missing_tier(m: &Map, out: &mut Output, checks: &[&'static str]) {
    for &check in checks {
        out.skip(
            check,
            Some(m.index),
            "Select a difficulty tier to run this check.",
        );
    }
}
