//! Offline gameplay tags. Native difficulties only. Scores, votes, mapper
//! names, filenames and online identifiers are never inputs to prediction.
use rosu_map::section::hit_objects::{BorrowedCurve, CurveBuffers};
use rosu_pp::{
    Beatmap,
    model::{
        hit_object::{HitObjectKind, Pos},
        mode::GameMode,
    },
};

mod mania;
mod model;
mod other;
mod standard;
#[cfg(test)]
mod tests;

/// Invalidate cached predictions on any change to extraction, weights or policy.
pub const VERSION: &str = "native-20261218.1";

fn parse(bytes: &[u8]) -> Option<Beatmap> {
    if bytes.len() > 8 * 1024 * 1024
        || !bytes
            .strip_prefix(&[0xef, 0xbb, 0xbf])
            .unwrap_or(bytes)
            .trim_ascii_start()
            .starts_with(b"osu file format v")
    {
        return None;
    }
    let (expected, native) = check_budget(bytes)?;
    let map = Beatmap::from_bytes(bytes).ok()?;
    if expected == 0
        || map.mode as u8 != native
        || map.hit_objects.len() != expected
        || map.timing_points.is_empty()
        || map.is_convert
        || map.check_suspicion().is_err()
    {
        return None;
    }
    Some(map)
}

// rosu-pp checks suspicious maps *after* decoding, by which point it may
// already have allocated one sound per repeat. Bound expansion first. Use
// the parser's own section boundaries, then verify it didn't skip objects.
fn check_budget(bytes: &[u8]) -> Option<(usize, u8)> {
    use rosu_map::section::Section;
    let mut section = None;
    let mut native = None;
    let (mut objects, mut timing, mut nodes, mut work) = (0, 0, 0, 0);
    for (i, raw) in bytes.split(|b| *b == b'\n').enumerate() {
        if i >= 160_000 || raw.len() > 64 * 1024 {
            return None;
        }
        let line = String::from_utf8_lossy(raw);
        let line = line.trim_end();
        if line.is_empty() || line.trim_start().starts_with("//") {
            continue;
        }
        if let Some(s) = Section::try_from_line(line) {
            section = Some(s);
            continue;
        }
        match section {
            Some(Section::General) => {
                if let Some((key, value)) = line.split_once(':')
                    && key.trim() == "Mode"
                {
                    let mode = value.split("//").next()?.trim().parse::<u8>().ok()?;
                    if mode > 3 || native.is_some_and(|previous| previous != mode) {
                        return None;
                    }
                    native = Some(mode);
                }
            }
            Some(Section::TimingPoints) => {
                timing += 1;
                if timing > 40_000 {
                    return None;
                }
            }
            Some(Section::HitObjects) => {
                objects += 1;
                if objects > 40_000 {
                    return None;
                }
                let mut fields = line.split("//").next()?.split(',');
                let kind = fields.nth(3)?.trim().parse::<i32>().ok()?;
                if kind & 2 != 0 {
                    let points = fields.nth(1)?.split('|').count();
                    let spans = fields.next()?.trim().parse::<usize>().ok()?;
                    if points > 512 || !(1..=513).contains(&spans) {
                        return None;
                    }
                    nodes += spans + 1;
                    work += points * points;
                    if nodes > 100_000 || work > 4_000_000 {
                        return None;
                    }
                }
            }
            _ => {}
        }
    }
    Some((objects, native.unwrap_or(0)))
}

/// Returns the native ruleset from a bounded, playable difficulty.
#[must_use]
pub fn mode(bytes: &[u8]) -> Option<u8> {
    parse(bytes).map(|m| m.mode as u8)
}

/// Training features from the exact same parser and transforms as inference.
/// For taiko and catch the vector is empty (mechanical detectors).
#[must_use]
pub fn features(bytes: &[u8]) -> Option<(u8, Vec<f32>)> {
    let m = parse(bytes)?;
    let x = match m.mode {
        GameMode::Osu => standard::features(&m)?,
        GameMode::Mania => mania::features(&m)?,
        _ => vec![],
    };
    Some((m.mode as u8, x))
}

/// Return the native ruleset and independent estimated labels. An empty list
/// means there was insufficient evidence. Invalid or unsafe files return None.
///
/// ```
/// # fn inspect(bytes: &[u8]) {
/// if let Some((mode, labels)) = osu_patterns::predict(bytes) {
///     assert!(mode <= 3);
///     for tag in labels {
///         assert!(tag.contains('/'));
///     }
/// }
/// # }
/// ```
#[must_use]
pub fn predict(bytes: &[u8]) -> Option<(u8, Vec<String>)> {
    let m = parse(bytes)?;
    let tags = if m.hit_objects.len() < 32 {
        vec![]
    } else {
        match m.mode {
            GameMode::Osu => model::estimate(false, &standard::features(&m)?)?,
            GameMode::Mania => model::estimate(true, &mania::features(&m)?)?,
            GameMode::Taiko => other::drums(&m),
            GameMode::Catch => other::fruit(&m)?,
        }
    };
    Some((m.mode as u8, tags))
}

fn beat(map: &Beatmap, t: f64) -> f64 {
    let i = map.timing_points.partition_point(|p| p.time <= t);
    map.timing_points[i.saturating_sub(1)]
        .beat_len
        .clamp(30., 3000.)
}

struct Movement {
    end: Pos,
    duration: f64,
    travel: f32,
}

// Reuse the pinned ruleset's slider geometry. A repeated slider ending back
// at its head still consumes time and travel. Cap curve work on unusual input.
fn slider(map: &Beatmap, i: usize, bufs: &mut CurveBuffers) -> Option<Movement> {
    let o = &map.hit_objects[i];
    let HitObjectKind::Slider(s) = &o.kind else {
        return Some(Movement {
            end: o.pos,
            duration: 0.,
            travel: 0.,
        });
    };
    if s.control_points.len() > 256
        || s.repeats > 512
        || s.expected_dist
            .is_some_and(|d| !(0.0..=65536.).contains(&d))
        || s.control_points
            .iter()
            .any(|p| p.pos.length_squared() > 4096. * 4096.)
    {
        return None;
    }
    let curve = BorrowedCurve::new(map.mode, &s.control_points, s.expected_dist, bufs);
    let travel = curve.dist() * s.span_count() as f64;
    let end = if s.repeats % 2 == 1 {
        o.pos
    } else {
        o.pos + curve.position_at(1.)
    };
    let idx = map
        .difficulty_points
        .partition_point(|p| p.time <= o.start_time);
    let sv = idx
        .checked_sub(1)
        .map_or(1., |j| map.difficulty_points[j].slider_velocity);
    let duration = travel * beat(map, o.start_time) / (100. * map.slider_multiplier * sv);
    (0.0..600_000.0).contains(&duration).then_some(Movement {
        end,
        duration,
        travel: travel as f32,
    })
}
