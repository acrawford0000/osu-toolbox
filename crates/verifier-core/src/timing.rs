//! Checks shared between rulesets. Source order matters for simultaneous points.
use crate::{
    Asset,
    Level::{Minor, Problem, Warning},
    Map, Object, Output, Point,
};

const CONFLICT: &str = "CheckConcurrentLines";
pub(crate) fn snap_error(line: &Point, t: f64) -> f64 {
    practical_unsnap(line, t).abs()
}
pub(crate) fn practical_unsnap(line: &Point, t: f64) -> f64 {
    let position = (t - line.time) / line.beat;
    let beat = f64::from(position.floor() as f32);
    let fraction = (position - beat) * line.beat / line.beat;
    [16., 12., 9., 7., 5.]
        .into_iter()
        .map(|d| {
            let tick = beat * d + (fraction * d).round_ties_even();
            t - (line.time + tick * line.beat / d).trunc()
        })
        .fold(f64::INFINITY, |best, delta| {
            if delta.abs() < best.abs() {
                delta
            } else {
                best
            }
        })
}
fn settings_differ(a: &Point, b: &Point) -> bool {
    a.volume != b.volume
        || a.sample != b.sample
        || a.index != b.index
        || (a.effects ^ b.effects) & 1 != 0
}

fn timing(m: &Map, out: &mut Output) {
    let id = Some(m.index);
    for check in [
        CONFLICT,
        "CheckFirstLine",
        "CheckInvalidVolume",
        "CheckKiaiUnsnap",
        "CheckUnusedLines",
    ] {
        out.ran(check, id)
    }
    let Some(first) = m.timing.first() else {
        out.issue(
            "CheckFirstLine",
            id,
            Problem,
            None,
            "Add an uninherited timing point before the first object.",
        );
        return;
    };
    if !first.red || first.effects & 1 != 0 {
        out.issue(
            "CheckFirstLine",
            id,
            Problem,
            Some(first.time),
            if !first.red {
                "The first timing point is inherited. Set the BPM first."
            } else {
                "Kiai is enabled at the first timing point."
            },
        );
    }
    let mut kiai_started = false;
    for (i, p) in m.timing.iter().enumerate() {
        if !(5..=100).contains(&p.volume) {
            out.issue(
                "CheckInvalidVolume",
                id,
                Problem,
                Some(p.time),
                format!("Line {} sets volume to {}%. Use 5–100%.", p.line, p.volume),
            );
        }
        if i == 0 {
            continue;
        }
        let prev = &m.timing[i - 1];
        if (prev.time - p.time).abs() < 1.11e-15 {
            let same = prev.red == p.red;
            if same || settings_differ(prev, p) {
                let msg = if same {
                    format!(
                        "Two {} timing points coincide. Combine the effects that should remain.",
                        if p.red { "uninherited" } else { "inherited" }
                    )
                } else {
                    "The red and green points disagree on kiai, volume or sample settings.".into()
                };
                let index = out.issues.len();
                out.issue(
                    CONFLICT,
                    id,
                    if same { Problem } else { Minor },
                    Some(p.time),
                    msg,
                );
                if let Some(issue) = out.issues.get_mut(index) {
                    issue.evidence = [prev, p]
                        .map(|pt| {
                            [
                                format!("Line {}", pt.line),
                                if pt.red {
                                    format!("{:.2} BPM", 60000. / pt.beat)
                                } else {
                                    format!("{:.2}× SV", pt.sv())
                                },
                                format!(
                                    "{}% · bank {} · #{}{}",
                                    pt.volume,
                                    pt.sample,
                                    pt.index,
                                    if pt.effects & 1 == 1 { " · Kiai" } else { "" }
                                ),
                            ]
                        })
                        .into()
                }
            }
        }
        if (prev.effects ^ p.effects) & 1 != 0
            && let Some(line) = m.red_at(p.time)
        {
            let delta = snap_error(line, p.time);
            let start = p.effects & 1 != 0;
            let paired = start || kiai_started;
            kiai_started = start;
            if paired && delta >= 1. {
                let level = if start && delta >= if m.mode == 1 { 5. } else { 10. } {
                    Warning
                } else {
                    Minor
                };
                out.issue(
                    "CheckKiaiUnsnap",
                    id,
                    level,
                    Some(p.time),
                    format!(
                        "Kiai {} {:.1} ms off the beat grid.",
                        if start { "starts" } else { "ends" },
                        delta
                    ),
                );
            }
        }
    }
    unused(m, out);
}
// Index section coverage once. A change to samples can affect a sounding
// slider body or a sample picked a few milliseconds ahead of its object.
fn unused(m: &Map, out: &mut Output) {
    let id = Some(m.index);
    let mut sliders = Vec::new();
    let mut samples = std::collections::BTreeSet::new();
    for o in &m.objects {
        if o.kind & 2 != 0 {
            sliders.push(o.time)
        }
        for t in [o.time, o.end] {
            let ix = m
                .timing
                .partition_point(|p| p.time < t + 5.)
                .saturating_sub(1);
            samples.insert(ix);
        }
    }
    let mut cursor = 0;
    let mut active_until = f64::NEG_INFINITY;
    for (i, p) in m.timing.iter().enumerate().skip(1) {
        let prev = &m.timing[i - 1];
        let end = m.timing.get(i + 1).map_or(f64::INFINITY, |x| x.time);
        while let Some(o) = m.objects.get(cursor).filter(|o| o.time < end) {
            if m.mode != 2 || o.kind & 8 != 0 {
                active_until = active_until.max(o.end)
            }
            cursor += 1;
        }
        let change = (p.sv() - prev.sv()).abs() > 1e-12;
        let sound = prev.volume != p.volume || prev.sample != p.sample || prev.index != p.index;
        let slider = sliders
            .get(sliders.partition_point(|&s| s < p.time))
            .is_some_and(|&s| s < end);
        let used = (p.effects ^ prev.effects) & 1 != 0
            || (change && (slider || matches!(m.mode, 1 | 3)))
            || (sound && (samples.contains(&i) || active_until >= p.time));
        if !p.red {
            if !used {
                let why = match (change, sound) {
                    (true, true) => "Changes to velocity and samples do not affect any objects.",
                    (true, false) => "This velocity change affects no objects.",
                    (false, true) => "This sample change affects no objects.",
                    _ => "This inherited point repeats the previous velocity and sample settings.",
                };
                out.issue("CheckUnusedLines", id, Minor, Some(p.time), why)
            }
            continue;
        }
        let Some(base) = m.red_at(p.time - 1.) else {
            continue;
        };
        if base.meter != p.meter || (base.beat - p.beat).abs() > 1e-12 {
            continue;
        }
        let period = base.beat * f64::from(base.meter);
        let gap = p.time - base.time;
        let distance = |period: f64| (gap - (gap / period).round() * period).abs();
        if distance(period) > 1. {
            continue;
        }
        let bar = m.mode != 2
            && (p.effects & 8 != 0 || base.effects & 8 != 0 && distance(period) > 1e-10);
        if bar && m.mode != 0 {
            continue;
        }
        let warning = bar || distance(4. * period) > 1.;
        let reason = if used {
            "An inherited point can apply these changes without repeating the tempo."
        } else {
            "This red point repeats the same tempo and downbeat."
        };
        out.issue(
            "CheckUnusedLines",
            id,
            if warning { Warning } else { Problem },
            Some(p.time),
            if warning {
                format!("{reason} Review the barline or Nightcore cymbal reset.")
            } else {
                reason.into()
            },
        );
    }
}

