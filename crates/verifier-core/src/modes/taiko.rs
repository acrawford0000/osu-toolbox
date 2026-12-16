use super::{Asset, Level, Map, Object, Output, mark};
use std::collections::BTreeMap;

const FINISH: &str = "CheckUnrankableFinishers";
const PATTERN: &str = "CheckPatternLength";
const SNAP: &str = "CheckSmallestSnap";
const REST: &str = "CheckRestMoments";
const SPINNER: &str = "CheckSpinnerReadability";
const BACKGROUND: &str = "CheckBgOffsetIssues";
const CLOSE: &str = "CheckCloseBarlines";
const LAST: &str = "CheckLastNoteHidingBarline";
const CHANGE: &str = "CheckBarlineUnaffectedBySv";
const SPEED: &str = "CheckLowDiffScrollSpeed";
const FLASH: &str = "CheckKiaiFlash";
const KIAI: &str = "CheckKiaiConsistency";
const OMIT: &str = "CheckInconsistentBarLines";
const PROGRESSION: &str = "CheckBaseSvProgression";

pub(super) fn run(maps: &[&Map], files: &[Asset], out: &mut Output, cancelled: &dyn Fn() -> bool) {
    let kantan = maps.iter().any(|m| m.tier == 1);
    let mut toggles = BTreeMap::<Vec<u64>, Vec<&str>>::new();
    for &m in maps {
        if cancelled() || out.truncated {
            return;
        }
        let id = Some(m.index);
        mark(m, out, &[CLOSE, FLASH, LAST, CHANGE]);
        signed_barlines(m, out);
        if m.tier == 0 {
            super::missing_tier(m, out, &[FINISH, PATTERN, SNAP, REST, SPINNER, SPEED]);
        }
        let mut kiai = false;
        let times: Vec<_> = m
            .timing
            .iter()
            .filter(|p| {
                let active = p.effects & 1 != 0;
                let changed = active != kiai;
                kiai = active;
                changed
            })
            .map(|p| p.time)
            .collect();
        for pair in times.windows(2) {
            let Some(red) = m.red_at(pair[0]) else {
                continue;
            };
            let beat = normalized(red.beat);
            let gap = pair[1] - pair[0];
            if gap <= (beat / 2.0).ceil() {
                let level = if gap <= (beat / 3.0).ceil() {
                    Level::Warning
                } else {
                    Level::Minor
                };
                out.issue(
                    FLASH,
                    id,
                    level,
                    Some(pair[0]),
                    format!("Kiai toggles again after only {gap:.1} ms."),
                );
            }
        }
        if maps.len() > 1 {
            out.ran(OMIT, id);
            out.ran(KIAI, None);
            toggles
                .entry(times.iter().map(|v| v.to_bits()).collect())
                .or_default()
                .push(m.get("Version"));
            if m.index != maps[0].index {
                compare_barlines(maps[0], m, out);
            }
        }
        barlines(m, out);
        if matches!(m.tier, 1 | 2) {
            scroll(m, out);
        }
        if (1..=4).contains(&m.tier) {
            patterns(m, kantan, out);
            rests(m, out);
        }
        if (1..=5).contains(&m.tier) {
            out.ran(SPINNER, id);
            for pair in m.objects.windows(2).filter(|w| w[1].kind & 8 != 0) {
                let Some(red) = m.red_at(pair[0].time) else {
                    continue;
                };
                let min = normalized(red.beat) / if m.tier <= 3 { 2.0 } else { 4.0 };
                let start = if pair[0].kind & 2 != 0 {
                    pair[0].end
                } else {
                    pair[0].time
                };
                if pair[1].time - start < min {
                    out.issue(
                        SPINNER,
                        id,
                        Level::Minor,
                        Some(pair[0].time),
                        format!("Leave at least {min:.1} ms to read the following spinner."),
                    );
                }
            }
        }
        if m.tier > 0 {
            finishers(m, out);
        }
    }
    if toggles.len() > 1 {
        for names in toggles.into_values() {
            out.issue(
                KIAI,
                None,
                Level::Minor,
                None,
                format!("Kiai starts or ends at different times in {} compared with the other taiko difficulties.",names.join(", ")),
            );
        }
    }
    progression(maps, out);
    backgrounds(maps, files, out);
}

fn normalized(mut beat: f64) -> f64 {
    if !beat.is_finite() || beat <= 0.0 {
        return 0.0;
    }
    while beat <= 60_000. / 270. {
        beat *= 2.;
    }
    while beat >= 60_000. / 110. {
        beat /= 2.;
    }
    while beat >= 60_000. / 130. {
        beat /= 1.5;
    }
    beat
}

