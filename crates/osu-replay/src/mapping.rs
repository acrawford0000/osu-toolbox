//! Lossless, offline edits to saved beatmaps across all four rulesets.
use crate::{Error, beatmap_with_cancel};

const LIMIT: usize = 8 << 20;
const END: i32 = 21_600_000;

/// A complete proposed file with object times in **source order**, including ties.
#[derive(Debug)]
pub struct Shift {
    /// Unchanged source bytes except for the approved timestamp fields.
    pub bytes: Vec<u8>,
    /// Proposed start times in milliseconds for each original object.
    pub times: Vec<f64>,
    /// Verified end times, including slider repeats.
    pub ends: Vec<f64>,
    /// Native file object types in the same order as the times.
    pub kinds: Vec<&'static str>,
}

/// User-facing diagnostics contain line numbers but no input text.
#[derive(Debug, thiserror::Error)]
pub enum Failure {
    /// Unsupported or malformed input at a particular source line.
    #[error("Line {0}: {1}")]
    Line(usize, &'static str),
    /// No editable records.
    #[error("Choose a difficulty with at least one hit object.")]
    Empty,
    /// A read or edit exceeded a budget or couldn't be verified.
    #[error("Check the map format and size (8 MiB, 40,000 objects maximum).")]
    Invalid,
    /// Interrupted by the caller.
    #[error("Preview cancelled.")]
    Cancelled,
}

struct Row {
    line: usize,
    kind: &'static str,
    start: f64,
    end: Option<f64>,
}

struct Writer<'a> {
    bytes: &'a [u8],
    output: Vec<u8>,
    cursor: usize,
    offset: i32,
}

impl Writer<'_> {
    // Edit only the integral part. Lazer's decimal suffix must survive byte for byte.
    fn timestamp(&mut self, token: &str, line: usize, lazer: bool) -> Result<f64, Failure> {
        let invalid = || Failure::Line(line, "Check the hit object's start and end times.");
        let (whole, decimal) = match token.split_once('.') {
            Some((whole, digits))
                if lazer && !digits.is_empty() && digits.bytes().all(|c| c.is_ascii_digit()) =>
            {
                (whole, digits)
            }
            Some(_) => return Err(invalid()),
            None => (token, ""),
        };
        let old = whole.parse::<i32>().map_err(|_| invalid())?;
        let max = END - i32::from(decimal.bytes().any(|c| c != b'0'));
        if token.starts_with('-') || !(0..=max).contains(&old) {
            return Err(invalid());
        }
        let new = old
            .checked_add(self.offset)
            .filter(|t| (0..=max).contains(t))
            .ok_or(Failure::Line(
                line,
                "Keep all start and end times between 0 and 21,600,000 ms.",
            ))?;
        if self.offset != 0 {
            let start = whole.as_ptr() as usize - self.bytes.as_ptr() as usize;
            self.output
                .extend_from_slice(&self.bytes[self.cursor..start]);
            self.output.extend_from_slice(new.to_string().as_bytes());
            self.cursor = start + whole.len();
        }
        token.parse::<f64>().map_err(|_| invalid())
    }
}

fn verify(
    bytes: &[u8],
    rows: &[Row],
    order: &[usize],
    offset: i32,
    stop: &impl Fn() -> bool,
) -> Result<Vec<f64>, Failure> {
    let chart = beatmap_with_cancel(bytes, stop).map_err(|e| match e {
        Error::Cancelled => Failure::Cancelled,
        _ => Failure::Invalid,
    })?;
    if chart.objects.len() != rows.len() {
        return Err(Failure::Invalid);
    }
    let mut ends = vec![0.; rows.len()];
    for (object, &index) in chart.objects.iter().zip(order) {
        let row = &rows[index];
        if object.kind != row.kind
            || (object.time - (row.start + f64::from(offset))).abs() > 1e-7
            || row
                .end
                .is_some_and(|end| (object.end - (end + f64::from(offset))).abs() > 1e-7)
        {
            return Err(Failure::Line(
                row.line,
                if row.kind == "slider" && offset != 0 {
                    "This offset changes a slider's duration. Try a smaller offset."
                } else {
                    "Could not verify this object's timing."
                },
            ));
        }
        ends[index] = object.end;
    }
    Ok(ends)
}

