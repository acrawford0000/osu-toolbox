//! Lossless, offline edits to saved standard v14 circle maps.
use crate::{Error, beatmap_with_cancel};

const LIMIT: usize = 8 << 20;
const END: i32 = 21_600_000;

/// A complete proposed file with circle times in **source order**, including ties.
#[derive(Debug)]
pub struct Shift {
    /// Unchanged source bytes except for the approved timestamp fields.
    pub bytes: Vec<u8>,
    /// Proposed whole milliseconds for each original object.
    pub times: Vec<i32>,
}

/// User-facing diagnostics contain line numbers but no input text.
#[derive(Debug, thiserror::Error)]
pub enum Failure {
    /// Unsupported or malformed input at a particular source line.
    #[error("Line {0}: {1}")]
    Line(usize, &'static str),
    /// No editable records.
    #[error("Choose a difficulty with at least one hit circle.")]
    Empty,
    /// A read or edit exceeded a budget or couldn't be verified.
    #[error("Check the map format and size (8 MiB, 40,000 circles maximum).")]
    Invalid,
    /// Interrupted by the caller.
    #[error("Preview cancelled.")]
    Cancelled,
}

fn verify(bytes: &[u8], times: &[i32], stop: &impl Fn() -> bool) -> Result<(), Failure> {
    let chart = beatmap_with_cancel(bytes, stop).map_err(|e| match e {
        Error::Cancelled => Failure::Cancelled,
        _ => Failure::Invalid,
    })?;
    // Playback sorts by time. Check the multiset, never infer source line numbers from it.
    let mut sorted = times.to_vec();
    sorted.sort_unstable();
    if chart.mode != 0
        || chart.objects.len() != sorted.len()
        || chart
            .objects
            .iter()
            .zip(sorted)
            .any(|(object, time)| object.kind != "circle" || object.time != f64::from(time))
    {
        return Err(Failure::Invalid);
    }
    Ok(())
}

/// Add whole milliseconds to every circle. Zero validates a file without normalizing it.
///
/// ```
/// let input = b"osu file format v14\n[HitObjects]\n64,64,100,1,0\n";
/// let edit = osu_replay::mapping::shift(input, 12, || false)?;
/// assert_eq!(edit.times, [112]);
/// # Ok::<_, osu_replay::mapping::Failure>(())
/// ```
///
/// # Errors
/// Rejects mixed object types, ambiguous sections, invalid times, unsupported
/// versions and modes, cancellation and files outside playback bounds.
pub fn shift(bytes: &[u8], offset: i32, stop: impl Fn() -> bool) -> Result<Shift, Failure> {
    if bytes.len() > LIMIT {
        return Err(Failure::Invalid);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Failure::Invalid)?;
    let mut output = Vec::with_capacity(bytes.len());
    let mut originals = Vec::new();
    let mut times = Vec::new();
    let mut cursor = 0;
    let mut header = false;
    let mut section = "";
    let mut objects = false;
    let mut general = false;
    let mut mode = false;
    for (index, raw) in text.split_inclusive('\n').enumerate() {
        if index % 256 == 0 && stop() {
            return Err(Failure::Cancelled);
        }
        if index >= 160_000 || raw.trim_end_matches(['\r', '\n']).len() > 64 << 10 {
            return Err(Failure::Invalid);
        }
        let number = index + 1;
        let line = if index == 0 {
            raw.trim_start_matches('\u{feff}')
        } else {
            raw
        };
        let line = line.split_once("//").map_or(line, |(body, _)| body).trim();
        if line.is_empty() {
            continue;
        }
        if !header {
            if line != "osu file format v14" {
                return Err(Failure::Line(
                    number,
                    "Choose a saved osu!standard v14 file.",
                ));
            }
            header = true;
            continue;
        }
        if line.starts_with('[') {
            if !line.ends_with(']') || line != raw.trim() {
                return Err(Failure::Line(number, "Invalid section header."));
            }
            section = line;
            if (line == "[HitObjects]" && std::mem::replace(&mut objects, true))
                || (line == "[General]" && std::mem::replace(&mut general, true))
            {
                return Err(Failure::Line(number, "Duplicate beatmap section."));
            }
            continue;
        }
        if section == "[General]"
            && let Some((key, value)) = line.split_once(':')
            && key.trim() == "Mode"
        {
            if mode || value.trim() != "0" {
                return Err(Failure::Line(
                    number,
                    "Choose osu!standard with a single Mode: 0.",
                ));
            }
            mode = true;
        }
        if section != "[HitObjects]" {
            continue;
        }
        if times.len() >= 40_000 {
            return Err(Failure::Invalid);
        }
        let mut fields = line.split(',');
        let invalid = || {
            Failure::Line(
                number,
                "Check the circle coordinates, timestamp, type and sound.",
            )
        };
        for _ in 0..2 {
            fields
                .next()
                .ok_or_else(invalid)?
                .parse::<i32>()
                .map_err(|_| invalid())?;
        }
        let token = fields.next().ok_or_else(invalid)?;
        let old = token.parse::<i32>().map_err(|_| invalid())?;
        let kind = fields
            .next()
            .ok_or_else(invalid)?
            .parse::<u8>()
            .map_err(|_| invalid())?;
        if kind & (1 | 2 | 8 | 128) != 1 {
            return Err(Failure::Line(
                number,
                "Only circle-only difficulties are supported. No objects were changed.",
            ));
        }
        fields
            .next()
            .ok_or_else(invalid)?
            .parse::<u8>()
            .map_err(|_| invalid())?;
        if !(0..=END).contains(&old) {
            return Err(invalid());
        }
        let new = old
            .checked_add(offset)
            .filter(|time| (0..=END).contains(time))
            .ok_or(Failure::Line(
                number,
                "Choose an offset that keeps every circle between 0 and 21,600,000 ms.",
            ))?;
        originals.push(old);
        times.push(new);
        if offset != 0 {
            // token borrows the exact original slice, before any playback sorting.
            let start = token.as_ptr() as usize - text.as_ptr() as usize;
            output.extend_from_slice(&bytes[cursor..start]);
            output.extend_from_slice(new.to_string().as_bytes());
            cursor = start + token.len();
        }
    }
    if times.is_empty() {
        return Err(Failure::Empty);
    }
    output.extend_from_slice(&bytes[cursor..]);
    verify(bytes, &originals, &stop)?;
    if offset != 0 {
        verify(&output, &times, &stop)?;
    }
    Ok(Shift {
        bytes: output,
        times,
    })
}
