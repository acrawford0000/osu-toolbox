//! Streaming LZMA input and conversion to a seekable sequence of frames.

use crate::Error;
use lzma_rust2::LzmaReader;
use std::io::Read;

const DECODER_KIB: u32 = 16 * 1024;
const FRAME_BYTES: usize = 32 << 20;
const MAX_TOKEN: usize = 160;
const MAX_FRAMES: usize = 500_000;
const MAX_COORDINATE: f32 = 131_072.0;
const MAX_TIME: f64 = 6.0 * 3_600_000.0;

pub(super) type Frame = (f64, f32, f32, u32);

#[derive(Default)]
pub(super) struct Recording {
    pub frames: Vec<Frame>,
    pub seed: Option<i64>,
    time: f64,
}

// LZMA-Alone can declare a length or use all ones and an end marker.
// Never allocate from the declared length. Check the actual output independently.
fn expand(
    bytes: &[u8],
    limit: usize,
    invalid: Error,
    cancelled: &impl Fn() -> bool,
    mut consume: impl FnMut(&[u8]) -> Result<(), Error>,
) -> Result<(), Error> {
    let declared = u64::from_le_bytes(
        bytes
            .get(5..13)
            .and_then(|b| b.try_into().ok())
            .ok_or(invalid)?,
    );
    if declared != u64::MAX && declared > limit as u64 {
        return Err(Error::Limit);
    }
    let mut reader = LzmaReader::new_mem_limit(bytes, DECODER_KIB, None).map_err(|e| {
        if e.kind() == std::io::ErrorKind::OutOfMemory {
            Error::Limit
        } else {
            invalid
        }
    })?;
    reader.set_relaxed_end_condition(false);
    let mut remaining = limit;
    let mut buf = [0; 16 * 1024];
    loop {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        let n = reader.read(&mut buf).map_err(|_| invalid)?;
        if n == 0 {
            break;
        }
        remaining = remaining.checked_sub(n).ok_or(Error::Limit)?;
        consume(&buf[..n])?;
    }
    let (trailing, buffered) = reader.into_parts();
    if !trailing.is_empty() || !buffered.is_empty() {
        return Err(invalid);
    }
    Ok(())
}

pub(super) fn details(bytes: &[u8], cancelled: &impl Fn() -> bool) -> Result<Vec<u8>, Error> {
    if bytes.len() > 256 << 10 {
        return Err(Error::Limit);
    }
    let mut json = Vec::new();
    expand(bytes, 256 << 10, Error::Extension, cancelled, |chunk| {
        json.extend_from_slice(chunk);
        Ok(())
    })?;
    Ok(json)
}

pub(super) fn read(
    bytes: &[u8],
    mania: bool,
    cancelled: &impl Fn() -> bool,
) -> Result<Recording, Error> {
    if bytes.is_empty() {
        return Err(Error::Empty);
    }
    if bytes.len() > 16 << 20 {
        return Err(Error::Limit);
    }
    let mut recording = Recording::default();
    let mut token = Vec::with_capacity(MAX_TOKEN);
    expand(bytes, FRAME_BYTES, Error::Frames, cancelled, |chunk| {
        for part in chunk.split_inclusive(|&b| b == b',') {
            if token.len() + part.len() > MAX_TOKEN {
                return Err(Error::Limit);
            }
            if let Some(tail) = part.strip_suffix(b",") {
                token.extend_from_slice(tail);
                recording.push(&token, mania)?;
                token.clear();
            } else {
                token.extend_from_slice(part);
            }
        }
        Ok(())
    })?;
    if !token.trim_ascii().is_empty() {
        recording.push(&token, mania)?;
    }
    recording.normalize()?;
    Ok(recording)
}

fn coordinate(text: &str, limit: f32) -> Result<f32, Error> {
    let value: f32 = text.parse().map_err(|_| Error::Frames)?;
    if !(-limit..=limit).contains(&value) {
        return Err(Error::Frames);
    }
    Ok(value)
}