fn finishers(m: &Map, out: &mut Output) {
    let id = Some(m.index);
    out.ran(FINISH, id);
    for (i, o) in m.objects.iter().enumerate() {
        if o.kind & 1 == 0 || o.sound & 4 == 0 {
            continue;
        }
        let Some(red) = m.red_at(o.time) else {
            continue;
        };
        let prev = i
            .checked_sub(1)
            .map(|j| &m.objects[j])
            .filter(|p| p.kind & 1 != 0);
        let next = m.objects.get(i + 1).filter(|p| p.kind & 1 != 0);
        let before = prev.map_or(f64::INFINITY, |p| o.time - p.time);
        let after = next.map_or(f64::INFINITY, |p| p.time - o.time);
        let gap = before.min(after) - 2.;
        let beat = normalized(red.beat);
        let same = |p: &Object| (p.sound & 10 == 0) == (o.sound & 10 == 0);
        let mono_before = before <= after && prev.is_some_and(same);
        let not_last = after <= before && next.is_some();
        let level = match m.tier {
            1 if gap <= beat / 2. => Level::Problem,
            2 if gap <= beat / 3. => Level::Problem,
            3 if gap <= beat / 4. => Level::Problem,
            3 if gap <= beat / 3. => Level::Warning,
            4 if gap <= beat / 6. || gap <= beat / 4. && (mono_before || not_last) => {
                Level::Problem
            }
            5 | 6 if gap <= beat / 3. && (mono_before || not_last) => Level::Warning,
            _ => continue,
        };
        out.issue(FINISH,id,level,Some(o.time),format!("Review this finisher in a pattern with {:.1} ms spacing. Check colour changes and the final note.",gap+2.));
    }
}

fn patterns(m: &Map, kantan: bool, out: &mut Output) {
    let id = Some(m.index);
    mark(m, out, &[PATTERN, SNAP]);
    let limits: &[(u8, usize)] = match m.tier {
        1 => &[(1, 7), (2, 2)],
        2 if kantan => &[(2, 7), (3, 2)],
        2 => &[(2, 5), (3, 2)],
        3 => &[(4, 5), (6, 4)],
        _ => &[(4, 9), (6, 4), (8, 2)],
    };
    let circles: Vec<_> = m.objects.iter().filter(|o| o.kind & 1 != 0).collect();
    let mut short = None;
    let divisor = match m.tier {
        1 => 2.,
        2 => 3.,
        _ => 6.,
    };
    for pair in circles.windows(2) {
        let Some(red) = m.red_at(pair[0].time) else {
            return;
        };
        if pair[1].time - pair[0].time < normalized(red.beat) / divisor {
            short.get_or_insert(pair[0].time);
        } else if let Some(start) = short.take() {
            out.issue(
                SNAP,
                id,
                Level::Warning,
                Some(start),
                format!("This pattern uses gaps shorter than 1/{divisor} of a normalized beat."),
            );
        }
    }
    for &(divisor, limit) in limits {
        let mut start = 0;
        for (i, note) in circles.iter().enumerate() {
            let Some(red) = m.red_at(note.time) else {
                return;
            };
            let max_gap = normalized(red.beat) / f64::from(divisor) + 2.;
            if circles
                .get(i + 1)
                .is_some_and(|next| next.time - note.end <= max_gap)
            {
                continue;
            }
            let count = i + 1 - start;
            if count >= limit {
                let level = if count > limit {
                    Level::Warning
                } else {
                    Level::Minor
                };
                out.issue(PATTERN,id,level,Some(circles[start].time),format!("The 1/{divisor} pattern ending at {} ms has {count} notes. The guideline is {limit}.",note.time));
            }
            start = i + 1;
        }
    }
}

fn rests(m: &Map, out: &mut Output) {
    let id = Some(m.index);
    out.ran(REST, id);
    let (minor, warning) = if m.tier == 4 { (20., 32.) } else { (36., 44.) };
    let length = [3., 2., 1.5, 1.][usize::from(m.tier - 1)];
    let mut start = None;
    for (i, note) in m.objects.iter().enumerate() {
        let Some(red) = m.red_at(note.time) else {
            continue;
        };
        let beat = normalized(red.beat);
        let adequate = |range: &[Object], duration: f64| {
            range
                .windows(2)
                .all(|pair| pair[1].time - pair[0].end + 2. >= duration)
        };
        let previous = |n| &m.objects[i.saturating_sub(n)..=i];
        let following = |n: usize| &m.objects[i..(i + n + 1).min(m.objects.len())];
        if adequate(previous(1), length * beat) || m.tier == 3 && adequate(previous(3), beat) {
            start = Some(note.time);
        }
        if (adequate(following(1), length * beat) || m.tier == 3 && adequate(following(3), beat))
            && let Some(begin) = start.take()
        {
            let beats = ((note.end - begin + 2.) / red.beat).floor();
            if beats > minor {
                let level = if beats > warning {
                    Level::Warning
                } else {
                    Level::Minor
                };
                out.issue(REST,id,level,Some(begin),format!("This section lasts {beats} beats without a sufficient rest. Consider leaving {length} beats free."));
            }
        }
    }
}

