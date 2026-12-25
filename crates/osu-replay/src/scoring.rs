//! Deterministic estimates from chronological judgements. No recorded totals are inputs.
//! See osu! wiki ScoreV1 and ppy/osu Rulesets/Scoring/ScoreProcessor and mode overrides.
use crate::Error;
use serde::Deserialize;

/// One play's scoring context and compact [grade, kind, combo change, bonus] events.
/// Kinds: regular, slider tick, slider end, droplet, tiny, banana, strong, kiai, strong kiai, reset.
#[derive(Deserialize)]
pub struct ScoreInput {
    mode: u8,
    lazer: bool,
    mods: u32,
    difficulty: u8,
    notes: u32,
    events: Vec<(u8, u8, i8, u32)>,
}

fn weight(mode: u8, combo: u32) -> f64 {
    if mode == 0 {
        return f64::from(combo).sqrt();
    }
    f64::from(combo.clamp(2, if mode == 2 { 200 } else { 400 })).log2() / 2.0
}

fn base(mode: u8, kind: u8, grade: u8) -> (f64, f64) {
    let normal = [0., 50., 100., 300., 200., 300.][usize::from(grade)];
    let value = match (mode, kind) {
        (0, 1) => 30.,
        (0, 2) => 150.,
        (2, 3) => 100.,
        (2, 4 | 5) => 0.,
        _ => 300.,
    };
    let points = if grade == 0 {
        0.
    } else if mode == 1 && grade == 2 {
        150.
    } else if kind == 0 {
        normal
    } else {
        value
    };
    (points, value)
}

