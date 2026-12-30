//! Cross-mode checks which need difficulty attributes. The timing comparison
//! only pairs maps from the same mode and never infers star order from names.
use super::{Level, Map, Object, Output, Point, point_at};
use std::collections::BTreeMap;

mod legacy;

const SCORE: &str = "CheckScoreOverflow";
const SNAP: &str = "CheckWrongSnapping";
const MAX_EVENTS: usize = 250_000;
const DIVISORS: [u8; 11] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 12, 16];

#[derive(Clone, Copy)]
pub(crate) struct Rating {
    pub(crate) stars: f64,
    combo: u32,
    version: i32,
}

// Validate expansion before passing raw bytes to a gameplay decoder. Its own
// suspicion checks run after parsing, so both layers are important.
fn preflight(m: &Map) -> bool {
    if m.incomplete
        || m.objects.len() > 120_000
        || m.timing.len() > 40_000
        || [m.ar, m.hp, m.od]
            .iter()
            .any(|value| !(0.0..=10.).contains(value))
        || !(0.0..=18.).contains(&m.cs)
        || m.mode == 3 && (m.cs < 1.0 || m.cs.fract() != 0.0)
        || m.mode != 3 && m.cs > 10.
        || !(0.4..=3.6).contains(&m.slider_multiplier)
        || !(0.5..=8.).contains(&m.tick_rate)
        || m.timing
            .iter()
            .any(|p| p.red && !(6.0..=60_000.).contains(&p.beat))
    {
        return false;
    }
    let mut budget = MAX_EVENTS;
    let mut work = 0;
    for o in &m.objects {
        if o.x.abs() > 4096.
            || o.y.abs() > 4096.
            || o.anchors.len() > 64
            || o.repeats > 512
            || o.anchors
                .iter()
                .any(|(x, y)| x.abs() > 4096. || y.abs() > 4096.)
        {
            return false;
        }
        work += o.anchors.len().pow(2);
        if work > 1_000_000 {
            return false;
        }
        let events = if o.kind & 2 != 0 {
            let sv = m.sv_at(o.time).min(1.);
            let per_span =
                (o.length * m.tick_rate / (100. * m.slider_multiplier * sv)).ceil() as usize;
            let overhead = ((o.end - o.time) / 50.).ceil() as usize;
            per_span
                .saturating_add(1)
                .saturating_mul(o.repeats as usize)
                .saturating_add(overhead)
        } else {
            ((o.end - o.time) / 50.).ceil() as usize
        };
        let Some(rest) = budget.checked_sub(events.saturating_add(1)) else {
            return false;
        };
        budget = rest;
    }
    true
}

pub(crate) fn rating(
    m: &Map,
    data: &[u8],
    resolve: &mut impl FnMut(&[u8], u8, &dyn Fn() -> (f64, u32)) -> (f64, u32),
) -> Option<Rating> {
    if m.objects.is_empty() || !preflight(m) {
        return None;
    }
    let map = lazer_pp::Beatmap::from_bytes(data).ok()?;
    if map.hit_objects.len() != m.objects.len() || map.mode as u8 != m.mode {
        return None;
    }
    // Run the same guard as checked_calculate, including on a cache hit.
    map.check_suspicion().ok()?;
    let (stars, combo) = resolve(data, m.mode, &|| {
        if let Some(attrs) = osu_scores::native::Chart::unmodified(data, &map) {
            return (attrs.stars(), attrs.max_combo());
        }
        let attrs = lazer_pp::Difficulty::new().calculate(&map);
        (attrs.stars(), attrs.max_combo())
    });
    stars.is_finite().then_some(Rating {
        stars,
        combo,
        version: map.version,
    })
}

#[cfg(test)]
pub(super) fn ratings(
    maps: &[Map],
    files: &[super::Asset],
    out: &mut Output,
    cancelled: &dyn Fn() -> bool,
) -> BTreeMap<usize, Rating> {
    let mut results = BTreeMap::new();
    for m in maps {
        if cancelled() || out.truncated {
            break;
        }
        if let Some(file) = files.iter().find(|a| a.name == m.file)
            && let Some(data) = file.bytes.as_deref()
            && let Some(result) = rating(m, data, &mut |_, _, calculate| calculate())
        {
            out.stars.insert(m.index, result.stars);
            results.insert(m.index, result);
        }
    }
    results
}