fn compare_barlines(reference: &Map, m: &Map, out: &mut Output) {
    for p in reference.timing.iter().filter(|p| p.red) {
        let i = m
            .red_indices
            .partition_point(|&j| m.timing[j].time <= p.time - 1.);
        if let Some(&j) = m.red_indices.get(i) {
            let other = &m.timing[j];
            if (other.time - p.time).abs() < 1. && (p.effects ^ other.effects) & 8 != 0 {
                out.issue(
                    OMIT,
                    Some(m.index),
                    Level::Problem,
                    Some(p.time),
                    "The omit-first-barline flag differs from the first taiko difficulty.",
                );
            }
        }
    }
}

// Only these two checks use Mapset Verifier v2.3.0-beta.1. In 2.2 the
// helper discarded the offset sign. The corrected checks need to tell
// early tails from late SV changes. Keep the rest of taiko on 2.2.
const ROUNDING: f64 = 1e-9;

fn bar_offsets(m: &Map, time: f64) -> (f64, f64) {
    let Some(red) = m.red_at(time) else {
        return (0., 0.);
    };
    let bar = red.beat * f64::from(red.meter);
    let previous = (time - red.time) % bar;
    let next_index = m.red_indices.partition_point(|&i| m.timing[i].time <= time);
    let mut next = previous - bar;
    if let Some(&i) = m.red_indices.get(next_index) {
        // A later red line can start a measure before the implicit bar.
        next = next.max(time - m.timing[i].time);
    }
    (previous, next)
}

// Taiko honours hand-written velocities outside the editor's 0.1x–10x range.
fn taiko_sv(point: &crate::Point) -> f64 {
    if !point.red && point.beat < 0. {
        -100. / point.beat
    } else {
        1.
    }
}

fn final_tail(m: &Map, last: &Object) -> f64 {
    if last.kind & 2 == 0 {
        return last.end;
    }
    // For this check v2.3 computes a drumroll's end with the velocity
    // active at its integer start, then adds the signed practical unsnap.
    let i = m.timing.partition_point(|p| p.time.floor() <= last.time);
    let sv = taiko_sv(&m.timing[i.saturating_sub(1)]);
    let speed = 100. * sv * m.slider_multiplier / m.beat_at(last.time);
    let tail = last.time + f64::from(last.length as f32) / speed * f64::from(last.repeats);
    let Some(red) = m.red_at(tail) else {
        return last.end;
    };
    let position = (tail - red.time) / red.beat;
    let beat = position.floor() as f32;
    let fraction = (position - f64::from(beat)) * red.beat / red.beat;
    let error = [16., 12., 9., 7., 5.]
        .into_iter()
        .map(|d| {
            let tick = f64::from(beat * d as f32) + (fraction * d).round_ties_even();
            tail - (red.time + tick * red.beat / d).trunc()
        })
        .min_by(|a, b| a.abs().total_cmp(&b.abs()))
        .unwrap_or_default();
    tail + error
}

fn velocity_changes(m: &Map) -> Vec<f64> {
    // Match the parser's MathNet comparisons for coincident offsets
    // (default double precision) and velocity (six decimal places).
    let mut previous: Option<f64> = None;
    m.timing
        .chunk_by(|a, b| (a.time - b.time).abs() < 5. * f64::EPSILON)
        .filter_map(|group| {
            let line = group.last()?;
            let speed = taiko_sv(line);
            let old = previous.replace(speed)?;
            ((speed - old).abs() >= 0.5e-6).then_some(line.time)
        })
        .collect()
}