impl Recording {
    fn push(&mut self, token: &[u8], mania: bool) -> Result<(), Error> {
        if self.seed.is_some() {
            return Err(Error::Frames);
        }
        let token = if self.frames.is_empty() {
            token.strip_prefix(b"\xef\xbb\xbf").unwrap_or(token)
        } else {
            token
        };
        let mut fields = std::str::from_utf8(token)
            .map_err(|_| Error::Frames)?
            .split('|')
            .map(str::trim);
        let (Some(delta), Some(x), Some(y), Some(keys), None) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return Err(Error::Frames);
        };
        let x = coordinate(x, if mania { 1_048_575.0 } else { MAX_COORDINATE })?;
        let y = coordinate(y, MAX_COORDINATE)?;
        if delta == "-12345" {
            let seed: i64 = keys.parse().map_err(|_| Error::Frames)?;
            if !(i64::from(i32::MIN)..=i64::from(u32::MAX)).contains(&seed) {
                return Err(Error::Frames);
            }
            self.seed = Some(seed);
            return Ok(());
        }
        if self.frames.len() >= MAX_FRAMES {
            return Err(Error::Limit);
        }
        // Match LegacyScoreDecoder for historical fractional deltas without
        // losing precision on integer skips longer than 2^24 ms.
        let delta = match delta.parse::<i32>() {
            Ok(ms) => f64::from(ms),
            Err(_) => f64::from(
                delta
                    .parse::<f32>()
                    .map_err(|_| Error::Frames)?
                    .round_ties_even(),
            ),
        };
        self.time += delta;
        if !delta.is_finite() {
            return Err(Error::Frames);
        }
        if !(-MAX_TIME..=MAX_TIME).contains(&self.time) {
            return Err(Error::Limit);
        }
        let keys = keys
            .parse::<u32>()
            .or_else(|_| keys.parse::<i32>().map(i32::cast_unsigned))
            .map_err(|_| Error::Frames)?;
        self.frames.push((self.time, x, y, keys));
        Ok(())
    }

    fn normalize(&mut self) -> Result<(), Error> {
        // Correct stable's skip boundary *before* removing the two possible
        // synthetic frames. Never sort ties or let a backwards step rewind playback.
        let frames = &mut self.frames;
        if frames.len() >= 2 && frames[1].0 < frames[0].0 {
            frames[1].0 = frames[0].0;
            frames[0].0 = 0.0;
        }
        if frames.len() >= 3 && frames[0].0 > frames[2].0 {
            frames[0].0 = frames[2].0;
            frames[1].0 = frames[2].0;
        }
        let mut last = f64::NEG_INFINITY;
        let mut index = 0;
        frames.retain(|&(time, x, y, _)| {
            index += 1;
            if (index <= 2 && (x, y) == (256.0, -500.0)) || time < last {
                return false;
            }
            last = time;
            true
        });
        if frames.is_empty() {
            return Err(Error::Empty);
        }
        Ok(())
    }
}

// LegacyScoreEncoder rounds absolute clock readings before differencing.
// ReplayRecorder normally waits at least 1/60 s after a forced key frame.
// A short run of unchanged samples therefore gives weak evidence about
// which side of a millisecond the input was on. Never move the raw frames.
pub(super) fn input_offsets(
    frames: &[Frame],
    mode: osu_scores::Ruleset,
    rate: f64,
    cancelled: &impl Fn() -> bool,
) -> Result<Option<Vec<i16>>, Error> {
    use osu_scores::Ruleset;
    let changed = |i: usize| match mode {
        // Match the integral bit masks consumed by the lane input loop.
        Ruleset::Mania => frames[i].1 as i32 != frames[i - 1].1 as i32,
        _ => frames[i].3 != frames[i - 1].3,
    };
    let period = 1000.0 / 60.0 * rate;
    // Pointer motion adds samples in standard. Use a longer run there
    // and leave small, ambiguous estimates alone.
    let (lookahead, threshold) = if mode == Ruleset::Osu {
        (4, 0.2)
    } else {
        (2, 0.0)
    };
    let mut offsets = None;
    for i in 1..frames.len().saturating_sub(1) {
        if i.is_multiple_of(4096) && cancelled() {
            return Err(Error::Cancelled);
        }
        if !changed(i) || frames[i].0 <= frames[i - 1].0 {
            continue;
        }
        let mut estimate = 0.0;
        for j in (i + 1..=(i + lookahead).min(frames.len() - 1)).rev() {
            let gap = frames[j].0 - frames[j - 1].0;
            // Discard evidence across ties, other actions and stalls.
            // Approximate scheduling delay by half a millisecond and
            // split the residual between endpoints. This is a heuristic.
            estimate = if !changed(j) && gap > period - 1.0 && gap < period + 2.0 {
                ((gap - period - 0.5 + estimate) / 2.0).clamp(-0.49, 0.49)
            } else {
                0.0
            };
        }
        if estimate.abs() > threshold {
            offsets.get_or_insert_with(|| vec![0; frames.len()])[i] =
                (estimate * 1000.0).round() as i16;
        }
    }
    Ok(offsets)
}