/// Add whole milliseconds to every hit object. Zero validates without normalizing.
///
/// ```
/// let input = b"osu file format v14\n[HitObjects]\n64,64,100,1,0\n";
/// let edit = osu_replay::mapping::shift(input, 12, || false)?;
/// assert_eq!(edit.times, [112.0]);
/// # Ok::<_, osu_replay::mapping::Failure>(())
/// ```
///
/// # Errors
/// Rejects malformed objects, slider duration changes, ambiguous sections, invalid times, unsupported
/// versions and modes, cancellation and files outside playback bounds.
pub fn shift(bytes: &[u8], offset: i32, stop: impl Fn() -> bool) -> Result<Shift, Failure> {
    if bytes.len() > LIMIT {
        return Err(Failure::Invalid);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Failure::Invalid)?;
    let mut writer = Writer {
        bytes,
        output: Vec::with_capacity(bytes.len()),
        cursor: 0,
        offset,
    };
    let mut rows = Vec::new();
    let mut format = None;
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
        if format.is_none() {
            format = line
                .strip_prefix("osu file format v")
                .and_then(|s| s.trim().parse::<u8>().ok())
                .filter(|v| matches!(v, 1..=14 | 128));
            if format.is_none() {
                return Err(Failure::Line(
                    number,
                    "Choose an osu! file in format v1–14 or v128.",
                ));
            }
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
            if mode || !matches!(value.trim(), "0" | "1" | "2" | "3") {
                return Err(Failure::Line(number, "Use one game mode between 0 and 3."));
            }
            mode = true;
        }
        if section != "[HitObjects]" {
            continue;
        }
        if rows.len() >= 40_000 {
            return Err(Failure::Invalid);
        }
        // The shared playback decoder validates coordinates, sound, curves and spans.
        let invalid = || Failure::Line(number, "Check the hit object fields.");
        let mut fields = line.split(',');
        let lazer = format == Some(128);
        let start = writer.timestamp(fields.nth(2).ok_or_else(invalid)?, number, lazer)?;
        let flags = fields
            .next()
            .ok_or_else(invalid)?
            .parse::<u8>()
            .map_err(|_| invalid())?;
        let kind = match flags & (1 | 2 | 8 | 128) {
            1 => "circle",
            2 => "slider",
            8 => "spinner",
            128 => "hold",
            _ => return Err(invalid()),
        };
        let end = if matches!(kind, "spinner" | "hold") {
            let field = fields.nth(1).ok_or_else(invalid)?;
            let token = if kind == "hold" {
                field.split_once(':').map_or(field, |(time, _)| time)
            } else {
                field
            };
            let end = writer.timestamp(token, number, lazer)?;
            if end < start {
                return Err(Failure::Line(number, "The end time precedes the start."));
            }
            Some(end)
        } else {
            None
        };
        rows.push(Row {
            line: number,
            kind,
            start,
            end,
        });
    }
    if rows.is_empty() {
        return Err(Failure::Empty);
    }
    writer.output.extend_from_slice(&bytes[writer.cursor..]);
    // Playback uses a stable time sort. Retain file order for ties and every UI row.
    let mut order: Vec<_> = (0..rows.len()).collect();
    order.sort_by(|&a, &b| rows[a].start.total_cmp(&rows[b].start));
    let mut ends = verify(bytes, &rows, &order, 0, &stop)?;
    if offset != 0 {
        // A slider's end is implicit. Moving its head across a tempo or speed
        // change can alter its duration even though the path is untouched.
        for (row, end) in rows.iter_mut().zip(&ends) {
            if row.kind == "slider" {
                row.end = Some(*end);
            }
        }
        ends = verify(&writer.output, &rows, &order, offset, &stop)?;
    }
    Ok(Shift {
        bytes: writer.output,
        times: rows
            .iter()
            .map(|row| row.start + f64::from(offset))
            .collect(),
        kinds: rows.iter().map(|row| row.kind).collect(),
        ends,
    })
}