pub(super) fn run(
    maps: &[Map],
    ratings: &BTreeMap<usize, Rating>,
    out: &mut Output,
    cancelled: &dyn Fn() -> bool,
) {
    let mut all = BTreeMap::new();
    let mut total_budget = MAX_EVENTS * 2;
    for m in maps {
        if cancelled() || out.truncated {
            return;
        }
        let id = Some(m.index);
        if m.objects.is_empty() {
            out.ran(SCORE, id);
            out.ran(SNAP, id);
            continue;
        }
        let rating = ratings.get(&m.index);
        if let Some(rating) = rating {
            out.ran(SCORE, id);
            if rating.combo > u32::from(u16::MAX) {
                out.issue(SCORE,id,Level::Problem,None,format!("The maximum combo of {} exceeds stable’s limit of 65,535. Confirm the lazer-only flag before nomination.",rating.combo));
            }
            if m.mode != 3 {
                match legacy::maximum(m,rating) {
                    Some(v) if v>i64::from(i32::MAX)=>out.issue(SCORE,id,Level::Problem,None,format!("A perfect HDHRDTFL play scores {v}, above stable’s ScoreV1 limit of 2,147,483,647. Confirm the lazer-only flag before nomination.")),
                    None=>out.skip(SCORE,id,"The score simulation could not reproduce the decoded maximum combo."),
                    _=>{}
                }
            }
        } else {
            out.skip(SCORE,id,"Difficulty attributes are unavailable for this incomplete, oversized or unsupported difficulty.");
        }
        let Some(edges) = edges(m, total_budget) else {
            out.skip(
                SNAP,
                id,
                "Timing or the budget for slider and note edges is unavailable.",
            );
            continue;
        };
        out.ran(SNAP, id);
        total_budget -= edges.len();
        rare_divisors(m, &edges, out);
        all.insert(m.index, edges);
    }
    let mut comparisons = 4_000_000usize;
    for m in maps {
        if cancelled() || out.truncated {
            return;
        }
        let Some(edges) = all.get(&m.index) else {
            continue;
        };
        let mut resolved = vec![false; edges.len()];
        for other in maps
            .iter()
            .filter(|n| m.mode == n.mode && m.index != n.index && !n.objects.is_empty())
        {
            if cancelled() || out.truncated {
                return;
            }
            let (Some(stars), Some(higher), Some(target)) = (
                out.stars.get(&m.index),
                out.stars.get(&other.index),
                all.get(&other.index),
            ) else {
                out.skip(SNAP,Some(m.index),"Rare divisors were checked. Star ratings or edge times are unavailable for a comparison.");
                continue;
            };
            if higher <= stars {
                continue;
            }
            if !compare(
                m,
                edges,
                other,
                target,
                &mut resolved,
                &mut comparisons,
                out,
            ) {
                out.skip(
                    SNAP,
                    Some(m.index),
                    "Rare divisors were checked. The spread exceeds the edge comparison budget.",
                );
                break;
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Edge {
    time: f64,
    divisor: u8,
    snapped: bool,
}

fn edges(m: &Map, budget: usize) -> Option<Vec<Edge>> {
    let mut list = Vec::with_capacity(m.objects.len().min(budget));
    for o in &m.objects {
        let n = if o.kind & 2 != 0 {
            o.repeats
        } else {
            u32::from(o.kind & (8 | 128) != 0)
        };
        if list.len() + n as usize + 1 > budget.min(MAX_EVENTS) {
            return None;
        }
        let span = if o.kind & 2 != 0 {
            o.span
        } else {
            o.end - o.time
        };
        for i in 0..=n {
            let time = o.time + span * f64::from(i);
            let red = m.red_at(time)?;
            list.push(Edge {
                time,
                divisor: lowest(red, time),
                snapped: crate::timing::snap_error(red, time) < 2.,
            });
        }
    }
    list.sort_by(|a, b| a.time.total_cmp(&b.time));
    Some(list)
}

fn lowest(red: &Point, time: f64) -> u8 {
    let offset = (time - red.time) / red.beat;
    let beat = offset.floor();
    let fraction = offset - beat;
    let grid = |d: u8| {
        let n = f64::from(d);
        red.time + (beat * n + (fraction * n).round_ties_even()) * red.beat / n
    };
    let mut minimum = f64::INFINITY;
    let mut closest = 0.;
    for d in DIVISORS {
        let point = grid(d);
        let error = (time - point.trunc()).abs();
        if error < minimum {
            minimum = error;
            closest = point;
        }
    }
    if minimum > 2. {
        return 0;
    }
    DIVISORS
        .into_iter()
        .find(|&d| (grid(d) - closest).abs() < 0.01)
        .unwrap_or(0)
}

fn rare_divisors(m: &Map, edges: &[Edge], out: &mut Output) {
    let mut counts = [0usize; 17];
    let mut first = [None; 17];
    for e in edges.iter().filter(|e| e.divisor != 0) {
        let i = usize::from(e.divisor);
        counts[i] += 1;
        if e.snapped {
            first[i].get_or_insert(e.time);
        }
    }
    let total = counts.iter().sum::<usize>();
    for d in DIVISORS {
        let i = usize::from(d);
        let Some(time) = first[i] else { continue };
        let count = counts[i];
        let level = if count <= 3 || 200 * count < total {
            Level::Warning
        } else if count <= 7 || 20 * count < total {
            Level::Minor
        } else {
            continue;
        };
        let index = out.issues.len();
        out.issue(SNAP,Some(m.index),level,Some(time),format!("Only {count} of {total} snapped edges use 1/{d}. Check that the rhythm fits the music."));
        if let Some(issue) = out.issues.get_mut(index) {
            let mut previous = None;
            for e in edges.iter().filter(|e| e.divisor == d && e.snapped) {
                let t = e.time.trunc() as i64;
                if previous == Some(t) {
                    continue;
                }
                previous = Some(t);
                issue
                    .evidence
                    .push([format!("{t} ms"), format!("1/{d}"), "Rare snap".into()]);
                if issue.evidence.len() >= 8 {
                    break;
                }
            }
        }
    }
}

fn matched(edges: &[Edge], time: f64) -> bool {
    let i = edges.partition_point(|e| e.time <= time - 3.);
    edges.get(i).is_some_and(|e| e.time < time + 3.)
}

fn divisor_window(divisor: u8, beat: f64) -> f64 {
    let index = DIVISORS.partition_point(|&n| n < divisor);
    beat / f64::from(DIVISORS[(index + 2).min(DIVISORS.len() - 1)]) - 2.
}

fn compare(
    m: &Map,
    edges: &[Edge],
    other: &Map,
    target: &[Edge],
    resolved: &mut [bool],
    budget: &mut usize,
    out: &mut Output,
) -> bool {
    let Some(rest) = budget.checked_sub(edges.len() + target.len()) else {
        return false;
    };
    *budget = rest;
    let missing: Vec<_> = target
        .iter()
        .copied()
        .filter(|e| !matched(edges, e.time))
        .collect();
    if missing.is_empty() {
        return true;
    }
    for (i, e) in edges.iter().enumerate() {
        if resolved[i] || i > 0 && edges[i - 1].time == e.time || matched(target, e.time) {
            continue;
        }
        let Some(red) = other.red_at(e.time) else {
            continue;
        };
        let a = lowest(red, e.time).max(2);
        let start = missing.partition_point(|x| x.time < e.time - red.beat);
        let mut best = None;
        let mut nearest = f64::INFINITY;
        for &candidate in &missing[start..] {
            if candidate.time >= e.time + red.beat {
                break;
            }
            let Some(rest) = budget.checked_sub(1) else {
                return false;
            };
            *budget = rest;
            let distance = (candidate.time - e.time).abs();
            if distance <= 3. || distance >= nearest || distance >= red.beat {
                continue;
            }
            let b = candidate.divisor.max(2);
            if a >= b && (a.is_multiple_of(3) || !b.is_multiple_of(3)) {
                continue;
            }
            let window = divisor_window(a, red.beat).max(divisor_window(b, red.beat));
            if distance < window {
                best = Some(candidate);
                nearest = distance;
            }
        }
        if let Some(candidate) = best {
            resolved[i] = true;
            if e.divisor == 0 || candidate.divisor == 0 {
                continue;
            }
            let index = out.issues.len();
            let name = other.get("Version");
            out.issue(SNAP,Some(m.index),Level::Minor,Some(e.time),format!("This 1/{} edge is close to a 1/{} edge in {name} at {:.0} ms. Compare the two rhythms.",e.divisor,candidate.divisor,candidate.time.trunc()));
            if let Some(issue) = out.issues.get_mut(index) {
                for (beatmap, edge) in [(m, e), (other, &candidate)] {
                    let title = beatmap.get("Version");
                    issue.evidence.push([
                        title[..title.floor_char_boundary(96)].into(),
                        format!("{:.0} ms", edge.time.trunc()),
                        format!("1/{}", edge.divisor),
                    ]);
                }
            }
        }
    }
    true
}