fn edge(m: &Map, o: &Object, t: f64, out: &mut Output) {
    let Some(line) = m.red_at(t) else { return };
    let id = Some(m.index);
    let next = m
        .red_indices
        .get(m.red_indices.partition_point(|&i| m.timing[i].time <= t))
        .map(|&i| &m.timing[i]);
    let off = snap_error(line, t);
    if off >= 1. {
        if o.kind & 2 != 0
            && t == o.end
            && next.is_some_and(|p| p.time - t <= 2. && snap_error(p, t) < 2.)
        {
            return;
        }
        out.issue(
            "CheckUnsnaps",
            id,
            if off >= 2. { Problem } else { Minor },
            Some(t),
            format!(
                "Object {} {} is {off:.2} ms off the nearest snap.",
                o.number,
                if t == o.time { "head" } else { "edge" }
            ),
        );
    }
    if let Some(p) = next
        && p.time - t <= (line.beat / 8.).max(50.)
        && off < 2.
        && snap_error(p, t) >= 2.
    {
        out.issue(
            "CheckRedLineSnapping",
            id,
            Warning,
            Some(t),
            format!(
                "Object {} is on the current grid but off the upcoming red point’s grid.",
                o.number
            ),
        )
    }
}
fn column(o: &Object, k: f64) -> f64 {
    (o.x * k / 512.).floor().clamp(0., (k - 1.).max(0.))
}
fn objects(m: &Map, out: &mut Output) {
    let id = Some(m.index);
    for check in [
        "CheckConcurrent",
        "CheckAbnormalNodes",
        "CheckInvisibleSlider",
        "CheckUnsnaps",
        "CheckRedLineSnapping",
    ] {
        out.ran(check, id)
    }
    if m.mode != 3 {
        out.ran("CheckBeforeLine", id)
    }
    for &(line, time, reason) in &m.invalid_sliders {
        out.issue(
            "CheckInvisibleSlider",
            id,
            Problem,
            Some(time),
            format!("Slider on line {line} has {reason}."),
        );
    }
    let mut budget = 500_000usize;
    for (i, o) in m.objects.iter().enumerate() {
        let slider = o.kind & 2 != 0;
        if slider && o.anchors.len() + 1 > (10. * o.length.sqrt()) as usize {
            out.issue(
                "CheckAbnormalNodes",
                id,
                Warning,
                Some(o.time),
                format!(
                    "Slider {} has an unusually high number of control points.",
                    o.number
                ),
            )
        }
        for other in &m.objects[i + 1..] {
            let diff = other.time - o.end;
            if diff > 30. {
                break;
            }
            if budget == 0 {
                out.skip("CheckConcurrent", id, "Overlap comparison budget reached.");
                break;
            }
            budget -= 1;
            if m.mode == 3 && column(o, m.cs) != column(other, m.cs) {
                continue;
            }
            if diff <= 0. || m.mode == 3 || (diff <= 10. && other.kind & 8 == 0) {
                out.issue(
                    "CheckConcurrent",
                    id,
                    Problem,
                    Some(o.time),
                    format!(
                        "Objects {} and {} {} ({diff:.1} ms apart).",
                        o.number,
                        other.number,
                        if diff <= 0. {
                            "overlap"
                        } else {
                            "are too close"
                        }
                    ),
                )
            }
        }
        let k = m.timing.partition_point(|p| p.time <= o.time);
        if m.mode != 3
            && (slider || m.mode == 1)
            && let Some(next) = m.timing.get(k)
            && k > 0
            && next.time - o.time <= 5.
            && m.red_at(o.time)
                .is_some_and(|p| snap_error(p, o.time) <= 1.)
        {
            let delta = (m.sv_at(o.time) / m.beat_at(o.time) - next.sv() / m.beat_at(next.time))
                .abs()
                * 60000.;
            if delta > 1. {
                out.issue(
                    "CheckBeforeLine",
                    id,
                    Warning,
                    Some(o.time),
                    format!(
                        "Object {} starts {} ms before a velocity change.",
                        o.number,
                        next.time - o.time
                    ),
                )
            }
        }
        edge(m, o, o.time, out);
        if slider && o.repeats > 1 {
            for n in 1..o.repeats {
                if budget == 0 {
                    out.skip("CheckUnsnaps", id, "Slider edge limit reached.");
                    out.skip("CheckRedLineSnapping", id, "Slider edge limit reached.");
                    break;
                }
                budget -= 1;
                edge(m, o, o.time + o.span * f64::from(n), out)
            }
        }
        if o.end > o.time {
            edge(m, o, o.end, out)
        }
    }
    if m.dropped_objects {
        out.skip(
            "CheckInvisibleSlider",
            id,
            "A malformed object may be missing.",
        )
    }
}
// Gameplay stops draining across the full object gap, not just the
// storyboard's visible break interval.
pub(crate) fn drain(m: &Map) -> f64 {
    let Some(first) = m.objects.first() else {
        return 0.;
    };
    let last = if m.mode == 3 {
        m.objects.iter().map(|o| o.end).fold(first.time, f64::max)
    } else {
        m.objects.last().map_or(first.end, |o| o.end)
    };
    let breaks = m
        .breaks
        .iter()
        .map(|&(s, e)| {
            let i = m.objects.partition_point(|o| o.time <= s);
            let j = m.objects.partition_point(|o| o.time < e);
            let start = i.checked_sub(1).map_or(s, |k| m.objects[k].end);
            let end = m.objects.get(j).map_or(e, |o| o.time);
            (end - start).max(0.)
        })
        .sum::<f64>();
    (last - first.time - breaks).max(0.)
}
fn settings(m: &Map, out: &mut Output) {
    let id = Some(m.index);
    for c in [
        "CheckDrainTime",
        "CheckTickRate",
        "CheckDiffSettingsAllModes",
        "CheckBreaks",
    ] {
        out.ran(c, id)
    }
    if drain(m) < 30000. {
        out.issue(
            "CheckDrainTime",
            id,
            Problem,
            None,
            "Drain time is below 30 seconds.",
        )
    }
    let tick = m.tick_rate;
    if tick.fract() != 0. && !matches!((tick * 1000.).round() as i32, 500 | 1333 | 1500) {
        out.issue(
            "CheckTickRate",
            id,
            Problem,
            None,
            format!("Slider tick rate {tick} is outside the accepted divisions."),
        )
    }
    for (key, n) in [
        ("OverallDifficulty", m.od),
        ("CircleSize", m.cs),
        ("HPDrainRate", m.hp),
        ("ApproachRate", m.ar),
    ] {
        let value = m.get(key).parse::<f64>().unwrap_or(n);
        let keys = m.mode == 3 && key == "CircleSize";
        if keys && !(4.0..=18.).contains(&value) || !keys && !(0.0..=10.).contains(&value) {
            out.issue(
                "CheckDiffSettingsAllModes",
                id,
                if keys { Problem } else { Warning },
                None,
                format!("{key} is outside the allowed range ({value})."),
            )
        } else if (value * 10. - (value * 10.).round()).abs() > 0.0001 {
            out.issue(
                "CheckDiffSettingsAllModes",
                id,
                Problem,
                None,
                format!("{key} has more than one decimal place ({value})."),
            )
        }
    }
    let preempt = if m.ar < 5. {
        1800. - 120. * m.ar
    } else {
        1200. - 150. * (m.ar - 5.)
    };
    for &(s, e) in &m.breaks {
        let i = m.objects.partition_point(|o| o.time <= s);
        if i > 0 && s - m.objects[i - 1].time < 199.
            || m.objects.get(i).is_some_and(|o| o.time - e < preempt - 1.)
        {
            out.issue("CheckBreaks",id,Problem,Some(s),"Break starts too early or ends too close to the next object. Re-save in the editor.")
        }
        if e - s < 650. {
            out.issue(
                "CheckBreaks",
                id,
                Warning,
                Some(s),
                "A break shorter than 650 ms will not work.",
            )
        }
    }
    if matches!(m.mode, 0 | 2) {
        out.ran("CheckDefaultColours", id);
        if m.get("SkinPreference") != "Default" && m.combo_colours.is_empty() {
            out.issue(
                "CheckDefaultColours",
                id,
                Problem,
                None,
                "Set combo colours or choose the default skin.",
            )
        }
    }
    if !matches!(m.mode, 0 | 2) {
        return;
    }
    out.ran("CheckLuminosity", id);
    let mut flashes = vec![None; m.combo_colours.len()];
    if !flashes.is_empty() {
        // Advance once per object, grouping simultaneous notes just as the
        // reference does when it looks up the active colour at that timestamp.
        let mut index = 0usize;
        for group in m.objects.chunk_by(|a, b| a.time == b.time) {
            let mut visible = false;
            for o in group.iter().filter(|o| o.kind & 8 == 0) {
                visible = true;
                let advance = usize::from(o.kind & 4 != 0) + ((o.kind >> 4) & 7) as usize;
                index = (index + advance) % flashes.len();
            }
            if visible && flashes[index].is_none() {
                let time = group[0].time;
                let count = m.timing.partition_point(|p| p.time <= time);
                if m.timing
                    .get(count.saturating_sub(1))
                    .is_some_and(|p| p.effects & 1 != 0)
                {
                    flashes[index] = Some(time);
                }
            }
        }
    }
    let border = m
        .fields
        .get("SliderBorder")
        .map(|v| (String::from("Slider border"), v, None));
    let combos = m.combo_colours.iter().enumerate().map(|(i, v)| {
        let number = if i == 0 { m.combo_colours.len() } else { i };
        (format!("Combo colour {number}"), v, flashes[i])
    });
    for (key, v, flash) in border.into_iter().chain(combos) {
        let mut rgb = v
            .split(',')
            .map(|c| c.trim().parse::<u8>().ok().map(f64::from));
        if let (Some(Some(r)), Some(Some(g)), Some(Some(b))) = (rgb.next(), rgb.next(), rgb.next())
        {
            let lum = (0.299 * r * r + 0.587 * g * g + 0.114 * b * b).sqrt();
            if lum < 43. {
                out.issue(
                    "CheckLuminosity",
                    id,
                    if lum < 30. { Problem } else { Warning },
                    None,
                    format!("{key} is too dark (brightness {lum:.1})."),
                )
            }
            if lum > 250. && flash.is_some() {
                out.issue(
                    "CheckLuminosity",
                    id,
                    Warning,
                    flash,
                    format!("{key} is very bright during kiai (brightness {lum:.1})."),
                )
            }
        } else {
            out.skip(
                "CheckLuminosity",
                id,
                "A combo or slider border colour could not be decoded.",
            );
        }
    }
}
fn red_near(m: &Map, t: f64) -> Option<&Point> {
    let k = m
        .red_indices
        .partition_point(|&i| m.timing[i].time < t - 0.001);
    m.red_indices
        .get(k)
        .map(|&i| &m.timing[i])
        .filter(|p| (p.time - t).abs() < 0.001)
}
fn countdown_fits(m: &Map, speed: i32, offset: i32) -> bool {
    let (Some(first), Some(line)) = (m.objects.first(), m.red_at(0.)) else {
        return true;
    };
    // The earliest strictly positive beat on a positive-offset grid, in O(1).
    let origin = if line.time > line.beat {
        let r = line.time % line.beat;
        if r == 0. { line.beat } else { r }
    } else {
        line.time
    };
    let beats = ((first.time - origin) / line.beat).trunc();
    let rate = match speed {
        0 => 1.,
        2 => 2.,
        _ => 0.45,
    };
    beats >= ((if origin > 5. { 5. } else { 6. }) + f64::from(offset)) * rate
}

