use super::{Asset, Level, Map, Object, Output, hundredth, mark, point_at};
use std::collections::{BTreeMap, BTreeSet};

const COLUMNS: &str = "CheckColumnDistribution";
const HOLDS: &str = "CheckSliderLength";
const CHORD: &str = "CheckSeven";
const EASY_SV: &str = "CheckEasySliderVelocity";
const BPM: &str = "CheckVariableBpm";
const DOUBLE: &str = "CheckDoubleHitSounds";
const NORMAL: &str = "CheckHitNormalUsage";
const MISSING: &str = "CheckMissingHitSoundFiles";
const CONSISTENCY: &str = "CheckManiaHitSoundConsistency";

pub(super) fn run(maps: &[&Map], files: &[Asset], out: &mut Output, cancelled: &dyn Fn() -> bool) {
    let mut present = BTreeSet::new();
    for file in files {
        let name = basename(&file.name).to_ascii_lowercase();
        present.insert(stem(&name).to_owned());
        present.insert(name);
    }
    let has_normals = present.iter().any(|name| name.contains("-hitnormal"));
    let mut key_modes = BTreeSet::new();
    let mut sounds = Vec::with_capacity(maps.len());
    let mut remaining = 250_000usize;
    for &m in maps {
        if cancelled() || out.truncated {
            return;
        }
        objects(m, out);
        if m.tier == 0 {
            super::missing_tier(m, out, &[CHORD, EASY_SV]);
        }
        let easy = matches!(m.tier, 1 | 2);
        velocities(
            m,
            easy && key_modes.insert(m.cs.to_bits()),
            !(easy && m.index == 0),
            out,
        );
        if let Some(rest) = remaining.checked_sub(m.objects.len() + m.events.len()) {
            remaining = rest;
            sounds.push(samples(m, &present, has_normals, out));
        } else {
            for check in [DOUBLE, NORMAL, MISSING] {
                out.skip(
                    check,
                    Some(m.index),
                    "This difficulty exceeds the mania sample budget.",
                );
            }
        }
    }
    if maps.len() != sounds.len() && maps.len() > 1 {
        for m in maps {
            out.skip(
                CONSISTENCY,
                Some(m.index),
                "The mania sample comparison requires every difficulty.",
            );
        }
    } else if maps.len() > 1 {
        compare_samples(maps, &sounds, out);
    }
}

fn objects(m: &Map, out: &mut Output) {
    let id = Some(m.index);
    out.ran(HOLDS, id);
    for note in m.objects.iter().filter(|o| o.kind & 128 != 0) {
        let duration = note.end - note.time;
        if duration < 30.0 {
            let level = if duration < 20.0 {
                Level::Problem
            } else {
                Level::Warning
            };
            out.issue(
                HOLDS,
                id,
                level,
                Some(note.time),
                format!(
                    "The long note on line {} lasts only {duration} ms. Allow at least 30 ms.",
                    note.line
                ),
            );
        }
    }

    if !(1.0..=18.0).contains(&m.cs) || m.cs.fract() != 0.0 {
        for check in [COLUMNS, CHORD] {
            out.skip(check, id, "A whole key count from 1 to 18 is required.");
        }
        return;
    }
    let keys = m.cs as usize;
    out.ran(COLUMNS, id);
    let mut counts = [0usize; 18];
    for note in &m.objects {
        let col = (note.x * m.cs / 512.0).floor() as usize;
        counts[col.min(keys - 1)] += 1;
    }
    // The reference truncates the average first, then each 20% tolerance.
    let mean = m.objects.len() / keys;
    for (col, &count) in counts[..keys].iter().enumerate() {
        let (level, usage) = if count == 0 {
            (Level::Problem, "unused")
        } else if count >= mean * 6 / 5 {
            (Level::Warning, "overused")
        } else if count <= mean * 4 / 5 {
            (Level::Warning, "underused")
        } else {
            continue;
        };
        out.issue(
            COLUMNS,
            id,
            level,
            None,
            format!(
                "Column {} is {usage} with {count} notes. The average is {mean}.",
                col + 1
            ),
        );
    }

    let threshold = match (m.tier, keys) {
        (1, _) | (2, 4..=6) => 3,
        (2, 7..) | (3, 4..=6) => 4,
        (3, 7..) => 5,
        (4, _) => 7,
        _ => return,
    };
    out.ran(CHORD, id);
    let mut simultaneous = 1;
    for pair in m.objects.windows(2) {
        if (pair[0].time - pair[1].time).abs() > 1e-8 {
            simultaneous = 1;
        } else {
            simultaneous += 1;
            if simultaneous == threshold {
                out.issue(
                    CHORD,
                    id,
                    Level::Warning,
                    Some(pair[0].time),
                    format!(
                        "Review this chord of {threshold} simultaneous notes for this {keys}K tier."
                    ),
                );
                simultaneous = 1;
            }
        }
    }
}