// CatcherArea advances by 0.5 chart units/ms while walking or 1 while
// dashing. LegacyScoreEncoder rounds absolute times, but keeps fractional X.
// Each moving segment constrains the same unknown initial clock offset.
// Intersect its feasible ranges instead of accumulating timing drift.
pub(super) fn catch_offsets(
    frames: &[Frame],
    cancelled: &impl Fn() -> bool,
) -> Result<Option<Vec<i16>>, Error> {
    let mut offsets = vec![0; frames.len()];
    let mut start = 0;
    let mut changed = false;
    while start < frames.len() {
        let mut end = start + 1;
        let (mut low, mut high, mut drift) = (-0.5_f64, 0.5_f64, 0.);
        while end < frames.len() {
            if end.is_multiple_of(4096) && cancelled() {
                return Err(Error::Cancelled);
            }
            let (time, x, _, keys) = frames[end - 1];
            let (next, next_x, _, _) = frames[end];
            // Keep ties unshifted and stop at walls, pauses or skipped updates.
            if time.fract() != 0. || next.fract() != 0. {
                return Ok(None);
            }
            if next <= time
                || (end >= 2 && frames[end - 2].0 == time)
                || frames.get(end + 1).is_some_and(|f| f.0 == next)
                || x == next_x
                || x <= 0.
                || x >= 512.
                || next_x <= 0.
                || next_x >= 512.
                || keys > 1
            {
                break;
            }
            let elapsed =
                (f64::from(next_x) - f64::from(x)).abs() * if keys == 1 { 1. } else { 2. };
            let candidate = drift + elapsed - (next - time);
            let lower = low.max(-0.5 - candidate);
            let upper = high.min(0.5 - candidate);
            if lower > upper {
                break;
            }
            (low, high, drift) = (lower, upper, candidate);
            offsets[end] = (drift * 1000.).round() as i16;
            end += 1;
        }
        let origin = ((low + high) * 500.).round() as i16;
        for offset in &mut offsets[start..end] {
            *offset = (*offset + origin).clamp(-500, 500);
            changed |= *offset != 0;
        }
        start = end;
    }
    Ok(changed.then_some(offsets))
}

#[cfg(test)]
mod timing_tests {
    use super::*;

    #[test]
    fn input_estimates_are_local_bounded_and_use_the_ruleset_action() -> Result<(), Error> {
        use osu_scores::Ruleset;
        let mut f = [
            (0., 0., 0., 0),
            (1000., 1., 0., 1),
            (1016., 1., 0., 1),
            (1035., 1., 0., 1),
        ];
        let estimate = |frames: &[Frame], mode| input_offsets(frames, mode, 1., &|| false);
        assert_eq!(estimate(&f, Ruleset::Taiko)?, Some(vec![0, -490, 0, 0]));
        f[2].0 = 1017.;
        assert_eq!(estimate(&f, Ruleset::Taiko)?, Some(vec![0, 125, 0, 0]));
        assert_eq!(estimate(&f, Ruleset::Osu)?, None);
        f[2].3 = 0;
        assert_eq!(estimate(&f[..3], Ruleset::Taiko)?, None);
        assert_eq!(estimate(&f, Ruleset::Mania)?, Some(vec![0, 125, 0, 0]));
        for t in [1000., 1030.] {
            f[2].0 = t;
            assert_eq!(estimate(&f[..3], Ruleset::Mania)?, None);
        }
        f[0].0 = 1000.;
        f[2].0 = 1025.;
        assert_eq!(input_offsets(&f, Ruleset::Mania, 1.5, &|| false)?, None);
        f[0].0 = 0.;
        assert_eq!(
            input_offsets(&f, Ruleset::Mania, 1.5, &|| false)?,
            Some(vec![0, -250, 0, 0])
        );
        assert_eq!(
            input_offsets(&vec![f[0]; 4100], Ruleset::Taiko, 1., &|| true),
            Err(Error::Cancelled)
        );
        Ok(())
    }

    #[test]
    fn motion_constrains_clock_without_shifting_ties_or_stops() -> Result<(), Error> {
        // A 10.5ms walk then a 9.5ms dash. The feasible starting
        // interval is [-0.5, 0], whose midpoint is -250 microseconds.
        let frames = [
            (0., 10., 0., 0),
            (10., 15.25, 0., 1),
            (20., 24.75, 0., 0),
            (30., 24.75, 0., 0),
            (30., 25., 0., 0),
            (35., 27.75, 0., 0),
            (36., 512., 0., 0),
        ];
        assert_eq!(
            catch_offsets(&frames, &|| false)?,
            Some(vec![-250, 250, -250, 0, 0, 0, 0])
        );
        assert_eq!(catch_offsets(&frames[3..], &|| false)?, None);
        Ok(())
    }

    #[test]
    fn dense_catch_motion_can_be_cancelled() {
        let frames = vec![(1., 10., 0., 0); MAX_FRAMES];
        assert_eq!(catch_offsets(&frames, &|| true), Err(Error::Cancelled));
    }
}