fn signed_barlines(m: &Map, out: &mut Output) {
    if m.red_indices.is_empty() {
        return;
    }
    let id = Some(m.index);
    if let Some(last) = m.objects.last() {
        let tail = final_tail(m, last);
        let (_, next) = bar_offsets(m, tail);
        if next > -1. && next <= -1. + ROUNDING {
            out.issue(
                LAST,
                id,
                Level::Warning,
                Some(tail),
                "2.3 beta 1 · A rounding error may hide the final barline. Check it in the editor.",
            );
        } else if next > -2. && next <= -1. {
            let (level, object) = if last.kind & 1 != 0 {
                (Level::Problem, "note")
            } else {
                (Level::Minor, "spinner or drumroll end")
            };
            out.issue(
                LAST,
                id,
                level,
                Some(tail),
                format!("2.3 beta 1 · The final {object} is 1 ms early and hides its barline."),
            );
        }
    }
    // The last line at each offset controls SV. Retain even very small
    // changes for identifying a barline with its own SV (within 1 ms).
    let changes = velocity_changes(m);
    let effective_bpm = |time: f64| {
        let i = m.timing.partition_point(|p| p.time <= time);
        taiko_sv(&m.timing[i.saturating_sub(1)]) * (60_000. / m.beat_at(time))
    };
    for &time in &changes {
        if (effective_bpm(time) - effective_bpm(time - 1.)).abs() <= 1. {
            continue;
        }
        let (previous, next) = bar_offsets(m, time);
        let offset = if previous.abs() < next.abs() {
            previous
        } else {
            next
        };
        let bar = time - offset;
        if offset < 0. && offset > -ROUNDING {
            out.issue(
                CHANGE,
                id,
                Level::Warning,
                Some(bar),
                "2.3 beta 1 · A rounding error may change the barline speed. Check it in the editor.",
            );
        } else if offset > 0. && offset <= 5. {
            let i = changes.partition_point(|&t| t <= bar);
            if i > 0 && bar - changes[i - 1] < 1. {
                continue;
            }
            let ms = format!("{offset:.2}");
            let ms = ms.trim_end_matches('0').trim_end_matches('.');
            out.issue(
                CHANGE,
                id,
                Level::Warning,
                Some(bar),
                format!(
                    "2.3 beta 1 · The barline is {ms} ms before a slider velocity change and keeps the previous speed."
                ),
            );
        }
    }
}

fn barlines(m: &Map, out: &mut Output) {
    let id = Some(m.index);
    for pair in m.red_indices.windows(2) {
        let (p, q) = (&m.timing[pair[0]], &m.timing[pair[1]]);
        let bar = p.beat * f64::from(p.meter);
        let gap = q.time - p.time;
        let offset = gap % bar;
        if q.effects & 8 != 0
            || p.effects & 8 != 0 && gap <= bar
            || bar - offset <= 2.
            || offset <= 1e-9
        {
            continue;
        }
        let level = if offset >= 0.5 && offset <= bar / 2. {
            Level::Problem
        } else {
            Level::Warning
        };
        out.issue(CLOSE,id,level,Some(q.time),format!("This barline is only {offset:.3} ms after the preceding barline. Check the measure length."));
    }
}

fn scroll(m: &Map, out: &mut Output) {
    let id = Some(m.index);
    out.ran(SPEED, id);
    let Some(last) = m.objects.last() else { return };
    let mut lengths = BTreeMap::new();
    let mut sections = Vec::new();
    for (i, p) in m.timing.iter().enumerate() {
        let end = m.timing.get(i + 1).map_or(last.end, |q| q.time);
        if end <= p.time {
            continue;
        }
        let Some(red) = m.red_at(p.time) else {
            continue;
        };
        let bar = red.beat * f64::from(red.meter);
        let offset = (p.time - red.time) % bar;
        let has_bar = (offset <= 2. || bar - offset <= 2.)
            && !(red.effects & 8 != 0 && red.time == p.time)
            || p.time + bar - offset < end;
        let j = m.objects.partition_point(|o| o.time < p.time);
        if !has_bar && !m.objects.get(j).is_some_and(|o| o.time < end) {
            continue;
        }
        let bpm = 60_000. / red.beat;
        let speed = bpm * p.sv();
        let entry = lengths
            .entry((speed * 100.).round_ties_even() as i64)
            .or_insert((0., i));
        entry.0 += end - p.time;
        sections.push((p, bpm, speed));
    }
    let Some((key, _)) = lengths
        .into_iter()
        .max_by(|(_, (a, i)), (_, (b, j))| a.total_cmp(b).then_with(|| j.cmp(i)))
    else {
        return;
    };
    let dominant = key as f64 / 100.;
    for (p, bpm, speed) in sections {
        if !p.red && (speed - dominant).abs() > 1. {
            out.issue(
                SPEED,
                id,
                Level::Warning,
                Some(p.time),
                format!(
                    "SV is {:.2}×. Use {:.2}× to maintain the prevailing scroll speed.",
                    p.sv(),
                    dominant / bpm
                ),
            );
        }
    }
}

