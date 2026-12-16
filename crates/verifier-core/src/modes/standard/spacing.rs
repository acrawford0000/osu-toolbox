use super::*;
use std::collections::{BTreeMap, HashMap};

const PAIR_BUDGET: usize = 2_000_000;

// Each object can stack with the first matching successor in its time window.
// Resolve the same links repeatedly as slider tails can push a chain downwards.
pub(super) fn stacks(m: &Map, shapes: &[Shape], time_limit: f64) -> Option<Vec<i32>> {
    let mut budget = PAIR_BUDGET;
    let mut links = Vec::new();
    for (i, a) in m.objects.iter().enumerate() {
        if a.kind & 3 == 0 {
            continue;
        }
        for (j, b) in m.objects.iter().enumerate().skip(i + 1) {
            if b.time - a.time > time_limit {
                break;
            }
            budget = budget.checked_sub(1)?;
            if b.kind & 3 == 0 {
                continue;
            }
            let head = (a.kind | b.kind) & 1 != 0 && distance(start(a), start(b)) < 3.;
            let tail =
                a.kind & 2 != 0 && a.time < b.time && distance(shapes[i].tail, start(b)) < 3.;
            if head || tail {
                links.push((i, j, !head));
                break;
            }
        }
    }
    let mut heights = vec![0i32; m.objects.len()];
    let mut on_slider = vec![false; m.objects.len()];
    loop {
        let mut changed = false;
        for &(i, j, tail) in &links {
            budget = budget.checked_sub(1)?;
            if heights[i] == heights[j] + 1 {
                continue;
            }
            if m.objects[j].kind & 2 != 0 || on_slider[j] {
                on_slider[i] = true;
            }
            if (tail || heights[i] < 0) && !on_slider[i] {
                heights[j] = heights[i] - 1;
            } else {
                heights[i] = heights[j] + 1;
            }
            changed = true;
        }
        if !changed {
            return Some(heights);
        }
    }
}

pub(super) fn broken(m: &Map, out: &mut Output) {
    out.ran(BROKEN, Some(m.index));
    let within = fade(m.ar) * leniency(m);
    let max = radius(m.cs) / 3.;
    let notes: Vec<_> = m.objects.iter().filter(|o| o.kind & 3 != 0).collect();
    for run in notes.chunk_by(|a, b| {
        a.kind & 1 != 0 && b.time - a.time <= within && distance(start(a), start(b)) < max
    }) {
        if run.len() < 3 {
            continue;
        }
        let gap = |i: usize| run[i + 1].time - run[i].time;
        let spacing = |i: usize| distance(start(run[i]), start(run[i + 1]));
        let mut largest = 0.0f64;
        for i in 0..run.len() - 1 {
            if spacing(i) < 3. {
                continue;
            }
            let mut aligned = false;
            let mut isolated = true;
            for j in [i.checked_sub(1), (i + 2 < run.len()).then_some(i + 1)]
                .into_iter()
                .flatten()
            {
                isolated &= spacing(j) < 3.;
                aligned |= gap(i).max(gap(j)) <= 2.05 * gap(i).min(gap(j)).max(1.);
            }
            if isolated && aligned {
                largest = largest.max(spacing(i));
            }
        }
        if largest > 0. {
            out.issue(
                BROKEN,
                Some(m.index),
                Level::Warning,
                Some(run[0].time),
                format!("A gap of {largest:.2} px breaks this otherwise aligned stack."),
            );
        }
    }
}

pub(super) fn inspect(
    m: &Map,
    shapes: &[Shape],
    hr: Option<&[i32]>,
    overlap: bool,
    out: &mut Output,
) {
    let id = Some(m.index);
    let r = radius(m.cs);
    if hr.is_none() {
        out.skip(HR, id, DENSE);
    }
    let hr_r = radius((m.cs * 1.3).min(10.));
    let mut budget = PAIR_BUDGET;
    let mut parent: Vec<_> = (0..m.objects.len()).collect();
    let mut hr_groups = BTreeMap::new();
    let window = match m.tier {
        1 | 2 => 375.,
        3 => 187.5,
        4 => 93.75,
        _ => 0.,
    };
    for (i, a) in m.objects.iter().enumerate() {
        if a.kind & 8 != 0 {
            continue;
        }
        for (j, b) in m.objects.iter().enumerate().skip(i + 1) {
            let gap = b.time - a.time;
            if b.kind & 8 != 0 || gap >= 375. {
                break;
            }
            if budget == 0 {
                break;
            }
            budget -= 1;
            let d = distance(shapes[i].head, shapes[j].head);
            if overlap && j == i + 1 && a.kind & 1 != 0 && gap < 188. && d >= r * 2. {
                let level = if gap < 125. {
                    Level::Problem
                } else {
                    Level::Warning
                };
                out.issue(OVERLAP,id,level,Some(a.time),format!("These objects are {gap} ms apart without overlapping. Review the spacing on this difficulty."));
            }
            if gap < window && d <= r / 14. {
                let level = if d == 0. && m.tier == 4 {
                    Level::Warning
                } else {
                    Level::Problem
                };
                out.issue(
                    LENIENCY,
                    id,
                    level,
                    Some(a.time),
                    format!(
                        "Two objects {gap} ms apart are only {d:.2} px apart. Check stack leniency."
                    ),
                );
            }
            if let Some(hr) = hr
                && d > 0.
            {
                let pos =
                    |k: usize| Shape::shifted(start(&m.objects[k]), -0.1 * hr_r * f64::from(hr[k]));
                let hd = distance(pos(i), pos(j));
                if hd <= hr_r / 14. {
                    let x = representative(&mut parent, i);
                    let y = representative(&mut parent, j);
                    let root = x.min(y);
                    parent[x.max(y)] = root;
                    let closest = hr_groups
                        .remove(&x)
                        .unwrap_or(hd)
                        .min(hr_groups.remove(&y).unwrap_or(hd))
                        .min(hd);
                    hr_groups.insert(root, closest);
                }
            }
        }
        if budget == 0 {
            for check in [HR, LENIENCY, OVERLAP] {
                if check == HR || check == LENIENCY && window > 0. || check == OVERLAP && overlap {
                    out.skip(check, id, DENSE);
                }
            }
            break;
        }
    }
    for (i, d) in hr_groups {
        out.issue(
            HR,
            id,
            Level::Minor,
            Some(m.objects[i].time),
            format!("With Hard Rock, these objects end up {d:.2} px apart. Review the stack."),
        );
    }
    spacing(m, shapes, out);
}

