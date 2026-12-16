use super::{Level, Map, Output, drain, hundredth};

// Rows are tiers from Easy through Expert. Columns are AR, OD, HP and CS.
// Infinity denotes an open limit, including when a raw value lies outside 0..10.
const MIN: f64 = f64::NEG_INFINITY;
const MAX: f64 = f64::INFINITY;
const STANDARD: [[(f64, f64); 4]; 5] = [
    [(MIN, 5.), (1., 3.), (1., 3.), (MIN, 4.)],
    [(4., 6.), (3., 5.), (3., 5.), (MIN, 5.)],
    [(6., 8.), (5., 7.), (4., 6.), (MIN, 6.)],
    [(7., 9.3), (7., 9.), (5., 8.), (MIN, 7.)],
    [(8., MAX), (8., MAX), (5., MAX), (MIN, 7.)],
];
const CATCH: [[(f64, f64); 4]; 5] = [
    [(MIN, 6.), (MIN, 6.), (2., 3.), (MIN, 2.5)],
    [(MIN, 7.), (MIN, 7.), (3., 4.), (MIN, 3.)],
    [(MIN, 8.), (MIN, 8.), (4., 5.), (MIN, 3.5)],
    [(MIN, 9.), (MIN, 9.), (5., 6.), (MIN, 4.)],
    [(9., MAX), (9., MAX), (5., MAX), (4., MAX)],
];

pub(super) fn run(m: &Map, out: &mut Output) {
    let Some(tier) = m.tier.checked_sub(1).map(usize::from) else {
        let check = match m.mode {
            0 => "CheckDiffSettingsStandard",
            1 => "CheckDiffSettingsTaiko",
            2 => "CheckDiffSettingsCatch",
            3 => "CheckDiffSettingsLowerDifficulties",
            _ => return,
        };
        super::missing_tier(m, out, &[check]);
        return;
    };
    let id = Some(m.index);
    match m.mode {
        0 | 2 if tier < STANDARD.len() => {
            let (check, ranges) = if m.mode == 0 {
                ("CheckDiffSettingsStandard", STANDARD[tier])
            } else {
                ("CheckDiffSettingsCatch", CATCH[tier])
            };
            out.ran(check, id);
            for ((setting, raw), (min, max)) in
                [("AR", m.ar), ("OD", m.od), ("HP", m.hp), ("CS", m.cs)]
                    .into_iter()
                    .zip(ranges)
            {
                let value = hundredth(raw);
                if !(min..=max).contains(&value) {
                    let target = if min == MIN {
                        format!("at most {max}")
                    } else if max == MAX {
                        format!("at least {min}")
                    } else {
                        format!("{min}–{max}")
                    };
                    out.issue(
                        check,
                        id,
                        Level::Minor,
                        None,
                        format!(
                            "{setting} is {value}. The recommended value for this tier is {target}."
                        ),
                    );
                }
            }
        }
        1 if tier < 4 => {
            let check = "CheckDiffSettingsTaiko";
            out.ran(check, id);
            let band = match drain(m) {
                t if t <= 60_000. => 0,
                t if t < 225_000. => 1,
                t if t < 285_000. => 2,
                _ => 3,
            };
            let hp = [
                [9., 8., 7., 6.],
                [8., 7., 6., 5.],
                [7., 6., 5., 4.],
                [7., 5.5, 5., 4.],
            ][tier][band];
            let od = [3., 4., 5., 5.5][tier];
            for (setting, raw, target, limit) in [("HP", m.hp, hp, 1.), ("OD", m.od, od, 0.5)] {
                let value = hundredth(raw);
                let delta = (value - target).abs();
                if delta > 0. {
                    let level = if delta > limit {
                        Level::Warning
                    } else {
                        Level::Minor
                    };
                    out.issue(
                        check,
                        id,
                        level,
                        None,
                        format!(
                            "{setting} is {value}. Consider {target} for this tier and drain time."
                        ),
                    );
                }
            }
        }
        3 if tier < 3 => {
            let check = "CheckDiffSettingsLowerDifficulties";
            out.ran(check, id);
            let limit = [7., 7.5, 8.][tier];
            for (setting, raw) in [("HP", m.hp), ("OD", m.od)] {
                let value = hundredth(raw);
                if value > limit {
                    out.issue(
                        check,
                        id,
                        Level::Warning,
                        None,
                        format!("{setting} is {value}. Keep it at or below {limit} for this tier."),
                    );
                }
            }
        }
        _ => {}
    }
}