// Index by BPM rounded to hundredths. On a tie preserve the earliest section.
fn prevailing_bpm(m: &Map) -> Option<f64> {
    let mut reds = m.timing.iter().filter(|p| p.red && p.beat > 0.0).peekable();
    let last = m
        .objects
        .last()
        .map(|o| o.end)
        .or_else(|| m.timing.last().map(|p| p.time))?;
    let mut totals = BTreeMap::new();
    while let Some(p) = reds.next() {
        let end = reds.peek().map_or(last, |q| q.time.min(last));
        let key = (6_000_000.0 / p.beat).round_ties_even() as i64;
        let entry = totals.entry(key).or_insert((0.0, p.time));
        entry.0 += (end - p.time).max(0.0);
    }
    totals
        .into_iter()
        .max_by(|(_, (a, t)), (_, (b, u))| a.total_cmp(b).then_with(|| u.total_cmp(t)))
        .map(|(key, _)| key as f64 / 100.0)
}

fn velocities(m: &Map, easy: bool, variable: bool, out: &mut Output) {
    let id = Some(m.index);
    let base = prevailing_bpm(m);
    for (check, enabled) in [(EASY_SV, easy), (BPM, variable)] {
        if enabled {
            if base.is_some() {
                out.ran(check, id);
            } else {
                out.skip(check, id, "No timing point supplies a base BPM.");
            }
        }
    }
    let Some(base) = base else { return };
    let mut previous_red = None;
    let mut inherited = false;
    for (i, p) in m.timing.iter().enumerate() {
        let next = m.timing.get(i + 1);
        if p.red {
            previous_red = Some(p);
            inherited = false;
            let bpm = 60_000.0 / p.beat;
            if variable && next.is_some_and(|q| q.red) && (bpm - base).abs() > 1.0 {
                out.issue(BPM,id,Level::Warning,Some(p.time),format!("No inherited point normalizes this BPM change. The suggested multiplier is {:.2}×.",base / bpm));
            }
            continue;
        }
        let Some(red) = previous_red else { continue };
        let bpm = 60_000.0 / red.beat;
        let expected = hundredth(base / bpm);
        let actual = hundredth((-100.0 / p.beat).clamp(0.1, 10.0));
        let wrong = (expected - actual).abs() > 0.02;
        if wrong && easy {
            out.issue(EASY_SV,id,Level::Problem,Some(p.time),format!("Scroll speed changes at {actual}×. Use {expected}× to maintain the prevailing speed."));
        }
        // In 2.2 the variable BPM check only inspects points with a successor.
        if variable && next.is_some() {
            if wrong {
                out.issue(
                    BPM,
                    id,
                    Level::Warning,
                    Some(p.time),
                    format!("Review {actual}× SV. The normalized value is {expected}×."),
                );
            } else if !inherited && (red.time - p.time).abs() > 1e-8 && (bpm - base).abs() > 1.0 {
                out.issue(
                    BPM,
                    id,
                    Level::Problem,
                    Some(p.time),
                    format!(
                        "Move the normalization point to the BPM change at {} ms.",
                        red.time
                    ),
                );
            }
        }
        inherited = true;
    }
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(s, _)| s)
}