fn representative(parent: &mut [usize], mut i: usize) -> usize {
    while i != parent[i] {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

#[derive(Clone, Copy)]
struct Jump {
    time: f64,
    gap: f64,
    distance: f64,
}

fn spacing(m: &Map, shapes: &[Shape], out: &mut Output) {
    let mut buckets = HashMap::<(i64, bool), Vec<Jump>>::new();
    let mut nearby = Vec::new();
    let mut alternate = None;
    let mut work = PAIR_BUDGET;
    let r = radius(m.cs);
    for (i, pair) in m.objects.windows(2).enumerate() {
        let (a, b) = (&pair[0], &pair[1]);
        let gap = b.time - a.end;
        if (a.kind | b.kind) & 8 != 0 || !(0.0..=600.).contains(&gap) || gap == 0. {
            continue;
        }
        let d = distance(shapes[i].tail, shapes[i + 1].head);
        let jump = Jump {
            time: a.time,
            gap,
            distance: d,
        };
        if matches!(m.tier, 1 | 2) && d >= 8. {
            variation(m, out, &mut nearby, &mut alternate, jump);
        }
        if gap > 180. || work == 0 {
            continue;
        }
        let slider = a.kind & 2 != 0;
        let bucket = (gap / 5.).floor() as i64;
        let distance = d.max(20.);
        let mut count = 0;
        let mut total_d = 0.;
        let mut total_t = 0.;
        let mut max_speed = 0.0f64;
        if distance > r * 4. {
            for k in bucket - 1..=bucket + 1 {
                let Some(earlier) = buckets.get(&(k, slider)) else {
                    continue;
                };
                if earlier.len() >= work {
                    work = 0;
                    out.skip(ABNORMAL, Some(m.index), DENSE);
                    break;
                }
                work -= earlier.len();
                for j in earlier.iter().filter(|j| (j.gap - gap).abs() <= 5.) {
                    let weight = 4000. / (a.time - j.time).max(4000.);
                    total_d += j.distance * weight;
                    total_t += j.gap * weight;
                    max_speed = max_speed.max(j.distance / j.gap * weight);
                    count += 1;
                }
            }
        }
        buckets
            .entry((bucket, slider))
            .or_default()
            .push(Jump { distance, ..jump });
        if count < 3 || work == 0 || distance / gap < max_speed {
            continue;
        }
        let corrected = if slider {
            (distance - 3. * r).max(0.)
        } else {
            distance
        };
        let ratio = corrected / gap * total_t / total_d;
        if ratio > 2. {
            let level = if ratio > 15. {
                Level::Problem
            } else if ratio > 4. {
                Level::Warning
            } else {
                Level::Minor
            };
            out.issue(
                ABNORMAL,
                Some(m.index),
                level,
                Some(a.time),
                format!("This jump is {ratio:.1}× faster than earlier jumps with similar timing."),
            );
        }
    }
}

fn variation(
    m: &Map,
    out: &mut Output,
    nearby: &mut Vec<Jump>,
    alternate: &mut Option<f64>,
    jump: Jump,
) {
    let Jump {
        time,
        gap,
        distance: d,
    } = jump;
    nearby.retain(|j| j.time > time - 4000.);
    if let Some(j) = nearby
        .iter_mut()
        .rev()
        .find(|j| gap <= j.gap * 1.1 && gap >= j.gap * 0.9)
    {
        if (j.distance - d).abs() - 10. > 0.15 * d
            && !alternate.is_some_and(|a| (a - d).abs() <= 0.15 * d)
        {
            out.issue(
                VARIATION,
                Some(m.index),
                Level::Warning,
                Some(time),
                format!(
                    "Spacing changes from {:.0} to {d:.0} px at a similar interval.",
                    j.distance
                ),
            );
            *alternate = Some(d);
            return;
        }
        *j = jump;
    } else {
        let mean =
            nearby.iter().map(|j| j.distance / j.gap).sum::<f64>() / nearby.len().max(1) as f64;
        if !nearby.is_empty() && (d / gap - mean).abs() > mean * 0.2 + 0.1 {
            out.issue(
                VARIATION,
                Some(m.index),
                Level::Warning,
                Some(time),
                format!(
                    "This jump needs {:.2} px/ms compared with {mean:.2} px/ms nearby.",
                    d / gap
                ),
            );
        } else {
            nearby.push(jump);
        }
    }
    *alternate = None;
}
