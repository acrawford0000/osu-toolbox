use super::*;
use std::{collections::HashMap, f64::consts::PI};

pub(super) fn inspect(m: &Map, shapes: &[Shape], stack: &[i32], out: &mut Output) {
    let mut ends: Vec<_> = m
        .objects
        .iter()
        .enumerate()
        .filter_map(|(i, o)| (o.kind & 3 != 0).then_some((o.end, i)))
        .collect();
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut reverse_budget = 2_000_000;
    let mut sample_budget = 1_000_000;
    let mut bezier_budget = 25_000_000;
    let mut tick_budget = 250_000;
    for (i, o) in m.objects.iter().enumerate() {
        if o.kind & 3 == 0 {
            continue;
        }
        let shape = &shapes[i];
        offscreen(m, out, o, shape, stack[i]);
        if shape.curve.is_none() {
            continue;
        }
        ambiguity(m, out, o, shape, &mut tick_budget);
        let kind = o.raw.split(',').nth(5).unwrap_or("");
        if kind.starts_with("B|") {
            match burai(m, o, &mut sample_budget, &mut bezier_budget) {
                Some(score) if score > 2. => {
                    out.issue(BURAI,Some(m.index),Level::Warning,Some(o.time),"This Bézier doubles back along the same path. Check whether the direction is readable.");
                }
                None => out.skip(BURAI, Some(m.index), geometry::LIMIT),
                _ => {}
            }
        }
        if o.repeats <= 1 || !(1..=4).contains(&m.tier) {
            continue;
        }
        let reverse = o.time + (o.end - o.time) / f64::from(o.repeats);
        let preempt = fade(m.ar) * 2. / 3.;
        let from = ends.partition_point(|&(t, _)| t <= reverse - preempt);
        let to = ends.partition_point(|&(t, _)| t < reverse);
        let edge = shape.path_position(1.);
        let Some(candidates) = ends.get(from..to) else {
            continue;
        };
        if candidates.len() > reverse_budget {
            out.skip(OBSCURED, Some(m.index), DENSE);
            continue;
        }
        reverse_budget -= candidates.len();
        if let Some(j) = candidates
            .iter()
            .filter_map(|&(_, j)| {
                (distance(shapes[j].tail, edge) < radius(m.cs) / 1.75).then_some(j)
            })
            .min()
        {
            out.issue(
                OBSCURED,
                Some(m.index),
                Level::Warning,
                Some(o.time.min(m.objects[j].time)),
                "A nearby object may hide the first reverse arrow.",
            );
        }
    }
}

fn offscreen(m: &Map, out: &mut Output, o: &Object, shape: &Shape, stack: i32) {
    let r = radius(m.cs);
    let id = Some(m.index);
    let amount = |(x, y): Position| (x - 579.).max(-67. - x).max(y - 428.).max(-60. - y) + r;
    let (x, y) = shape.head;
    let mut borderline = false;
    if amount(shape.head) > 0. {
        let pushed = stack > 0 && (x - r < -67. || y - r < -60.) || stack < 0 && x + r > 579.;
        let level = if pushed || y + r > 428. {
            Level::Problem
        } else {
            Level::Warning
        };
        out.issue(
            OFFSCREEN,
            id,
            level,
            Some(o.time),
            "The object head extends beyond the visible playfield. Check its stacked position.",
        );
    } else if y + r > 427. {
        out.issue(
            OFFSCREEN,
            id,
            Level::Warning,
            Some(o.time),
            "The object head is within 1 px of the bottom edge.",
        );
        borderline = true;
    }
    let Some(curve) = &shape.curve else { return };
    let tail = amount(shape.tail);
    if tail > 0. {
        out.issue(
            OFFSCREEN,
            id,
            Level::Problem,
            Some(o.end),
            "The slider tail extends beyond the visible playfield.",
        );
        return;
    }
    if tail > -1. {
        out.issue(
            OFFSCREEN,
            id,
            Level::Warning,
            Some(o.end),
            "The slider tail is within 1 px of a playfield edge.",
        );
        borderline = true;
    }
    let worst = curve
        .path()
        .iter()
        .map(|p| amount((x + f64::from(p.x), y + f64::from(p.y))))
        .fold(f64::NEG_INFINITY, f64::max);
    if worst > 0. {
        out.issue(
            OFFSCREEN,
            id,
            Level::Problem,
            Some(o.time),
            "The slider body extends beyond the visible playfield.",
        );
    } else if !borderline
        && (worst > -1.
            || worst > -2. && !o.raw.split(',').nth(5).is_some_and(|s| s.starts_with("L|")))
    {
        out.issue(
            OFFSCREEN,
            id,
            Level::Warning,
            Some(o.time),
            format!(
                "The slider body is within {:.2} px of a playfield edge.",
                -worst
            ),
        );
    }
}

