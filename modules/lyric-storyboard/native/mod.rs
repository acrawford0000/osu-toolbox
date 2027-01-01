//! Offline v1 drafts and silent preview timing shared by both native hosts.
use serde::{Deserialize, Serialize};

mod timing;
pub use timing::parse;
#[cfg(test)]
mod tests;

pub const SOURCE_LIMIT: usize = 128 << 10;
pub const PROJECT_LIMIT: usize = 1 << 20;
const INVALID: &str = "Invalid or unsupported project.";

/// Timing fields stay editable even when incomplete.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub version: u8,
    pub source: String,
    pub offset: String,
    pub tail: String,
    pub style: String,
    pub position: String,
    pub color: String,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            version: 1,
            source: String::new(),
            offset: "0".into(),
            tail: "3000".into(),
            style: "fade".into(),
            position: "bottom".into(),
            color: "#ffffff".into(),
        }
    }
}

impl Project {
    fn validate(&self) -> Result<(), String> {
        if self.version != 1
            || self.source.encode_utf16().count() > SOURCE_LIMIT
            || self.offset.encode_utf16().count() > 32
            || self.tail.encode_utf16().count() > 32
            || !matches!(self.style.as_str(), "cut" | "fade" | "bold")
            || !matches!(self.position.as_str(), "top" | "center" | "bottom")
            || self.color.len() != 7
            || !self.color.starts_with('#')
            || !self.color.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
        {
            return Err(INVALID.into());
        }
        Ok(())
    }

    /// Serialize an editable draft, rejecting invalid settings and oversized fields.
    pub fn to_json(&self) -> Result<String, String> {
        self.validate()?;
        serde_json::to_string(self).map_err(|_| INVALID.into())
    }
}

/// Reject malformed JSON and unsupported drafts before replacing editor state.
pub fn read_project(input: &str) -> Result<Project, String> {
    if input.len() > PROJECT_LIMIT {
        return Err("Project exceeds 1 MiB.".into());
    }
    // Serde also accepts positional arrays for structs. The v1 format requires an object.
    if !input.trim_start().starts_with('{') {
        serde_json::from_str::<serde::de::IgnoredAny>(input)
            .map_err(|_| "Invalid project JSON.")?;
        return Err(INVALID.into());
    }
    let project: Project = serde_json::from_str(input).map_err(|e| {
        if e.is_data() {
            INVALID
        } else {
            "Invalid project JSON."
        }
    })?;
    project.validate()?;
    Ok(project)
}

/// Decode a selected file. Only project JSON may contain unfinished timing.
pub fn open_file(filename: &str, bytes: &[u8]) -> Result<Project, String> {
    let ext = filename.rsplit_once('.').map_or("", |(_, ext)| ext);
    let json = ext.eq_ignore_ascii_case("json");
    if !json
        && !["lrc", "srt", "txt"]
            .iter()
            .any(|s| ext.eq_ignore_ascii_case(s))
    {
        return Err("Choose an LRC, SRT, TXT or project JSON file.".into());
    }
    if bytes.len() > if json { PROJECT_LIMIT } else { SOURCE_LIMIT } {
        return Err("Use a text file up to 128 KiB or project up to 1 MiB.".into());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "Choose a UTF-8 file.")?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if json {
        return read_project(text);
    }
    let project = Project {
        source: text.into(),
        ..Project::default()
    };
    parse(&project)?;
    Ok(project)
}

/// Half-open interval in milliseconds, with a one-based source line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cue {
    pub start: i32,
    pub end: i32,
    pub line: usize,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timeline {
    pub format: &'static str,
    pub cues: Vec<Cue>,
    pub duration: i32,
}

/// Zero-based, inclusive indices into the adjusted preview. Never edit the draft.
pub(crate) struct SubtitleShift {
    pub first: usize,
    pub last: usize,
    pub delta: i32,
}

impl SubtitleShift {
    pub fn preview(&self, cues: &[Cue]) -> String {
        let start = cues[self.first].start;
        let end = cues[self.last].end;
        format!(
            "Before   {} – {}\nAfter      {} – {}",
            clock(start),
            clock(end),
            clock(start + self.delta),
            clock(end + self.delta)
        )
    }
}

impl Timeline {
    pub fn subtitle_shift(
        &self,
        first: i32,
        last: i32,
        shift: &str,
    ) -> Result<SubtitleShift, String> {
        if first < 0 || last < first || last as usize >= self.cues.len() {
            return Err("Choose a first cue before or equal to the last cue.".into());
        }
        let (first, last) = (first as usize, last as usize);
        let delta = timing::integer(shift, -600_000, 600_000, "Shift")?;
        let previous = self.cues[..first].last().map_or(0, |c| c.end);
        let next = self.cues.get(last + 1).map_or(14_400_000, |c| c.start);
        let min = (previous - self.cues[first].start).max(-600_000);
        let max = (next - self.cues[last].end).min(600_000);
        if !(min..=max).contains(&delta) {
            let reason = if delta < min && first == 0 {
                "The first cue would start before zero.".into()
            } else if delta > max && last + 1 == self.cues.len() {
                "The last cue would end after four hours.".into()
            } else {
                format!(
                    "The range would overlap cue {}.",
                    if delta < min { first } else { last + 2 }
                )
            };
            return Err(if min == max {
                format!("{reason} Include adjacent cues or use 0 ms.")
            } else {
                format!("{reason} Use {min} to {max} ms.")
            });
        }
        Ok(SubtitleShift { first, last, delta })
    }

    pub fn current(&self, t: i32) -> Option<&Cue> {
        self.cues
            .get(self.cues.partition_point(|c| c.end <= t))
            .filter(|c| c.start <= t)
    }

    /// Skip the active cue. In a gap, return the most recently ended cue.
    pub fn previous(&self, t: i32) -> Option<&Cue> {
        self.cues[..self.cues.partition_point(|c| c.end <= t)].last()
    }

    pub fn next(&self, t: i32) -> Option<&Cue> {
        self.cues.get(self.cues.partition_point(|c| c.start <= t))
    }
}

impl Cue {
    /// First frame at full opacity.
    pub fn jump(&self, project: &Project) -> i32 {
        self.start + fade(self, project)
    }
}

pub fn clock(t: i32) -> String {
    let t = t.max(0);
    format!("{:02}:{:02}.{:03}", t / 60000, t / 1000 % 60, t % 1000)
}

pub fn fade(c: &Cue, project: &Project) -> i32 {
    if project.style == "cut" {
        0
    } else {
        200.min((c.end - c.start) / 2)
    }
}

pub fn alpha(c: &Cue, t: i32, project: &Project) -> f32 {
    if !(c.start..c.end).contains(&t) {
        return 0.0;
    }
    let f = fade(c, project);
    if f == 0 {
        return 1.0;
    }
    f.min(t - c.start).min(c.end - t) as f32 / f as f32
}
