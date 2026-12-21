//! Validate native rows, bound expanded results and resolve store references.

use crate::Error;
#[cfg(test)]
use crate::checkpoint;
#[cfg(test)]
use serde::Deserialize;
use serde::Serialize;
#[cfg(test)]
use std::io::{BufRead, Read};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

pub(crate) const MAX_OUTPUT: u64 = 256 * 1024 * 1024;
const MAX_RECORD: u64 = 256 * 1024;
pub(crate) const MAX_SCORES: usize = 500_000;
pub(crate) const MAX_MAPS: usize = 500_000;

/// Scores from one snapshot.
#[derive(Default, Debug, PartialEq)]
#[non_exhaustive]
pub struct Scores {
    /// Realm schema version.
    pub schema: u64,
    /// Non-deleted plays.
    pub rows: Vec<Score>,
}

/// A lazer play with the original statistics and calculation inputs.
#[derive(Debug, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Score {
    /// Local score ID, without a source prefix.
    pub id: String,
    /// Whether this play uses legacy scoring.
    pub legacy: bool,
    /// Legacy online score ID, when recorded.
    pub legacy_id: Option<String>,
    /// Modern online score ID, when recorded.
    pub online_id: Option<String>,
    /// Online player ID, excluding anonymous placeholders.
    pub player_id: Option<u64>,
    /// Player display name.
    pub player: String,
    /// Play timestamp in UTC.
    pub date: String,
    /// Official ruleset ID.
    pub mode: u8,
    /// Legacy MD5 when available.
    pub map_hash: String,
    /// SHA-256 from the score.
    pub map_sha: String,
    /// Beatmap reference in the local store.
    pub map_path: Option<String>,
    /// Background reference in the local store.
    pub artwork: Option<String>,
    /// Localized song title.
    pub title: String,
    /// Localized artist.
    pub artist: String,
    /// Original romanized title.
    pub title_romanized: Option<String>,
    /// Original romanized artist.
    pub artist_romanized: Option<String>,
    /// Difficulty name.
    pub difficulty: String,
    /// Beatmap author.
    pub mapper: String,
    /// Recorded judgement counts.
    pub stats: HashMap<String, u32>,
    /// Maximum judgement counts.
    pub maximum: HashMap<String, u32>,
    /// Original mod array with per-mod settings.
    pub mods: serde_json::Value,
    /// Longest combo.
    pub combo: u32,
    /// Total score.
    pub raw_score: u64,
    /// Original legacy score.
    pub legacy_score: Option<u64>,
    /// Recorded accuracy, as a percentage.
    pub accuracy: f64,
}

/// Media references from one snapshot.
#[derive(Default, Debug, PartialEq)]
#[non_exhaustive]
pub struct Media {
    /// Realm schema version.
    pub schema: u64,
    /// Indexed plays, including those with no saved replay.
    pub rows: Vec<Replay>,
    /// Beatmap audio references.
    pub audio: Vec<Audio>,
    /// Beatmap files and associated media.
    pub maps: Vec<Map>,
}

/// Replay reference for one local score.
#[derive(Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(Deserialize))]
#[non_exhaustive]
pub struct Replay {
    /// Score ID prefixed with `lazer:`.
    pub id: String,
    /// Replay path when available.
    pub path: Option<String>,
}

/// Audio reference for a beatmap.
#[derive(Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(Deserialize))]
#[non_exhaustive]
pub struct Audio {
    /// Beatmap MD5 or SHA-256.
    pub hash: String,
    /// Audio file path.
    pub path: String,
}

/// Beatmap and associated media references.
#[derive(Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(Deserialize))]
#[non_exhaustive]
pub struct Map {
    /// Beatmap file path.
    pub path: String,
    /// Audio file path.
    pub audio: Option<String>,
    /// Background image path.
    pub background: Option<String>,
    /// Local GUID of a linked, active set, when the snapshot can establish one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_id: Option<String>,
    /// Whether the linked set is waiting for deletion. Historical media may still exist.
    #[serde(default)]
    pub delete_pending: bool,
}