fn ambiguity(m: &Map, out: &mut Output, o: &Object, shape: &Shape, budget: &mut usize) {
    let end = shape.path_position(1.);
    let id = Some(m.index);
    if distance(shape.head, end) <= 5. {
        let duration = (o.end - o.time) / f64::from(o.repeats);
        let tick = m.beat_at(o.time) / m.tick_rate;
        let count = (((duration - 10.) / tick).ceil() - 1.).max(0.) as usize;
        if count > *budget {
            out.skip(AMBIGUITY, id, geometry::LIMIT);
        } else {
            *budget -= count;
            if (1..=count).any(|i| {
                distance(shape.head, shape.path_position(i as f64 * tick / duration))
                    > radius(m.cs) * 2.
            }) {
                out.issue(
                    AMBIGUITY,
                    id,
                    Level::Warning,
                    Some(o.time),
                    "The slider edges overlap, but a distant tick requires following the path.",
                );
            }
        }
    }
    let kind = o.raw.split(',').nth(5).unwrap_or("");
    if !kind.starts_with("L|") && !kind.starts_with("B|") {
        return;
    }
    let mut anchors = Vec::new();
    if kind.starts_with("L|") {
        anchors.push(start(o));
        anchors.extend_from_slice(&o.anchors);
    } else {
        let nodes = std::iter::once(start(o)).chain(o.anchors.iter().copied());
        anchors.extend(
            nodes
                .zip(&o.anchors)
                .filter_map(|(a, &b)| (a == b).then_some(a)),
        );
    }
    let total = anchors
        .windows(2)
        .map(|w| distance(w[0], w[1]))
        .sum::<f64>();
    let mut progress = 0.;
    for (i, &p) in anchors.iter().enumerate() {
        if i > 0 {
            progress += distance(p, anchors[i - 1]);
        }
        if progress > 60. && distance(shape.head, p) <= 5.
            || total - progress > 60. && distance(end, p) <= 5.
        {
            out.issue(AMBIGUITY,id,Level::Warning,Some(o.time),"A control point coincides with a distant slider edge. Check the reading direction.");
            break;
        }
    }
}

// Burai compares tangent angles within a few pixels. v2.2 first flattens
// each segment at 0.0005 intervals and samples that cache by index rather
// than arc length. Even a subpixel difference changes the score markedly.
fn bezier_cache(o: &Object, speed: f64, work: &mut usize) -> Option<Vec<rosu_map::util::Pos>> {
    use rosu_map::util::Pos;
    let nodes: Vec<_> = std::iter::once(start(o))
        .chain(o.anchors.iter().copied())
        .map(|(x, y)| Pos {
            x: x as f32,
            y: y as f32,
        })
        .collect();
    let mut path = vec![nodes[0]];
    let mut covered = 0.;
    for segment in nodes.chunk_by(|a, b| a != b) {
        if covered > o.length {
            break;
        }
        *work = work.checked_sub(2002 * segment.len().pow(2))?;
        let mut scratch = segment.to_vec();
        let mut last = segment[0];
        let mut gap = 0.;
        let start_index = path.len();
        let mut t = 0.0_f64;
        while t < 1.0005 && covered <= o.length {
            scratch.copy_from_slice(segment);
            for limit in (1..segment.len()).rev() {
                for i in 0..limit {
                    scratch[i] = scratch[i] + (scratch[i + 1] - scratch[i]) * t as f32;
                }
            }
            let p = scratch[0];
            gap += f64::from(p.x - last.x).hypot(f64::from(p.y - last.y));
            last = p;
            if gap >= 2. * speed {
                covered += gap;
                path.push(p);
                gap = 0.;
            }
            t += 0.0005;
        }
        covered += gap;
        if covered <= o.length {
            let anchor = *segment.last()?;
            if path.len() > start_index {
                *path.last_mut()? = anchor;
            } else if f64::from((*path.last()? - anchor).length()) >= speed {
                path.push(anchor);
            }
        }
    }
    Some(path)
}

fn burai(m: &Map, o: &Object, budget: &mut usize, work: &mut usize) -> Option<f64> {
    let len = o.length;
    let n = len.ceil() as usize;
    *budget = budget.checked_sub(n)?;
    if n < 3 || o.anchors.len() <= 1 {
        return Some(0.);
    }
    let speed = 100. * m.slider_multiplier * m.sv_at(o.time) / m.beat_at(o.time);
    let path = bezier_cache(o, speed, work)?;
    let position = |i: usize| {
        let t = path.len() as f64 * (i as f64 / len);
        let idx = t as usize;
        let p = if idx + 1 < path.len() {
            path[idx] + (path[idx + 1] - path[idx]) * t.fract() as f32
        } else {
            path[path.len() - 1]
        };
        (f64::from(p.x), f64::from(p.y))
    };
    let angle = |a: Position, b: Position| (a.1 - b.1).atan2(a.0 - b.0).rem_euclid(PI);
    let mut grid = HashMap::<(i32, i32), Vec<(Position, f64)>>::new();
    let mut scores = Vec::new();
    let mut previous = position(0);
    let mut p = position(1);
    for i in 1..n {
        let next = position(i + 1);
        let cell = ((p.0 / 3.).floor() as i32, (p.1 / 3.).floor() as i32);
        let outgoing = angle(p, next);
        for x in cell.0 - 1..=cell.0 + 1 {
            for y in cell.1 - 1..=cell.1 + 1 {
                let Some(candidates) = grid.get(&(x, y)) else {
                    continue;
                };
                *budget = budget.checked_sub(candidates.len())?;
                for &(other, incoming) in candidates {
                    let d = distance(other, p);
                    if d >= 3. {
                        continue;
                    }
                    let delta = incoming - outgoing;
                    let angle = if delta > PI / 2. {
                        PI - delta
                    } else {
                        delta.abs()
                    };
                    let score = 0.8 * 10.0_f64.sqrt() * 10.0_f64.powf(-2. * d)
                        / (250. * ((angle * 20. / PI).powi(3) + 0.01));
                    scores.push(score);
                }
            }
        }
        grid.entry(cell).or_default().push((p, angle(previous, p)));
        previous = p;
        p = next;
    }
    scores.sort_unstable_by(|a, b| b.total_cmp(a));
    Some(scores.into_iter().rev().fold(0., |sum, v| v + sum * 0.9))
}