/// Calculate the running score without reference to a replay's recorded score.
/// # Errors
/// Invalid event fields, unsupported rulesets and oversized timelines are rejected.
pub fn score_curve(input: &ScoreInput) -> Result<Vec<u32>, Error> {
    let ScoreInput {
        mode,
        lazer,
        mods,
        difficulty,
        notes,
        ref events,
    } = *input;
    if mode > 3
        || difficulty > 10
        || notes == 0
        || events.is_empty()
        || events.len() > 250_000
        || mods & (1 << 29) != 0
    {
        return Err(Error::Invalid);
    }
    let mut max_combo = 0;
    let mut max_weight = 0.;
    let mut tiny: f64 = 0.;
    let mut fruit = 0.;
    let mut count: f64 = 0.;
    for &(g, k, c, b) in events {
        if g > 5 || k > 9 || !(-1..=1).contains(&c) || b > 10_000_000 {
            return Err(Error::Invalid);
        }
        if k == 9 || k == 5 {
            continue;
        }
        if k == 4 {
            tiny += 1.;
            continue;
        }
        if k == 0 {
            fruit += 1.
        }
        max_combo += 1;
        count += 1.;
        max_weight += base(mode, k, 3).1 * weight(mode, max_combo);
    }
    let mut running: f64 = 0.;
    let mut bonus: f64 = 100.;
    let mut combo: u32 = 0;
    let mut earned = 0.;
    let mut possible = 0.;
    let mut weighted = 0.;
    let mut completed = 0.;
    let mut extra = 0.;
    let mut collected = 0.;
    let mut curve = Vec::with_capacity(events.len());
    let mut factor = 1.;
    for (flag, scale) in [
        (1, 0.5),
        (2, 0.5),
        (256, if !lazer && mode == 0 { 0.3 } else { 0.5 }),
    ] {
        if mods & flag != 0 {
            factor *= scale
        }
    }
    if mode != 3 {
        if mods & 4096 != 0 {
            factor *= 0.9
        }
        if mods & 8 != 0 {
            factor *= 1.06
        }
        if mods & 16 != 0 {
            factor *= 1.06
        }
        if mods & (64 | 512) != 0 {
            factor *= if lazer { 1.1 } else { 1.12 }
        }
        if mods & 1024 != 0 {
            factor *= 1.12
        }
    }
    for &(grade, kind, change, raw_bonus) in events {
        let g = usize::from(grade);
        let prev = combo;
        match change {
            1 => combo += 1,
            -1 => combo = 0,
            _ => {}
        }
        let (value, max) = base(mode, kind, grade);
        if kind != 9 {
            if lazer {
                extra += f64::from(raw_bonus);
                if kind == 5 {
                    if grade > 0 {
                        extra += 200.
                    }
                } else if kind == 4 {
                    if grade > 0 {
                        collected += 1.
                    }
                } else {
                    completed += 1.;
                    earned += value + if mode == 3 && grade == 5 { 5. } else { 0. };
                    possible += if mode == 3 { 305. } else { max };
                    weighted +=
                        weight(mode, combo) * if mode == 0 && grade > 0 { max } else { value };
                }
                let acc = earned / possible.max(1.0_f64);
                let progress = completed / count.max(1.0_f64);
                let portion = weighted / max_weight.max(1.0);
                let score = match mode {
                    0 => 500_000. * (acc * portion + acc.powi(5) * progress),
                    1 => 250_000. * portion + 750_000. * acc.powf(3.6) * progress,
                    2 => {
                        let scale = 400_000. / (tiny + fruit).max(1.0_f64);
                        (1_000_000. - scale * tiny) * portion + scale * collected
                    }
                    _ => 150_000. * portion + 850_000. * acc.powf(2. + 2. * acc) * progress,
                };
                running = (score + extra) * factor;
            } else if mode == 3 {
                bonus = (bonus + [-100., -44., -24., 1., -8., 2.][g]).clamp(0., 100.);
                earned += [0., 50., 100., 300., 200., 320.][g]
                    + [0., 4., 8., 32., 16., 32.][g] * bonus.sqrt();
                running = earned * 500_000. * factor / (320. * f64::from(notes));
            } else if mode == 1 {
                let step = f64::from((prev / 10).min(10));
                let unit = (16. * f64::from(difficulty.clamp(2, 6)) * factor).floor();
                let large = if matches!(kind, 6 | 8) { 2. } else { 1. };
                let kiai = if matches!(kind, 7 | 8) { 1.2 } else { 1. };
                running += ((300. + step * unit) * value / 300. * large * kiai).floor()
                    + f64::from(raw_bonus);
            } else if mode == 2 && grade > 0 {
                let points = match kind {
                    4 => 10.,
                    5 => 1100.,
                    _ => max,
                };
                running += if kind >= 3 {
                    points
                } else {
                    points
                        + (points
                            * f64::from(prev.saturating_sub(1))
                            * f64::from(difficulty)
                            * factor
                            / 25.)
                            .round()
                };
            } else if mode == 0 {
                running += f64::from(raw_bonus);
                if kind != 1 {
                    let chain = if kind == 2 { combo } else { prev };
                    let base = [0., 50., 100., 300., 0., 0.][g];
                    running += (base
                        * (1.
                            + f64::from(chain.saturating_sub(1)) * f64::from(difficulty) * factor
                                / 25.))
                        .round();
                }
            }
        }
        curve.push(running.round_ties_even() as u32);
    }
    Ok(curve)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn perfect_mania_and_recovery() -> Result<(), Error> {
        let mut play = ScoreInput {
            mode: 3,
            lazer: false,
            mods: 0,
            difficulty: 4,
            notes: 2,
            events: vec![(5, 0, 1, 0); 2],
        };
        assert_eq!(score_curve(&play)?, [500_000, 1_000_000]);
        play.lazer = true;
        assert_eq!(score_curve(&play)?, [500_000, 1_000_000]);
        play.lazer = false;
        play.events[0] = (0, 0, -1, 0);
        assert_eq!(score_curve(&play)?, [0, 285_355]);
        play.events[0].0 = 6;
        assert!(score_curve(&play).is_err());
        Ok(())
    }
}
