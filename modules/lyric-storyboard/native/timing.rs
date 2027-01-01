use super::{Cue, Project, SOURCE_LIMIT, Timeline};

const LIMIT: usize = 500;
const LENGTH: &str = "Use up to three lines and 320 characters per cue.";

fn problem(line: usize, reason: &str) -> String {
    format!("Line {line} · {reason}")
}

fn whitespace(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}
fn trim(s: &str) -> &str {
    s.trim_matches(whitespace)
}
fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}
fn unsigned(s: &str) -> &str {
    s.strip_prefix(['+', '-']).unwrap_or(s)
}

pub(super) fn integer(s: &str, min: i32, max: i32, label: &str) -> Result<i32, String> {
    let raw = trim(s);
    let digits_only = unsigned(raw);
    if s.encode_utf16().count() <= 32
        && digits_only.len() <= 9
        && digits(digits_only)
        && let Ok(n) = raw.parse::<i32>()
        && (min..=max).contains(&n)
    {
        return Ok(n);
    }
    Err(format!(
        "{label} must be a whole number from {min} to {max} ms."
    ))
}

fn number(s: &str, min: usize, max: usize) -> Option<i32> {
    if !(min..=max).contains(&s.len()) || !digits(s) {
        return None;
    }
    s.parse().ok()
}

fn seconds(s: &str, srt: bool) -> Option<i32> {
    let (secs, ms) = match s.split_once(if srt { ['.', ','] } else { ['.', ':'] }) {
        Some((secs, f)) => (
            secs,
            number(f, if srt { 3 } else { 1 }, 3)? * [0, 100, 10, 1][f.len()],
        ),
        None if !srt => (s, 0),
        _ => return None,
    };
    let secs = number(secs, 2, 2)?;
    (secs < 60).then_some(secs * 1000 + ms)
}

fn srt_clock(s: &str) -> Option<i32> {
    let (h, rest) = trim(s).split_once(':')?;
    let (m, s) = rest.split_once(':')?;
    let m = number(m, 2, 2)?;
    if m >= 60 {
        return None;
    }
    Some((number(h, 2, 2)? * 60 + m) * 60000 + seconds(s, true)?)
}

fn srt(lines: &[&str]) -> Result<Vec<Cue>, String> {
    let mut cues = Vec::new();
    let mut rows = lines.iter().copied().enumerate().peekable();
    while let Some((i, row)) = rows.next() {
        if row.is_empty() {
            continue;
        }
        let (i, row) = if digits(row) {
            rows.next().unwrap_or((i + 1, ""))
        } else {
            (i, row)
        };
        let line = i + 1;
        let (start, end) = row
            .split_once("-->")
            .and_then(|(a, b)| Some((srt_clock(a)?, srt_clock(b)?)))
            .ok_or_else(|| problem(line, "Expected HH:MM:SS,mmm --> HH:MM:SS,mmm."))?;
        let mut text = String::new();
        while let Some((j, body)) = rows.next_if(|(_, s)| !s.is_empty()) {
            if body.contains("-->") {
                return Err(problem(j + 1, "Separate SRT cues with a blank line."));
            }
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(body);
        }
        if text.is_empty() {
            return Err(problem(line, "Add text after the time range."));
        }
        if cues.len() == LIMIT {
            return Err(problem(line, "Use up to 500 cues."));
        }
        cues.push(Cue {
            start,
            end,
            text,
            line,
        });
    }
    Ok(cues)
}

fn stamp(s: &str) -> Option<(i32, &str)> {
    let (tag, rest) = s.strip_prefix('[')?.split_once(']')?;
    let (m, s) = tag.split_once(':')?;
    Some((
        number(m, 1, 3)? * 60000 + seconds(s, false)?,
        rest.trim_start_matches(whitespace),
    ))
}