fn basename(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

fn sample_name(bank: i32, sound: &str, index: i32) -> String {
    let set = match bank {
        1 => "normal",
        2 => "soft",
        3 => "drum",
        _ => "auto",
    };
    if index <= 1 {
        format!("{set}-hit{sound}")
    } else {
        format!("{set}-hit{sound}{index}")
    }
}

#[derive(Default)]
struct Sounds {
    notes: BTreeMap<i64, BTreeSet<String>>,
    count: usize,
}

fn custom_fields(o: &Object) -> (i32, i32, i32, &str) {
    let mut fields = o
        .raw
        .splitn(6, ',')
        .nth(5)
        .unwrap_or("")
        .splitn(if o.kind & 128 != 0 { 6 } else { 5 }, ':');
    if o.kind & 128 != 0 {
        fields.next();
    }
    let mut number = || fields.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let values = (number(), number(), number());
    fields.next();
    (
        values.0,
        values.1,
        values.2,
        fields.next().unwrap_or("").trim(),
    )
}

fn samples(m: &Map, present: &BTreeSet<String>, has_normals: bool, out: &mut Output) -> Sounds {
    mark(m, out, &[DOUBLE, NORMAL, MISSING]);
    let id = Some(m.index);
    if !has_normals {
        out.issue(
            NORMAL,
            id,
            Level::Warning,
            None,
            "This set contains no custom hitnormal sample.",
        );
    } else {
        for p in &m.timing {
            let name = sample_name(p.sample, "normal", p.index);
            if p.sample == 0 || !present.contains(&name) {
                out.issue(
                    NORMAL,
                    id,
                    Level::Problem,
                    Some(p.time),
                    format!(
                        "This timing point does not override the default hitnormal. Check {name}."
                    ),
                );
            }
        }
    }
    let mut result = Sounds::default();
    let mut missing = BTreeSet::new();
    let mut counts = BTreeMap::new();
    let time_key = |o: &Object| o.time.round_ties_even() as i64;
    for chord in m.objects.chunk_by(|a, b| time_key(a) == time_key(b)) {
        let time = time_key(&chord[0]);
        let notes = result.notes.entry(time).or_default();
        counts.clear();
        for o in chord {
            let (bank, add, index, custom) = custom_fields(o);
            if !custom.is_empty() {
                let name = custom.replace('\\', "/").to_ascii_lowercase();
                if !present.contains(basename(&name)) && missing.insert(name.clone()) {
                    out.issue(
                        MISSING,
                        id,
                        Level::Problem,
                        Some(o.time),
                        format!("The custom sample {name} is missing from this set."),
                    );
                }
                notes.insert(stem(&name).to_owned());
                *counts.entry(name).or_insert(0usize) += 1;
                continue;
            }
            let p = point_at(m, o.time + 5.0);
            let index = if index != 0 {
                index
            } else {
                p.map_or(1, |p| p.index)
            };
            let normal = if bank != 0 {
                bank
            } else {
                p.map_or(0, |p| p.sample)
            };
            let addition = if add != 0 { add } else { normal };
            for (flag, sound) in [(0, "normal"), (2, "whistle"), (4, "finish"), (8, "clap")] {
                if flag != 0 && (o.sound & flag) == 0 {
                    continue;
                }
                let bank = if flag == 0 { normal } else { addition };
                let name = sample_name(bank, sound, index);
                if bank > 0
                    && index >= 2
                    && !present.contains(&name)
                    && missing.insert(name.clone())
                {
                    out.issue(
                        MISSING,
                        id,
                        Level::Warning,
                        Some(o.time),
                        format!(
                            "The indexed sample {name} is missing. The default will play instead."
                        ),
                    );
                }
                if flag != 0 {
                    notes.insert(name.clone());
                    *counts.entry(name).or_default() += 1;
                }
            }
        }
        for (name, count) in &counts {
            if *count > 1 {
                out.issue(
                    DOUBLE,
                    id,
                    Level::Warning,
                    Some(time as f64),
                    format!("{name} plays {count} times in this chord."),
                );
            }
        }
    }

    let mut other = BTreeSet::new();
    for event in &m.events {
        let mut parts = event.splitn(4, ',').map(str::trim);
        if !matches!(parts.next(), Some("Sample" | "5")) {
            continue;
        }
        let Some(t) = parts
            .next()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|t| t.is_finite())
        else {
            continue;
        };
        if matches!(parts.next(), Some("1" | "2" | "Fail" | "Pass")) {
            continue;
        }
        let Some(path) = parts.next() else { continue };
        let path = if let Some(quoted) = path.strip_prefix('"') {
            quoted.split('"').next().unwrap_or("")
        } else {
            path.split(',').next().unwrap_or("")
        };
        let name = stem(path).replace('\\', "/").to_ascii_lowercase();
        if ["normal-hitnormal", "soft-hitnormal", "drum-hitnormal"]
            .iter()
            .any(|s| {
                name.strip_prefix(s)
                    .is_some_and(|digits| digits.bytes().all(|b| b.is_ascii_digit()))
            })
        {
            continue;
        }
        let time = t.round_ties_even() as i64;
        if let Some(samples) = result.notes.get_mut(&time) {
            samples.insert(name);
        } else {
            other.insert((time, name));
        }
    }
    result.count = other.len() + result.notes.values().map(BTreeSet::len).sum::<usize>();
    result
}

