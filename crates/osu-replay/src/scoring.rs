//! Deterministic estimates from chronological judgements. No recorded totals are inputs.
//! See osu! wiki ScoreV1 and ppy/osu Rulesets/Scoring/ScoreProcessor and mode overrides.
use crate::Error;
use serde::Deserialize;

/// One play's scoring context and compact [grade, kind, combo change, bonus] events.
/// Kinds: regular, slider tick, slider end, droplet, tiny, banana, strong, kiai, strong kiai, combo only.
/// Stable spinner ticks (15) and bonuses (16) leave combo and accuracy unchanged.
/// Kind 14 includes the Classic slider tail tick and overall grade in one event.
/// Stable kinds 17 and 18 denote kiai rolls and strong kiai rolls.
/// Taiko kinds 10–13 supply hit counts for rolls, strong rolls, swells and kiai swells.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScoreInput {
    mode: u8,
    lazer: bool,
    #[serde(default)]
    version: u32,
    #[serde(default)]
    rate: Option<f64>,
    #[serde(default)]
    classic: u8,
    #[serde(default)]
    key_penalty: bool,
    #[serde(default)]
    easy_retries: Option<u8>,
    mods: u32,
    difficulty: u8,
    notes: u32,
    /// Whole-chart accuracy denominator for incomplete taiko and mania plays.
    #[serde(default)]
    judgements: Option<u32>,
    #[serde(default)]
    maximum: Option<Vec<u8>>,
    events: Vec<(u8, u8, i8, u32)>,
}