struct Settings<'a> {
    map: &'a Map,
    storyboard: bool,
    video: bool,
    speed: i32,
    offset: i32,
    fits: bool,
    set_id: i64,
    lead: i32,
}
fn compare<T: std::fmt::Display + PartialEq>(
    a: &Map,
    b: &Map,
    out: &mut Output,
    name: &str,
    level: crate::Level,
    left: T,
    right: T,
) {
    // Compare typed values first. Most settings agree across an entire set.
    if left != right {
        out.issue(
            "CheckInconsistentSettings",
            Some(a.index),
            level,
            None,
            format!(
                "{name} is “{left}” here and “{right}” in {}.",
                b.get("Version")
            ),
        )
    }
}
fn compare_settings(maps: &[Map], files: &[Asset], out: &mut Output) {
    if maps.len() < 2 {
        return;
    }
    let global = files
        .iter()
        .any(|f| f.name.to_ascii_lowercase().ends_with(".osb"));
    let settings: Vec<_> = maps
        .iter()
        .map(|m| {
            let speed = m.get("Countdown").parse().unwrap_or(0);
            let offset = m.get("CountdownOffset").parse().unwrap_or(0);
            let has_event = |names: &[&str]| {
                m.events.iter().any(|s| {
                    s.split_once(',')
                        .is_some_and(|(kind, _)| names.contains(&kind))
                })
            };
            Settings {
                map: m,
                speed,
                offset,
                fits: countdown_fits(m, speed, offset),
                set_id: m.get("BeatmapSetID").parse().unwrap_or(-1),
                lead: m.get("AudioLeadIn").parse().unwrap_or(0),
                storyboard: has_event(&["Sprite", "Animation", "4", "6"]),
                video: has_event(&["1", "Video"]),
            }
        })
        .collect();
    // Give both sides of every disagreement the other difficulty's value.
    for a in &settings {
        for b in &settings {
            if a.map.index == b.map.index {
                continue;
            }
            if out.truncated {
                return;
            }
            let same = a.map.mode == b.map.mode;
            let story = global || (a.storyboard && b.storyboard);
            compare(
                a.map,
                b.map,
                out,
                "BeatmapSetID",
                Problem,
                a.set_id,
                b.set_id,
            );
            compare(a.map, b.map, out, "Audio lead-in", Warning, a.lead, b.lead);
            compare(
                a.map,
                b.map,
                out,
                "Skin preference",
                Warning,
                a.map.get("SkinPreference"),
                b.map.get("SkinPreference"),
            );
            compare(
                a.map,
                b.map,
                out,
                "Difficulty storyboard",
                Warning,
                a.storyboard,
                b.storyboard,
            );
            if same {
                compare(
                    a.map,
                    b.map,
                    out,
                    "Slider tick rate",
                    Minor,
                    a.map.tick_rate,
                    b.map.tick_rate,
                );
                if matches!(a.map.mode, 0 | 2) && (a.fits || b.fits) {
                    compare(
                        a.map,
                        b.map,
                        out,
                        if a.fits && b.fits {
                            "Countdown speed"
                        } else {
                            "Countdown"
                        },
                        Warning,
                        a.speed,
                        b.speed,
                    );
                    if a.fits && b.fits {
                        compare(
                            a.map,
                            b.map,
                            out,
                            "Countdown offset",
                            Warning,
                            a.offset,
                            b.offset,
                        )
                    }
                }
            }
            for (key, applies) in [
                (
                    "LetterboxInBreaks",
                    same && !a.map.breaks.is_empty() && !b.map.breaks.is_empty(),
                ),
                ("WidescreenStoryboard", story),
                ("StoryFireInFront", story),
                ("UseSkinSprites", story),
                ("EpilepsyWarning", story || (a.video && b.video)),
            ] {
                if applies {
                    compare(
                        a.map,
                        b.map,
                        out,
                        key,
                        Warning,
                        a.map.get(key) == "1",
                        b.map.get(key) == "1",
                    )
                }
            }
        }
    }
}
fn shared(m: &Map, maps: &[Map], out: &mut Output) {
    let id = Some(m.index);
    for c in [
        "CheckPreview",
        "CheckHitsoundDiff",
        "CheckInconsistentLines",
        "CheckInconsistentSettings",
        "CheckLowestDiff",
    ] {
        out.ran(c, id)
    }
    let reference = &maps[0];
    let preview = |m: &Map| m.get("PreviewTime").parse::<i64>().unwrap_or(-1);
    if preview(m) == -1 {
        out.issue(
            "CheckPreview",
            id,
            Problem,
            None,
            "Choose a preview time for this difficulty.",
        )
    } else if preview(m) != preview(reference) {
        out.issue(
            "CheckPreview",
            id,
            Problem,
            None,
            format!("Preview time differs from {}.", reference.get("Version")),
        )
    }
    let name = m.get("Version").to_lowercase();
    if name == "_hs_"
        || name
            .split_once("hit")
            .is_some_and(|(_, s)| s.contains("sound"))
    {
        out.issue(
            "CheckHitsoundDiff",
            id,
            Problem,
            None,
            "Remove the hitsound reference difficulty before submission.",
        )
    }
    if m.index > 0 {
        for &k in &reference.red_indices {
            let p = &reference.timing[k];
            let Some(q) = red_near(m, p.time) else {
                out.issue(
                    "CheckInconsistentLines",
                    id,
                    Problem,
                    Some(p.time),
                    format!(
                        "Missing a red timing point present in {}.",
                        reference.get("Version")
                    ),
                );
                continue;
            };
            if p.meter != q.meter {
                out.issue(
                    "CheckInconsistentLines",
                    id,
                    Problem,
                    Some(q.time),
                    format!("Time signature differs ({} versus {}).", q.meter, p.meter),
                )
            }
            if (p.beat - q.beat).abs() > 0.001 {
                out.issue(
                    "CheckInconsistentLines",
                    id,
                    Problem,
                    Some(q.time),
                    format!(
                        "Beat length differs ({:.3} versus {:.3} ms).",
                        q.beat, p.beat
                    ),
                )
            }
        }
        for &k in &m.red_indices {
            let p = &m.timing[k];
            if red_near(reference, p.time).is_none() {
                out.issue(
                    "CheckInconsistentLines",
                    Some(reference.index),
                    Problem,
                    Some(p.time),
                    format!(
                        "Missing a red timing point present in {}.",
                        m.get("Version")
                    ),
                )
            }
        }
    }
    let same: Vec<_> = maps
        .iter()
        .filter(|x| x.mode == m.mode && (m.mode != 3 || m.cs == x.cs))
        .collect();
    if same.iter().any(|x| x.tier == 0) {
        out.skip(
            "CheckLowestDiff",
            id,
            "Set a difficulty interpretation for this spread.",
        );
        return;
    }
    let tier = same[0].tier;
    if tier < 3 {
        return;
    }
    let th = if m.mode == 3 {
        [120., 165., 210.]
    } else {
        [150., 195., 240.]
    };
    let mut secs = drain(m) / 1000.;
    if m.mode != 3 && secs >= 30. {
        let b = m.breaks.iter().map(|(s, e)| e - s).sum::<f64>() / 1000.;
        secs += if same.last().is_some_and(|x| x.index == m.index) {
            b.min(30.)
        } else {
            b
        };
    }
    let min = th[usize::from(tier.min(5) - 3)];
    if secs < min {
        let required = 4 - th.partition_point(|v| secs >= *v);
        let alternate = m.mode >= 2 && same.len() >= required;
        out.issue(
            "CheckLowestDiff",
            Some(same[0].index),
            if alternate { Warning } else { Problem },
            None,
            format!(
                "{} lasts {secs:.0} s. Its lowest tier normally requires {min:.0} s.",
                m.get("Version")
            ),
        )
    }
}
fn story(m: &Map, lines: impl Iterator<Item = impl AsRef<str>>, origin: &str, out: &mut Output) {
    for raw in lines {
        if out.truncated {
            return;
        }
        let mut fields = raw.as_ref().trim().split(',');
        if matches!(fields.next(), Some("Sample" | "5"))
            && let Some(t) = fields.next().and_then(|s| s.trim().parse::<f64>().ok())
        {
            let sample = raw.as_ref().split('"').nth(1).unwrap_or("sample");
            out.issue(
                "CheckStoryHitSounds",
                Some(m.index),
                Warning,
                Some(t),
                format!("Review the storyboard sample “{sample}” in {origin} against the playable hitsounds."),
            )
        }
    }
}
fn sounds(m: &Map, files: &[Asset], out: &mut Output) {
    let id = Some(m.index);
    if m.mode != 3 {
        out.ran("CheckStoryHitSounds", id);
        story(m, m.events.iter(), &m.file, out);
        for f in files
            .iter()
            .filter(|f| f.name.to_ascii_lowercase().ends_with(".osb"))
        {
            if let Some(s) = f.bytes.as_deref().and_then(|b| std::str::from_utf8(b).ok()) {
                story(m, s.lines(), &f.name, out)
            } else {
                out.skip("CheckStoryHitSounds", id, "Unreadable storyboard.")
            }
        }
    }
}
pub(crate) fn run(maps: &[Map], files: &[Asset], out: &mut Output, cancelled: &dyn Fn() -> bool) {
    compare_settings(maps, files, out);
    for m in maps {
        if cancelled() || out.truncated {
            return;
        }
        timing(m, out);
        objects(m, out);
        settings(m, out);
        shared(m, maps, out);
        sounds(m, files, out);
    }
}
