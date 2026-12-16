use super::{
    Level, Map, Object, Output,
    geometry::{self, Geometry},
    mark,
};
use rosu_map::section::{general::GameMode, hit_objects::Curve};

mod sliders;
mod spacing;

const NINJA: &str = "CheckNinjaSpinner";
const RECOVERY: &str = "CheckSpinnerRecovery";
const STREAK: &str = "CheckSliderOnlySections";
const REVERSES: &str = "CheckMultipleReverses";
const SHORT: &str = "CheckShortSliders";
const BROKEN: &str = "CheckBrokenStacks";
const LENIENCY: &str = "CheckStackLeniency";
const HR: &str = "CheckHardRockPerfectStacks";
const OVERLAP: &str = "CheckCloseOverlap";
const ABNORMAL: &str = "CheckAbnormalSpacing";
const VARIATION: &str = "CheckSpaceVariation";
const OFFSCREEN: &str = "CheckOffscreen";
const AMBIGUITY: &str = "CheckAmbiguity";
const BURAI: &str = "CheckBurai";
const OBSCURED: &str = "CheckObscuredReverse";
const DENSE: &str = "This difficulty exceeds the comparison budget for nearby objects.";

type Position = (f64, f64);

fn distance(a: Position, b: Position) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}
fn radius(cs: f64) -> f64 {
    32.0 * (1.0 - 0.14 * (cs - 5.0))
}
fn fade(ar: f64) -> f64 {
    1200. + (5. - ar) * if ar < 5. { 120. } else { 150. }
}
fn start(o: &Object) -> Position {
    (o.x, o.y)
}
fn leniency(m: &Map) -> f64 {
    m.get("StackLeniency")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .unwrap_or(0.7)
}

struct Shape {
    head: Position,
    tail: Position,
    curve: Option<Curve>,
}
impl Shape {
    fn shifted(p: Position, offset: f64) -> Position {
        (p.0 + offset, p.1 + offset)
    }
    fn path_position(&self, progress: f64) -> Position {
        let Some(c) = &self.curve else {
            return self.head;
        };
        let pos = c.position_at(progress);
        (
            self.head.0 + f64::from(pos.x),
            self.head.1 + f64::from(pos.y),
        )
    }
}

pub(super) fn run(maps: &[&Map], out: &mut Output, cancelled: &dyn Fn() -> bool) {
    let first_tier = maps
        .iter()
        .filter_map(|m| matches!(m.tier, 1 | 2).then_some(m.tier))
        .min();
    for &m in maps {
        if cancelled() || out.truncated {
            return;
        }
        durations(m, out);
        if m.tier == 0 {
            super::missing_tier(
                m,
                out,
                &[
                    LENIENCY, OBSCURED, OVERLAP, VARIATION, SHORT, STREAK, RECOVERY, REVERSES,
                ],
            );
        }
        spacing::broken(m, out);
        let mut checks = vec![OFFSCREEN, AMBIGUITY, BURAI, ABNORMAL, HR];
        if matches!(m.tier, 1 | 2) {
            checks.push(VARIATION);
        }
        if (1..=4).contains(&m.tier) {
            checks.extend([LENIENCY, OBSCURED]);
        }
        let overlap = Some(m.tier) == first_tier;
        if overlap {
            checks.push(OVERLAP);
        }
        if m.objects.len() > 250_000 {
            for check in checks {
                out.skip(check, Some(m.index), DENSE);
            }
            continue;
        }
        let mut geometry = Geometry::default();
        let shapes: Option<Vec<_>> = m
            .objects
            .iter()
            .map(|o| {
                let curve = if o.kind & 2 != 0 {
                    Some(geometry.curve(o, GameMode::Osu)?)
                } else {
                    None
                };
                let mut shape = Shape {
                    head: start(o),
                    tail: start(o),
                    curve,
                };
                if o.repeats % 2 == 1 {
                    shape.tail = shape.path_position(1.);
                }
                Some(shape)
            })
            .collect();
        let Some(mut shapes) = shapes else {
            for check in checks {
                out.skip(check, Some(m.index), geometry::LIMIT);
            }
            continue;
        };
        let Some(stack) = spacing::stacks(m, &shapes, fade(m.ar) * leniency(m)) else {
            for check in checks {
                out.skip(check, Some(m.index), DENSE);
            }
            continue;
        };
        mark(m, out, &checks);
        let hr = spacing::stacks(m, &shapes, fade((m.ar * 1.4).min(10.)) * leniency(m));
        for (shape, &height) in shapes.iter_mut().zip(&stack) {
            let offset = -0.1 * f64::from(height) * radius(m.cs).trunc();
            shape.head = Shape::shifted(shape.head, offset);
            shape.tail = Shape::shifted(shape.tail, offset);
        }
        spacing::inspect(m, &shapes, hr.as_deref(), overlap, out);
        sliders::inspect(m, &shapes, &stack, out);
    }
}