fn multiplier(input: &ScoreInput) -> f64 {
    let ScoreInput {
        mode,
        lazer,
        version,
        mods,
        classic,
        key_penalty,
        rate,
        ..
    } = *input;
    let modern = lazer && mode == 0 && version >= 30_000_017;
    let catch = mode == 2;
    let mut factor = 1.;
    if lazer {
        if classic != 0 && (modern || version < 30_000_017) {
            factor *= if modern && classic == 2 { 0.985 } else { 0.96 };
        }
        if mode == 3 && key_penalty && mods & (0x001f_8000 | 0x1d00_0000) != 0 {
            factor *= 0.9;
        }
        if mods & 128 != 0 {
            factor *= 0.1;
        }
    }
    if mods & 1 != 0 && mods & (1 << 29) == 0 {
        factor *= 0.5;
    }
    if mods & 2 != 0 {
        // OsuScoreMultiplierCalculatorV2 charges only for lives above the default two.
        factor *= if modern {
            let extra = input.easy_retries.unwrap_or(2).saturating_sub(2);
            (0.8 - 0.1 * f64::from(extra)).max(0.4)
        } else {
            0.5
        };
    }
    if mods & 256 != 0 {
        let speed = rate.unwrap_or(0.75);
        factor *= if modern {
            (speed * 20.).trunc() / 20. * 1.4 - 0.5
        } else if lazer {
            0.6 + ((speed * 10.).trunc() / 10. - 1.)
        } else if mode == 3 {
            0.5
        } else {
            0.3
        };
    }
    if mode == 3 {
        return factor;
    }
    if mods & 4096 != 0 {
        factor *= if modern { 0.95 } else { 0.9 };
    }
    if mods & 8 != 0 {
        factor *= if modern { 1.04 } else { 1.06 };
    }
    if mods & 16 != 0 {
        factor *= if modern {
            1.09
        } else if catch {
            1.12
        } else {
            1.06
        };
    }
    if mods & (64 | 512) != 0 {
        let speed = (rate.unwrap_or(1.5) * 10.).trunc() / 10.;
        factor *= if modern {
            1. + (speed - 1.) * 0.46 - if matches!(speed, 1.0 | 1.5) { 0. } else { 0.01 }
        } else if lazer {
            1. + (speed - 1.) / 5.
        } else if catch {
            1.06
        } else {
            1.12
        };
    }
    if mods & 1024 != 0 {
        factor *= if modern { 1.2 } else { 1.12 };
    }
    factor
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
    } else if matches!(kind, 0 | 14) {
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
        ..
    } = *input;
    if mode > 3
        || input.rate.is_some_and(|r| !(0.05..=20.).contains(&r))
        || input.easy_retries.is_some_and(|n| n > 10)
        || difficulty > 10
        || notes == 0
        || input.judgements.is_some_and(|n| n > 250_000)
        || events.is_empty()
        || events.len() > 250_000
        || (mods & (1 << 29) != 0 && (mode != 3 || lazer))
    {
        return Err(Error::Invalid);
    }
    let mut max_combo = 0;
    let mut max_weight = 0.;
    let mut tiny: f64 = 0.;
    let mut fruit = 0.;
    let mut count: f64 = 0.;
    for &(g, k, c, b) in events {
        if g > 5
            || k > 18
            || (k >= 17 && (mode != 1 || lazer || c != 0))
            || ((15..=16).contains(&k) && (mode != 0 || lazer || g != 3 || c != 0 || b != 0))
            || (k == 14 && (!lazer || mode != 0 || b > 1))
            || ((10..=13).contains(&k) && (mode != 1 || c != 0))
            || !(-1..=1).contains(&c)
            || b > 10_000_000
        {
            return Err(Error::Invalid);
        }
    }
    let maximum = input.maximum.as_deref();
    if maximum.is_some_and(|kinds| !lazer || !matches!(mode, 0 | 2) || kinds.len() > 250_000) {
        return Err(Error::Invalid);
    }
    for index in 0..maximum.map_or(events.len(), <[u8]>::len) {
        let k = if let Some(kinds) = maximum {
            let kind = kinds[index];
            if !matches!((mode, kind), (0, 0..=2 | 14) | (2, 0 | 3 | 4)) {
                return Err(Error::Invalid);
            }
            kind
        } else {
            events[index].1
        };
        if matches!(k, 5 | 9..=13 | 15..=18) {
            continue;
        }
        if k == 14 {
            max_weight += 10. * weight(mode, max_combo);
            count += 1.;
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
    // Unplayed objects contribute to the maximum, never to live counts.
    if (lazer && matches!(mode, 1 | 3)) || (mode == 3 && mods & (1 << 29) != 0) {
        for index in max_combo..input.judgements.unwrap_or(max_combo) {
            max_weight += 300. * weight(mode, index + 1);
            count += 1.;
        }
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
    let factor = multiplier(input);
    let mania_v2 = mode == 3 && mods & (1 << 29) != 0;
    for &(grade, kind, change, raw_bonus) in events {
        let g = usize::from(grade);
        let prev = combo;
        match change {
            1 => combo += 1,
            -1 => combo = 0,
            _ => {}
        }
        let (value, max) = base(mode, kind, grade);
        if kind == 9 && mode == 3 && !lazer && prev != 0 && prev.is_multiple_of(384) {
            bonus = 100.;
        }
        if kind != 9 {
            if lazer || mania_v2 {
                extra += match kind {
                    14 => {
                        // Classic tail ticks affect accuracy and score at the previous combo.
                        weighted += 10. * weight(mode, prev);
                        possible += 10.;
                        earned += 10. * f64::from(raw_bonus);
                        completed += 1.;
                        0.
                    }
                    10 => f64::from(raw_bonus) * 10.,
                    // A strong tick adds a LargeBonus at 3x to the ordinary
                    // SmallBonus, unlike a strong circle's 7x LargeBonus.
                    11 => f64::from(raw_bonus) * (10. + 3. * 50.),
                    12 | 13 => {
                        if grade > 0 {
                            50.
                        } else {
                            0.
                        }
                    }
                    _ => f64::from(raw_bonus),
                };
                if kind == 5 {
                    if grade > 0 {
                        extra += 200.
                    }
                } else if kind == 4 {
                    if grade > 0 {
                        collected += 1.
                    }
                } else if kind < 10 || kind == 14 {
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
                    3 if mania_v2 => {
                        let accuracy = acc as f32;
                        200_000. * portion
                            + 800_000.
                                * f64::from(accuracy).powf(f64::from(2. + 2. * accuracy))
                                * progress
                    }
                    _ => 150_000. * portion + 850_000. * acc.powf(2. + 2. * acc) * progress,
                };
                // Lazer stores the unmodded total as an integer first.
                running = if lazer {
                    (score + extra).round_ties_even()
                } else {
                    score
                } * factor;
            } else if mode == 3 {
                bonus = (bonus + [-100., -44., -24., 1., -8., 2.][g]).clamp(0., 100.);
                // ScoreV1 restores the bonus on the judgement following
                // every 384 combo, including held combo increments.
                if prev != 0 && prev.is_multiple_of(384) {
                    bonus = 100.;
                }
                earned += [0., 50., 100., 300., 200., 320.][g]
                    + [0., 4., 8., 32., 16., 32.][g] * bonus.sqrt();
                running = earned * 500_000. * factor / (320. * f64::from(notes));
            } else if mode == 1 {
                let step = f64::from((prev / 10).min(10));
                let unit =
                    ((value / 35.).floor() * 2. * (f64::from(difficulty) + 1.) * factor).floor();
                let large = if matches!(kind, 6 | 8) { 2. } else { 1. };
                let kiai = if matches!(kind, 7 | 8 | 13) { 1.2 } else { 1. };
                let hit = ((value + step * unit) * kiai).floor() * large;
                running += match kind {
                    // TaikoLegacyScoreSimulator applies kiai first, then
                    // the strong tick's 20% bonus, followed by doubling.
                    10 => f64::from(raw_bonus) * 300.,
                    11 => f64::from(raw_bonus) * 720.,
                    17 => f64::from(raw_bonus) * 360.,
                    18 => f64::from(raw_bonus) * 864.,
                    12 | 13 => f64::from(raw_bonus) * 300. + 2. * hit,
                    _ => hit + f64::from(raw_bonus),
                };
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
                        + (f64::from(prev.saturating_sub(1))
                            * (points / 25. * (f64::from(difficulty) * factor)))
                            .trunc()
                };
            } else if kind >= 15 {
                running += if kind == 15 { 100. } else { 1100. };
            } else if mode == 0 {
                running += f64::from(raw_bonus);
                if kind != 1 {
                    let chain = if kind == 2 { combo } else { prev };
                    let base = [0., 50., 100., 300., 0., 0.][g];
                    running += base
                        + (f64::from(chain.saturating_sub(1))
                            * (base / 25. * (f64::from(difficulty) * factor)))
                            .trunc();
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
    fn fixture(mode: u8, lazer: bool, events: Vec<(u8, u8, i8, u32)>) -> ScoreInput {
        ScoreInput {
            mode,
            lazer,
            version: 30_000_016,
            rate: None,
            classic: 0,
            key_penalty: false,
            easy_retries: None,
            mods: 0,
            difficulty: 4,
            notes: 2,
            judgements: None,
            maximum: None,
            events,
        }
    }

    #[test]
    fn held_combo_restores_mania_bonus_without_an_extra_grade() -> Result<(), Error> {
        let mut play = fixture(3, false, vec![(1, 0, 1, 0)]);
        play.events.extend([(3, 9, 1, 0); 384]);
        play.events.push((5, 0, 1, 0));
        let curve = score_curve(&play)?;
        assert_eq!(curve[0], 62448);
        assert_eq!(curve[384], curve[0]);
        assert_eq!(curve[385], 562448);
        Ok(())
    }

    #[test]
    fn mania_v2_uses_both_ends_and_keeps_the_full_chart_denominator() -> Result<(), Error> {
        let mut play = fixture(3, false, vec![(5, 0, 1, 0)]);
        play.mods = (1 << 29) | 1;
        play.judgements = Some(2);
        assert_eq!(score_curve(&play)?, [500000]);
        play.events.push((5, 0, 1, 0));
        assert_eq!(score_curve(&play)?, [500000, 1000000]);
        play.lazer = true;
        assert!(score_curve(&play).is_err());
        play.mods = 0;
        play.judgements = Some(250001);
        assert!(score_curve(&play).is_err());
        Ok(())
    }

    #[test]
    fn taiko_bonus_sections_leave_accuracy_and_combo_unchanged() -> Result<(), Error> {
        let mut play = fixture(
            1,
            true,
            vec![
                (3, 0, 1, 0),
                (3, 11, 0, 3),
                (0, 12, 0, 1),
                (3, 12, 0, 4),
                (3, 0, 1, 0),
            ],
        );
        assert_eq!(
            score_curve(&play)?,
            [500000, 500480, 500480, 500530, 1000530]
        );
        play.lazer = false;
        assert_eq!(score_curve(&play)?, [300, 2460, 2760, 4560, 4860]);
        play.events.extend([(3, 17, 0, 1), (3, 18, 0, 1)]);
        assert_eq!(score_curve(&play)?.last(), Some(&6084));
        play.events[1].2 = 1;
        assert!(score_curve(&play).is_err());
        Ok(())
    }

    #[test]
    fn taiko_truncates_the_modded_unit_before_applying_combo() -> Result<(), Error> {
        let mut play = fixture(1, false, vec![(3, 0, 1, 0); 21]);
        play.mods = 8;
        play.events.push((2, 0, 1, 0));
        let curve = score_curve(&play)?;
        assert_eq!(curve[10] - curve[9], 384);
        assert_eq!(curve[20] - curve[19], 468);
        assert_eq!(curve[21] - curve[20], 234);
        Ok(())
    }

    #[test]
    fn stable_fruit_and_circle_bonuses_truncate_and_use_ruleset_mods() -> Result<(), Error> {
        let mut play = fixture(0, false, vec![(3, 0, 1, 0); 3]);
        play.mods = 16;
        assert_eq!(score_curve(&play)?, [300, 600, 950]);
        play.mode = 2;
        assert_eq!(score_curve(&play)?, [300, 600, 953]);
        play.mods = 64;
        assert_eq!(score_curve(&play)?, [300, 600, 950]);
        Ok(())
    }

    #[test]
    fn lazer_rounds_before_mods_and_versions_standard_speed() -> Result<(), Error> {
        let mut play = fixture(0, true, vec![(3, 0, 1, 0); 2]);
        play.mods = 64;
        assert_eq!(score_curve(&play)?, [502818, 1100000]);
        play.version = 30_000_017;
        assert_eq!(score_curve(&play)?, [562242, 1230000]);
        play.mode = 3;
        play.events = vec![(5, 0, 1, 0); 2];
        play.mods = 1 << 15;
        play.key_penalty = true;
        assert_eq!(score_curve(&play)?, [450000, 900000]);
        Ok(())
    }

    #[test]
    fn standard_easy_lives_and_rate_mods_use_the_recorded_rule_version() -> Result<(), Error> {
        let mut play = fixture(0, true, vec![(3, 0, 1, 0)]);
        play.mods = 2;
        play.easy_retries = Some(4);
        assert_eq!(score_curve(&play)?, [500_000]);
        play.version = 30_000_017;
        for (retries, expected) in [(0, 800_000), (2, 800_000), (4, 600_000), (10, 400_000)] {
            play.easy_retries = Some(retries);
            assert_eq!(score_curve(&play)?, [expected]);
        }
        play.easy_retries = None;
        for (mods, rate, expected) in [
            (16, 1., 1_090_000),
            (64, 1.5, 1_230_000),
            (256, 0.75, 550_000),
            (256, 0.9, 760_000),
        ] {
            play.mods = mods;
            play.rate = Some(rate);
            assert_eq!(score_curve(&play)?, [expected]);
        }
        Ok(())
    }

    #[test]
    fn spinner_points_do_not_build_combo() -> Result<(), Error> {
        let mut play = fixture(
            0,
            false,
            vec![(3, 0, 1, 0), (3, 15, 0, 0), (3, 16, 0, 0), (3, 0, 1, 0)],
        );
        assert_eq!(score_curve(&play)?, [300, 400, 1500, 1800]);
        play.events[1].0 = 0;
        assert!(score_curve(&play).is_err());
        play.events[1].0 = 3;
        play.lazer = true;
        assert!(score_curve(&play).is_err());
        Ok(())
    }

    #[test]
    fn perfect_mania_and_recovery() -> Result<(), Error> {
        let mut play = fixture(3, false, vec![(5, 0, 1, 0); 2]);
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
    #[test]
    fn partial_lazer_plays_use_whole_map_maxima() -> Result<(), Error> {
        let mut play = fixture(0, true, vec![(3, 0, 1, 0)]);
        play.maximum = Some(vec![0, 0]);
        assert_eq!(score_curve(&play)?, [457107]);
        play.mode = 2;
        assert_eq!(score_curve(&play)?, [500000]);
        play.maximum = Some(vec![0, 14]);
        assert!(score_curve(&play).is_err());
        Ok(())
    }

    #[test]
    fn classic_tail_is_an_accuracy_tick_before_the_slider_grade() -> Result<(), Error> {
        let mut play = fixture(0, true, vec![(3, 1, 1, 0), (3, 14, 1, 1)]);
        play.maximum = Some(vec![1, 14]);
        assert_eq!(score_curve(&play)?[1], 1000000);
        play.events[1] = (2, 14, 1, 0);
        assert_eq!(score_curve(&play)?[1], 195262);
        Ok(())
    }
}
