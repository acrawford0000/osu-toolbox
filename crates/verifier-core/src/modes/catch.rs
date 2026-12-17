use super::{
    Level, Map, Output,
    geometry::{self, Geometry},
    mark,
};
use rosu_map::section::general::GameMode;
use std::cmp::Ordering;

const COMBO: &str = "CheckMaxCombo";
const SPINNER: &str = "CheckHasSpinner";
const GAP: &str = "CheckSpinnerGap";
const EDGE: &str = "CheckHasEdgeDash";
const HYPER: &str = "CheckHasHyperdash";
const CONSECUTIVE: &str = "CheckConsecutiveHyperdash";
const SNAP: &str = "CheckHyperdashSnap";
const PLATTER: &str = "CheckPlatterHigherSnappedHyperdash";
const RAIN: &str = "CheckRainConsistentHyperdashSnaps";
const SLIDER: &str = "CheckRainHyperdashSlider";

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Fruit,
    Spinner,
    Head,
    Drop,
    Repeat,
    Tail,
}

struct Fruit {
    kind: Kind,
    time: f64,
    x: f64,
    origin: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum Movement {
    Walk,
    Dash,
    Hyper,
}

struct Step {
    movement: Movement,
    direction: Ordering,
    margin: f64,
    gap: f64,
}

pub(super) fn run(maps: &[&Map], out: &mut Output, cancelled: &dyn Fn() -> bool) {
    for &m in maps {
        if cancelled() || out.truncated {
            return;
        }
        let id = Some(m.index);
        out.ran(SPINNER, id);
        if !m.objects.iter().any(|o| o.kind & 8 != 0) {
            out.issue(
                SPINNER,
                id,
                Level::Minor,
                None,
                "There is no banana shower. Consider one where the music allows.",
            );
        }
        if !(1..=6).contains(&m.tier) {
            super::missing_tier(
                m,
                out,
                &[
                    COMBO,
                    GAP,
                    EDGE,
                    HYPER,
                    CONSECUTIVE,
                    SNAP,
                    PLATTER,
                    RAIN,
                    SLIDER,
                ],
            );
            continue;
        }
        if m.tier < 6 {
            spinner_gaps(m, out);
        }
        let checks: &[&str] = match m.tier {
            1 => &[HYPER],
            2 => &[HYPER, EDGE],
            3 => &[HYPER, EDGE, CONSECUTIVE, SNAP, PLATTER],
            4 => &[EDGE, CONSECUTIVE, SNAP, RAIN, SLIDER],
            _ => &[EDGE],
        };
        let Some(fruits) = expand(m, out) else {
            for &check in checks {
                out.skip(check, id, geometry::LIMIT);
            }
            out.skip(COMBO, id, geometry::LIMIT);
            continue;
        };
        mark(m, out, checks);
        out.ran(COMBO, id);
        // v2.2 requires a pair of hit objects before comparing slider parts.
        if m.objects.len() < 2 {
            continue;
        }
        let moves = movement(&fruits, m.cs);
        inspect_moves(m, &fruits, &moves, out);
    }
}

fn spinner_gaps(m: &Map, out: &mut Output) {
    let id = Some(m.index);
    out.ran(GAP, id);
    for pair in m.objects.windows(2) {
        let tier = usize::from(m.tier - 1);
        let (position, min) = match (pair[0].kind & 8 != 0, pair[1].kind & 8 != 0) {
            (true, false) => ("after", [250., 250., 250., 125., 125.][tier]),
            (false, true) => ("before", [250., 250., 125., 125., 62.][tier]),
            _ => continue,
        };
        let gap = pair[1].time.trunc() - pair[0].end.trunc();
        if gap < min {
            out.issue(
                GAP,
                id,
                Level::Problem,
                Some(pair[0].time),
                format!("Only {gap} ms {position} the banana shower. Leave at least {min} ms."),
            );
        }
    }
}

fn expand(m: &Map, out: &mut Output) -> Option<Vec<Fruit>> {
    const MAX_FRUITS: usize = 250_000;
    if m.objects.len() > MAX_FRUITS {
        return None;
    }
    let mut geometry = Geometry::default();
    let mut fruits = Vec::with_capacity(m.objects.len());
    let limit = match m.tier {
        1 => 8,
        2 => 10,
        3 => 12,
        _ => 16,
    };
    let mut combo_start = 0;
    let mut count = 0;
    for (i, o) in m.objects.iter().enumerate() {
        let kind = if o.kind & 8 != 0 {
            Kind::Spinner
        } else if o.kind & 2 != 0 {
            Kind::Head
        } else {
            Kind::Fruit
        };
        let before = fruits.len();
        if before >= MAX_FRUITS {
            return None;
        }
        fruits.push(Fruit {
            kind,
            time: o.time,
            x: o.x,
            origin: o.time,
        });
        if kind == Kind::Head {
            let curve = geometry.curve(o, GameMode::Catch)?;
            let duration = (o.end - o.time) / f64::from(o.repeats);
            let step = m.beat_at(o.time) / m.tick_rate;
            if step <= 0. || !step.is_finite() || !duration.is_finite() {
                return None;
            }
            let ticks = (((duration - 10.) / step).ceil() - 1.).max(0.) as usize;
            let parts = ticks.checked_add(1)?.checked_mul(o.repeats as usize)?;
            if parts > MAX_FRUITS - fruits.len() {
                return None;
            }
            for span in 0..o.repeats {
                let reverse = span % 2 != 0;
                let start = o.time + f64::from(span) * duration;
                for t in 0..ticks {
                    let tick = if reverse { ticks - t } else { t + 1 };
                    let offset = tick as f64 * step;
                    let time = start + if reverse { duration - offset } else { offset };
                    let x = o.x + f64::from(curve.position_at(offset / duration).x);
                    fruits.push(Fruit {
                        kind: Kind::Drop,
                        time,
                        x,
                        origin: o.time,
                    });
                }
                let x = o.x + f64::from(curve.position_at(if reverse { 0. } else { 1. }).x);
                let kind = if span + 1 == o.repeats {
                    Kind::Tail
                } else {
                    Kind::Repeat
                };
                fruits.push(Fruit {
                    kind,
                    time: start + duration,
                    x,
                    origin: o.time,
                });
            }
        }
        count += fruits.len() - before;
        if m.objects.get(i + 1).is_none_or(|next| next.kind & 12 != 0) {
            if count > limit {
                let single = combo_start == i && kind == Kind::Head;
                let level = if !single && 2 * count > 3 * limit {
                    Level::Warning
                } else {
                    Level::Minor
                };
                out.issue(
                    COMBO,
                    Some(m.index),
                    level,
                    Some(m.objects[combo_start].time),
                    format!(
                        "This combo contains {count} items. The guideline for this tier is {limit}."
                    ),
                );
            }
            combo_start = i + 1;
            count = 0;
        }
    }
    Some(fruits)
}

// Carry the intersection of reachable catcher positions across the pattern.
// Stable truncates both times before allowing a quarter frame for movement.
fn movement(fruits: &[Fruit], cs: f64) -> Vec<Step> {
    let catch = 106.75 * (1. - 0.14 * (cs - 5.)).abs() * 0.4;
    let half = catch / 0.8;
    let mut margin = half;
    let mut last_direction = Ordering::Equal;
    let mut range = None;
    fruits
        .windows(2)
        .map(|pair| {
            let (a, b) = (&pair[0], &pair[1]);
            let gap = b.time - a.time;
            if a.kind == Kind::Spinner || b.kind == Kind::Spinner {
                margin = half;
                range = None;
                last_direction = Ordering::Equal;
                return Step {
                    movement: Movement::Walk,
                    direction: Ordering::Equal,
                    margin: f64::INFINITY,
                    gap,
                };
            }
            let direction = (b.x as i32).cmp(&(a.x as i32));
            let ms = b.time.trunc() - a.time.trunc() - 1000. / 240.;
            let distance = (b.x - a.x).abs();
            let available = ms - distance
                + if direction == last_direction {
                    margin
                } else {
                    half
                };
            margin = if available < 0. {
                half
            } else {
                available.min(half)
            };
            last_direction = direction;
            let (left, right) = range.unwrap_or((a.x - catch, a.x + catch));
            let reach = ms.max(0.);
            let overlap = |r: f64| ((left - r).max(b.x - catch), (right + r).min(b.x + catch));
            let walk = overlap(reach / 2.);
            let can_walk = walk.0 <= walk.1 && distance <= catch + reach / 2.;
            let movement = if available < 0. {
                Movement::Hyper
            } else if can_walk {
                Movement::Walk
            } else {
                Movement::Dash
            };
            let next = if can_walk { walk } else { overlap(reach) };
            range = Some(if next.0 > next.1 { (b.x, b.x) } else { next });
            Step {
                movement,
                direction,
                margin: available,
                gap,
            }
        })
        .collect()
}

fn higher(gap: f64, tier: u8) -> bool {
    match tier {
        3 => (125.0..250.).contains(&gap),
        4 => (62.0..125.).contains(&gap),
        _ => false,
    }
}

fn inspect_moves(m: &Map, fruits: &[Fruit], steps: &[Step], out: &mut Output) {
    let id = Some(m.index);
    for (i, s) in steps.iter().enumerate() {
        let current = &fruits[i];
        let time = Some(current.origin);
        let internal = matches!(current.kind, Kind::Drop | Kind::Repeat);
        if s.movement == Movement::Dash && m.tier >= 2 {
            let bpm = 60_000. / m.beat_at(current.time);
            let scale = bpm.powi(2) / 14400. - bpm / 80. + 1.;
            let distance = |max: f64| {
                scale
                    * (max * (1. - (1. - s.gap.clamp(0., 300.) / 300.).powf(0.75)))
                        .round_ties_even()
            };
            if s.margin.ceil() <= distance(50.) {
                let level = match m.tier {
                    2 | 3 if s.margin.ceil() <= distance(10.) => Level::Problem,
                    4 if s.margin.ceil() <= distance(10.) => Level::Warning,
                    _ => Level::Minor,
                };
                out.issue(
                    EDGE,
                    id,
                    level,
                    time,
                    format!(
                        "This dash is {:.1} px short of a hyperdash. Review the catcher margin.",
                        s.margin
                    ),
                );
            }
        }
        if s.movement != Movement::Hyper {
            continue;
        }
        if m.tier <= 2 || m.tier == 3 && internal {
            out.issue(HYPER,id,Level::Problem,time,"This movement requires a hyperdash. Reduce the horizontal distance or allow more time.");
        }
        if m.tier == 4 && internal {
            out.issue(
                SLIDER,
                id,
                Level::Warning,
                time,
                "A drop or repeat in this juice stream requires a hyperdash.",
            );
        }
        let min = match m.tier {
            3 => 125.,
            4 => 62.,
            _ => continue,
        };
        if s.gap > 0. && s.gap < min {
            out.issue(
                SNAP,
                id,
                Level::Problem,
                time,
                format!(
                    "This hyperdash allows only {:.1} ms. Leave at least {min} ms.",
                    s.gap
                ),
            );
        }
        if m.tier == 3
            && higher(s.gap, 3)
            && let Some(next) = steps.get(i + 1)
            && next.movement == Movement::Walk
            // A banana shower has no travel direction, regardless of its X coordinate.
            && next.direction != Ordering::Equal
            && next.direction != s.direction
        {
            let distance = (fruits[i + 2].x as f32 - fruits[i + 1].x as f32)
                .abs()
                .trunc();
            let allowance = (10. * (next.gap.trunc() / 50.)).floor();
            if f64::from(distance) > allowance {
                out.issue(PLATTER,id,Level::Warning,time,"This fast hyperdash immediately reverses direction. Check the recovery distance.");
            }
        }
    }
    if !(3..=4).contains(&m.tier) {
        return;
    }
    let mut start = 0;
    for run in steps.chunk_by(|a, b| a.movement == b.movement) {
        if run[0].movement == Movement::Hyper && run.len() > 1 {
            // 2.2 compares the origins in the run, then the last origin
            // with the fruit following the destination, when present.
            let last = start + run.len() - 1;
            let quick = run[..run.len() - 1].iter().any(|s| higher(s.gap, m.tier))
                || fruits
                    .get(last + 2)
                    .is_some_and(|after| higher(after.time - fruits[last].time, m.tier));
            let in_slider = fruits[start..start + run.len()]
                .iter()
                .any(|f| matches!(f.kind, Kind::Head | Kind::Repeat | Kind::Drop));
            let max = if quick {
                1
            } else if m.tier == 3 || in_slider {
                2
            } else {
                4
            };
            if run.len() > max {
                out.issue(CONSECUTIVE,id,Level::Problem,Some(fruits[start].origin),format!("There are {} consecutive hyperdashes. The limit for this pattern is {max}.",run.len()));
            }
            if m.tier == 4 {
                let mut sequence = 0;
                for (j, s) in run.iter().enumerate() {
                    if higher(s.gap, 4) {
                        sequence = j + 1;
                    }
                }
                for pair in run[sequence..].windows(2) {
                    if (pair[0].gap - pair[1].gap).abs() > 4. {
                        out.issue(
                            RAIN,
                            id,
                            Level::Warning,
                            Some(fruits[start + sequence].origin),
                            "Consecutive hyperdashes use different intervals. Check the rhythm.",
                        );
                    }
                }
            }
        }
        start += run.len();
    }
}
