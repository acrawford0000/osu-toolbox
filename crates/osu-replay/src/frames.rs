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