fn progression(maps: &[&Map], out: &mut Output) {
    if maps.len() < 3 {
        return;
    }
    let mut sorted = maps.to_vec();
    sorted.sort_by(|a, b| {
        a.tier.cmp(&b.tier).then_with(|| {
            out.stars
                .get(&a.index)
                .copied()
                .unwrap_or_default()
                .total_cmp(&out.stars.get(&b.index).copied().unwrap_or_default())
        })
    });
    if sorted[0].tier == 0
        || sorted
            .windows(2)
            .any(|p| p[0].tier == p[1].tier && p.iter().any(|m| !out.stars.contains_key(&m.index)))
    {
        for m in maps {
            out.skip(
                PROGRESSION,
                Some(m.index),
                "Distinct tiers or star ratings are needed to order the taiko spread.",
            );
        }
        return;
    }
    for m in maps {
        out.ran(PROGRESSION, Some(m.index));
    }
    let value = |m: &Map| (m.slider_multiplier * 100.).round() / 100.;
    let delta = |p: &[&Map]| value(p[1]) - value(p[0]);
    let ascending = sorted.windows(2).filter(|p| delta(p) < 0.).count()
        <= sorted.windows(2).filter(|p| delta(p) > 0.).count();
    for p in sorted.windows(2) {
        if ascending && delta(p) < 0. || !ascending && delta(p) > 0. {
            out.issue(
                PROGRESSION,
                Some(p[1].index),
                Level::Warning,
                None,
                format!(
                    "Base SV changes from {:.2}× to {:.2}× against the progression of this spread.",
                    value(p[0]),
                    value(p[1])
                ),
            );
        }
    }
}

fn backgrounds(maps: &[&Map], files: &[Asset], out: &mut Output) {
    let mut offsets = BTreeMap::<String, BTreeMap<(i32, i32), Vec<&str>>>::new();
    let mut sizes = BTreeMap::new();
    for file in files {
        sizes.insert(file.name.replace('\\', "/").to_ascii_lowercase(), file);
    }
    let mut decoded = BTreeMap::new();
    for m in maps {
        let id = Some(m.index);
        out.ran(BACKGROUND, id);
        for line in &m.events {
            let Some((kind, rest)) = line.split_once(',') else {
                continue;
            };
            if !matches!(kind.trim(), "0" | "Background") {
                continue;
            }
            let Some((_, rest)) = rest.split_once(',') else {
                continue;
            };
            let Some((coords, path)) = rest
                .rsplit_once(',')
                .and_then(|(s, y)| s.rsplit_once(',').map(|(p, x)| ((x, y), p)))
            else {
                continue;
            };
            let (Ok(x), Ok(y)) = (
                coords.0.trim().parse::<i32>(),
                coords.1.trim().parse::<i32>(),
            ) else {
                continue;
            };
            let name = path
                .trim()
                .trim_matches('"')
                .replace('\\', "/")
                .to_ascii_lowercase();
            if x != 0 {
                out.issue(
                    BACKGROUND,
                    id,
                    Level::Warning,
                    None,
                    format!("{name} has a horizontal offset of {x} px. Check for exposed edges."),
                );
            }
            if y != 0 {
                let size = decoded.entry(name.clone()).or_insert_with(|| {
                    sizes
                        .get(&name)?
                        .bytes
                        .as_deref()
                        .and_then(|b| imagesize::blob_size(b).ok())
                });
                if let Some(size) = size.as_ref().filter(|s| s.width > 0 && s.height > 0) {
                    let ratio = size.height as f64 / size.width as f64;
                    let high = (1360. / 3. * ratio - 140.).floor();
                    let low = -(1264. / 3. * ratio - 101.).floor();
                    if y > 0 && f64::from(y) >= high || y < 0 && f64::from(y) < low {
                        out.issue(BACKGROUND,id,Level::Warning,None,format!("The vertical offset of {y} px for {name} may expose the playfield edge."));
                    }
                } else {
                    out.skip(
                        BACKGROUND,
                        id,
                        "Background dimensions are unavailable for vertical offset checks.",
                    );
                }
            }
            offsets
                .entry(name)
                .or_default()
                .entry((x, y))
                .or_default()
                .push(m.get("Version"));
        }
    }
    for (name, positions) in offsets.into_iter().filter(|(_, group)| group.len() > 1) {
        for ((x, y), difficulties) in positions {
            out.issue(
                BACKGROUND,
                None,
                Level::Warning,
                None,
                format!(
                    "{name} uses ({x}, {y}) in {}. Other taiko difficulties use different offsets.",
                    difficulties.join(", ")
                ),
            );
        }
    }
}