fn compare_samples(maps: &[&Map], sounds: &[Sounds], out: &mut Output) {
    // Report the comparison limit independently of single-difficulty checks.
    let work = sounds
        .iter()
        .map(|s| s.notes.len() + s.count)
        .sum::<usize>();
    if work.saturating_mul(maps.len()) > 2_000_000 || maps.len() > 128 {
        for m in maps {
            out.skip(
                CONSISTENCY,
                Some(m.index),
                "This spread exceeds the sample comparison budget.",
            );
        }
        return;
    }
    let mut differences = vec![0usize; maps.len()];
    for (i, a) in sounds.iter().enumerate() {
        for (j, b) in sounds.iter().enumerate().skip(i + 1) {
            for (time, mine) in &a.notes {
                if let Some(theirs) = b.notes.get(time) {
                    let distance = mine.symmetric_difference(theirs).count();
                    differences[i] += distance;
                    differences[j] += distance;
                }
            }
        }
    }
    for value in &mut differences {
        *value /= maps.len() - 1;
    }
    let min = differences.iter().copied().min().unwrap_or(0);
    let mean = differences.iter().sum::<usize>() as f64 / maps.len() as f64;
    let unique: Vec<_> = sounds
        .iter()
        .zip(differences)
        .map(|(s, delta)| {
            let relative = (delta - min) as f64;
            s.count >= 8 && relative > mean && relative > s.count as f64 / 4.0
        })
        .collect();
    for (i, s) in sounds.iter().enumerate() {
        let id = Some(maps[i].index);
        out.ran(CONSISTENCY, id);
        if unique[i] {
            out.issue(CONSISTENCY,id,Level::Warning,None,"The hitsounding differs substantially from the rest of the mania spread. Review this difficulty separately.");
            continue;
        }
        for (time, mine) in &s.notes {
            let mut shared = 0;
            let mut absent = 0;
            let mut missing = BTreeSet::new();
            for (j, other) in sounds.iter().enumerate() {
                if i == j || unique[j] {
                    continue;
                }
                let Some(theirs) = other.notes.get(time) else {
                    continue;
                };
                shared += 1;
                if !theirs.is_subset(mine) {
                    absent += 1;
                    missing.extend(theirs.difference(mine).map(String::as_str));
                }
            }
            if absent > 0 {
                let level = if absent * 2 > shared {
                    Level::Warning
                } else {
                    Level::Minor
                };
                let list = missing.into_iter().take(8).collect::<Vec<_>>().join(", ");
                out.issue(CONSISTENCY,id,level,Some(*time as f64),format!("{absent} of {shared} other mania difficulties use additional samples here, including {list}."));
            }
        }
    }
}