fn durations(m: &Map, out: &mut Output) {
    let id = Some(m.index);
    out.ran(NINJA, id);
    if (1..=3).contains(&m.tier) {
        out.ran(RECOVERY, id);
    }
    if matches!(m.tier, 1 | 2) {
        mark(m, out, &[STREAK, REVERSES]);
        if m.tier == 1 {
            out.ran(SHORT, id);
        }
        for section in m
            .objects
            .chunk_by(|a, b| a.kind & 2 != 0 && b.kind & 2 != 0)
        {
            if section.len() > 6 && section[section.len() - 1].end - section[0].time > 5000. {
                out.issue(STREAK,id,Level::Minor,Some(section[0].time),format!("This section contains {} consecutive sliders. Consider varying the object types.",section.len()));
            }
        }
    }
    for (i, o) in m.objects.iter().enumerate() {
        let time = Some(o.time);
        let duration = o.end - o.time;
        if o.kind & 2 != 0 && matches!(m.tier, 1 | 2) {
            let scale = if m.tier == 1 { 1. } else { 0.5 };
            if m.tier == 1 && duration < 125. {
                out.issue(
                    SHORT,
                    id,
                    Level::Warning,
                    time,
                    format!("This slider lasts {duration:.1} ms. Aim for at least 125 ms."),
                );
            }
            if o.repeats > 2 && duration < scale * 1000. / 3. {
                let level = if duration < scale * 250. {
                    Level::Problem
                } else {
                    Level::Warning
                };
                out.issue(
                    REVERSES,
                    id,
                    level,
                    time,
                    format!(
                        "This slider has {} reverses in {duration:.1} ms.",
                        o.repeats - 1
                    ),
                );
            }
        }
        if o.kind & 8 == 0 {
            continue;
        }
        let problem = 450. + (m.od - 5.) * 17.;
        let warning = 500. + (m.od - 5.) * if m.od < 5. { 21.8 } else { 20. };
        if duration < warning {
            let level = if duration < problem {
                Level::Problem
            } else {
                Level::Warning
            };
            out.issue(NINJA,id,level,time,format!("This {duration:.1} ms spinner is difficult to complete at OD {:.1}. Allow at least {warning:.1} ms.",m.od));
        }
        if !(1..=3).contains(&m.tier) {
            continue;
        }
        let tier = usize::from(m.tier - 1);
        let minimum = [1000., 750., 500.][tier];
        if duration < minimum * 1.2 {
            let level = if duration < minimum {
                Level::Problem
            } else {
                Level::Warning
            };
            out.issue(
                RECOVERY,
                id,
                level,
                time,
                format!(
                    "This spinner lasts {duration:.1} ms. Consider a longer spinner for this tier."
                ),
            );
        }
        if let Some(next) = m.objects.get(i + 1).filter(|o| o.kind & 8 == 0)
            && let Some(red) = m.red_at(next.time)
        {
            let bpm = 60_000. / red.beat;
            let scale = (bpm.powi(2) / 14400. - bpm / 80. + 1.).min(1.);
            let recovery = [1000., 500., 250.][tier] * scale;
            let gap = next.time - o.end;
            if gap < recovery * 1.2 {
                let level = if gap < recovery {
                    Level::Problem
                } else {
                    Level::Warning
                };
                out.issue(
                    RECOVERY,
                    id,
                    level,
                    time,
                    format!(
                        "Only {gap:.1} ms of recovery after this spinner. Aim for {:.0} ms.",
                        (recovery * 4. / 3.).ceil()
                    ),
                );
            }
        }
    }
}