fn lrc(lines: &[&str], tail: i32) -> Result<Vec<Cue>, String> {
    let mut stamps = Vec::new();
    let mut advance = None;
    for (i, &row) in lines.iter().enumerate() {
        let line = i + 1;
        if row.is_empty() {
            continue;
        }
        if let Some((key, value)) = row
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .and_then(|s| s.split_once(':'))
        {
            if !value.contains(']')
                && [
                    "ar", "al", "ti", "au", "by", "re", "ve", "length", "tool", "id",
                ]
                .iter()
                .any(|k| key.eq_ignore_ascii_case(k))
            {
                continue;
            }
            if key.eq_ignore_ascii_case("offset") && digits(unsigned(trim(value))) {
                if advance.is_some() {
                    return Err(problem(line, "Use only one offset tag."));
                }
                advance = Some(integer(trim(value), -600000, 600000, "LRC offset")?);
                continue;
            }
        }
        let mut text = row;
        let mut times = Vec::new();
        while let Some((t, rest)) = stamp(text) {
            if times.len() + stamps.len() >= LIMIT {
                return Err(problem(line, "Use up to 500 timestamps."));
            }
            times.push(t);
            text = rest;
        }
        if times.is_empty()
            || text
                .strip_prefix('[')
                .and_then(|s| s.split_once(':'))
                .is_some_and(|(m, _)| digits(m))
        {
            return Err(problem(
                line,
                "Start each line with [mm:ss.xx] or use SRT time ranges.",
            ));
        }
        if text.split('<').skip(1).any(|s| {
            s.split_once(':').is_some_and(|(m, s)| {
                digits(m) && s.as_bytes().first().is_some_and(u8::is_ascii_digit)
            })
        }) {
            return Err(problem(line, "Remove word timing tags to use line timing."));
        }
        // Borrow until validation so repeated stamps cannot multiply a large input.
        stamps.extend(times.into_iter().map(|t| (t, line, text)));
    }
    stamps.sort_by_key(|s| s.0);
    let mut cues: Vec<Cue> = Vec::with_capacity(stamps.len());
    for (t, line, text) in stamps {
        let start = t - advance.unwrap_or(0);
        if let Some(prev) = cues.last_mut() {
            if start > prev.start {
                prev.end = prev.end.min(start);
            } else if !text.is_empty() {
                return Err(problem(
                    line,
                    "Two cues start together. Combine their text.",
                ));
            }
        }
        if text.is_empty() {
            continue;
        }
        if text.encode_utf16().count() > 320 {
            return Err(problem(line, LENGTH));
        }
        cues.push(Cue {
            start,
            end: i32::MAX,
            line,
            text: text.into(),
        });
    }
    if let Some(last) = cues.last_mut().filter(|c| c.end == i32::MAX) {
        last.end = last.start + tail;
    }
    Ok(cues)
}

/// Parse LRC or SRT, rejecting invalid timing, overlaps and unsupported text.
pub fn parse(p: &Project) -> Result<Timeline, String> {
    if p.source.encode_utf16().count() > SOURCE_LIMIT {
        return Err("Use up to 131,072 characters.".into());
    }
    if p.source.bytes().any(|b| matches!(b,0..=8|11|12|14..=31)) {
        return Err("Use plain UTF-8 text.".into());
    }
    let offset = integer(&p.offset, -600000, 600000, "Offset")?;
    let normalized = p.source.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<_> = normalized.split('\n').map(trim).collect();
    let (format, mut cues) = if lines
        .iter()
        .find(|l| !l.is_empty())
        .is_some_and(|l| l.starts_with('['))
    {
        ("LRC", lrc(&lines, integer(&p.tail, 1, 60000, "Last cue")?)?)
    } else {
        ("SRT", srt(&lines)?)
    };
    if cues.is_empty() {
        return Err("Add a timestamp and text to preview.".into());
    }
    cues.sort_by_key(|c| c.start);
    let mut duration = 0;
    for c in &mut cues {
        c.start += offset;
        c.end += offset;
        if c.start < 0 {
            return Err(problem(c.line, "Starts before zero. Increase the offset."));
        }
        if c.end <= c.start || c.end > 14400000 {
            return Err(problem(
                c.line,
                "End after the start and within four hours.",
            ));
        }
        if duration > c.start {
            return Err(problem(
                c.line,
                "Overlapping cues. End the earlier cue first.",
            ));
        }
        if c.text.encode_utf16().count() > 320 || c.text.lines().count() > 3 {
            return Err(problem(c.line, LENGTH));
        }
        duration = c.end;
    }
    Ok(Timeline {
        format,
        cues,
        duration,
    })
}