pub(crate) fn hash(value: &str, length: usize) -> bool {
    value.len() == length && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn reference_path(root: &Path, digest: &str) -> Result<PathBuf, Error> {
    if !hash(digest, 64) {
        return Err(Error::Invalid);
    }
    Ok(root
        .join("files")
        .join(&digest[..1])
        .join(&digest[..2])
        .join(digest))
}

/// Locate a regular, unlinked file in a selected lazer installation by SHA-256.
/// The caller must verify the bytes against the digest before using them.
#[must_use]
pub fn store_file(root: &Path, digest: &str) -> Option<PathBuf> {
    if !root.is_absolute() {
        return None;
    }
    osu_media::safe_file(root, &reference_path(root, digest).ok()?)
}

fn reference(root: &Path, digest: &str) -> Result<String, Error> {
    reference_path(root, digest)?
        .into_os_string()
        .into_string()
        .map_err(|_| Error::Source)
}

fn optional(root: &Path, digest: &mut Option<String>) -> Result<(), Error> {
    *digest = digest.as_deref().map(|v| reference(root, v)).transpose()?;
    Ok(())
}

/// Count bytes without allocating an intermediate JSON string. This keeps
/// the old per-record and total export bounds, including path expansion.
pub(crate) struct Budget {
    total: u64,
    expanded: u64,
    overhead: u64,
}

impl Budget {
    pub(crate) fn new(root: &Path, schema: u64) -> Self {
        let framing = schema.to_string().len() as u64 + 6;
        let overhead = 3 * (root.as_os_str().len() as u64 + 16);
        Self {
            total: framing,
            expanded: framing + 2 * overhead,
            overhead,
        }
    }

    pub(crate) fn charge(&mut self, entry: &impl Serialize) -> Result<(), Error> {
        let mut count = Count(1);
        serde_json::to_writer(&mut count, entry).map_err(|_| Error::Limit)?;
        self.total += count.0;
        self.expanded += count.0 + self.overhead;
        if self.total > MAX_OUTPUT || self.expanded > 2 * MAX_OUTPUT {
            return Err(Error::Limit);
        }
        Ok(())
    }
}

struct Count(u64);
impl std::io::Write for Count {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 += bytes.len() as u64;
        if self.0 > MAX_RECORD {
            return Err(std::io::ErrorKind::FileTooLarge.into());
        }
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
pub(crate) trait Export: Sized {
    const ARG: &'static str;
    const FILE: &'static str = "export.ndjson";
    fn new(schema: u64) -> Self;
    fn push(&mut self, root: &Path, line: &[u8]) -> Result<(), Error>;
}

#[cfg(test)]
impl Export for Scores {
    const ARG: &'static str = "--scores";

    fn new(schema: u64) -> Self {
        Self {
            schema,
            ..Self::default()
        }
    }

    fn push(&mut self, root: &Path, line: &[u8]) -> Result<(), Error> {
        self.accept(
            root,
            serde_json::from_slice(line).map_err(|_| Error::Invalid)?,
        )
    }
}

impl Scores {
    pub(crate) fn accept(&mut self, root: &Path, mut row: Score) -> Result<(), Error> {
        if self.rows.len() >= MAX_SCORES {
            return Err(Error::Limit);
        }
        if row.id.is_empty()
            || row.id.len() > 128
            || row.mode > 3
            || !row.accuracy.is_finite()
            || !(0.0..=100.0).contains(&row.accuracy)
            || !row.map_hash.is_empty() && !hash(&row.map_hash, 32)
            || !row.map_sha.is_empty() && !hash(&row.map_sha, 64)
            || row
                .map_path
                .as_ref()
                .is_some_and(|digest| *digest != row.map_sha)
            || row.mods.as_array().is_none_or(|mods| mods.len() > 128)
            || row.stats.len() > 256
            || row.maximum.len() > 256
            || row
                .stats
                .values()
                .chain(row.maximum.values())
                .any(|&count| count > 100_000_000)
        {
            return Err(Error::Invalid);
        }
        optional(root, &mut row.map_path)?;
        optional(root, &mut row.artwork)?;
        self.rows.push(row);
        Ok(())
    }
}

#[derive(Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(Deserialize))]
#[serde(rename_all = "camelCase")]
pub(crate) enum Item {
    Replay(Replay),
    Audio(Audio),
    Map(Map),
}

#[cfg(test)]
impl Export for Media {
    const ARG: &'static str = "--replays";

    fn new(schema: u64) -> Self {
        Self {
            schema,
            ..Self::default()
        }
    }

    fn push(&mut self, root: &Path, line: &[u8]) -> Result<(), Error> {
        self.accept(
            root,
            serde_json::from_slice(line).map_err(|_| Error::Invalid)?,
        )
    }
}

impl Media {
    pub(crate) fn accept(&mut self, root: &Path, item: Item) -> Result<(), Error> {
        match item {
            Item::Replay(mut value) => {
                if self.rows.len() >= MAX_SCORES {
                    return Err(Error::Limit);
                }
                if !value.id.starts_with("lazer:") || !(7..=134).contains(&value.id.len()) {
                    return Err(Error::Invalid);
                }
                optional(root, &mut value.path)?;
                self.rows.push(value);
            }
            Item::Audio(mut value) => {
                if self.audio.len() >= MAX_MAPS {
                    return Err(Error::Limit);
                }
                if !hash(&value.hash, 32) && !hash(&value.hash, 64) {
                    return Err(Error::Invalid);
                }
                value.path = reference(root, &value.path)?;
                self.audio.push(value);
            }
            Item::Map(mut value) => {
                if self.maps.len() >= MAX_MAPS {
                    return Err(Error::Limit);
                }
                value.path = reference(root, &value.path)?;
                optional(root, &mut value.audio)?;
                optional(root, &mut value.background)?;
                self.maps.push(value);
            }
        }
        Ok(())
    }
}

/// First line is the numeric schema. Last line is a mandatory null sentinel.
/// A failed or truncated read must never look like a smaller valid library.
#[cfg(test)]
pub(crate) fn decode<T: Export>(
    mut input: impl BufRead,
    root: &Path,
    cancelled: &mut impl FnMut() -> bool,
) -> Result<T, Error> {
    let mut result: Option<T> = None;
    let mut line = Vec::new();
    let mut size = 0;
    // Charge for up to three absolute path prefixes per record as well as wire bytes.
    let overhead = root.as_os_str().len() as u64 + 16;
    let mut expanded = 0_u64;
    for index in 0..=MAX_SCORES + 2 * MAX_MAPS + 1 {
        if index.is_multiple_of(128) {
            checkpoint(cancelled)?;
        }
        line.clear();
        let read = input
            .by_ref()
            .take(MAX_RECORD + 1)
            .read_until(b'\n', &mut line)
            .map_err(|_| Error::Workspace)? as u64;
        size += read;
        expanded += read + 3 * overhead;
        if read > MAX_RECORD || size > MAX_OUTPUT || expanded > 2 * MAX_OUTPUT {
            return Err(Error::Limit);
        }
        if line.pop() != Some(b'\n') {
            return Err(Error::Invalid);
        }
        if let Some(rows) = &mut result {
            if line == b"null" {
                if !input.fill_buf().map_err(|_| Error::Workspace)?.is_empty() {
                    return Err(Error::Invalid);
                }
                return result.ok_or(Error::Invalid);
            }
            rows.push(root, &line)?;
        } else {
            result = Some(T::new(
                serde_json::from_slice(&line).map_err(|_| Error::Schema)?,
            ));
        }
    }
    Err(Error::Limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(bytes: &[u8]) -> Result<Media, Error> {
        decode(bytes, Path::new("fixture"), &mut || false)
    }

    #[test]
    fn empty_result_requires_a_complete_message() {
        assert_eq!(parse(b"42\nnull\n").expect("empty export").schema, 42);
        assert_eq!(parse(b"n/a\nnull\n").err(), Some(Error::Schema));
        for truncated in ["", "42", "42\n", "42\nnull", "42\nnull\n{}\n"] {
            assert_eq!(parse(truncated.as_bytes()).err(), Some(Error::Invalid));
        }
    }

    #[test]
    fn limits_one_record_even_without_a_terminator() {
        assert_eq!(
            parse(&vec![b'a'; MAX_RECORD as usize + 5]).err(),
            Some(Error::Limit)
        );
    }

    #[test]
    fn store_paths_require_hashes() {
        for reference in ["../outside", "C:/outside", "abc", &"g".repeat(64)] {
            let line = serde_json::json!({"map":{"path":reference}});
            assert_eq!(
                parse(format!("42\n{line}\nnull\n").as_bytes()).err(),
                Some(Error::Invalid)
            );
        }
    }

    #[test]
    fn interruption_discards_an_incomplete_index() {
        let records = "{\"replay\":{\"id\":\"lazer:score\",\"path\":null}}\n".repeat(150);
        let source = format!("42\n{records}null\n");
        let mut seen = false;
        let parsed: Result<Media, _> = decode(source.as_bytes(), Path::new("fixture"), &mut || {
            std::mem::replace(&mut seen, true)
        });
        assert_eq!(parsed.err(), Some(Error::Cancelled));
    }
}
