//! The metadata subset of Score Explorer's .osu reader, independently of disk access.

use crate::MAX_MAP_BYTES;
use std::{
    io::{self, ErrorKind},
    path::PathBuf,
};

const MAX_FIELD_BYTES: usize = 4096;

/// Display metadata and original revision of an osu! beatmap.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Metadata {
    /// Lowercase MD5 of the exact file bytes for matching osu! revisions.
    pub hash: String,
    /// Positive online difficulty ID, absent on unsubmitted or unnumbered maps.
    pub beatmap_id: Option<u32>,
    /// Positive online set ID for grouping selected difficulties during export.
    pub set_id: Option<u32>,
    /// Native ruleset, from standard (0) through mania (3). Omitted modes are standard.
    pub mode: u8,
    /// Unicode title when available, otherwise the romanized title.
    pub title: String,
    /// Unicode artist when available, otherwise the romanized artist.
    pub artist: String,
    /// Original Title field, if nonblank.
    pub title_romanized: Option<String>,
    /// Original Artist field, if nonblank.
    pub artist_romanized: Option<String>,
    /// Difficulty name from the Version field.
    pub difficulty: String,
    /// Creator of this difficulty.
    pub mapper: String,
    /// Audio path relative to this beatmap's folder. Existence is checked separately.
    pub audio: Option<PathBuf>,
    /// Background path relative to this beatmap's folder, when safe to resolve.
    pub background: Option<PathBuf>,
}

/// Convert a quoted or plain .osu filename into a relative path on either OS.
///
/// Unsafe or missing references yield None. Resolve the result with
/// [crate::safe_file] before use, including after loading a cached path.
#[must_use]
pub fn relative_asset(value: &str) -> Option<PathBuf> {
    if value.len() > MAX_FIELD_BYTES {
        return None;
    }
    let value = value.trim();
    let value = if let Some(quoted) = value.strip_prefix('"') {
        quoted.strip_suffix('"')?
    } else {
        value
    };
    if value.is_empty() || value.contains([':', '"']) || value.chars().any(char::is_control) {
        return None;
    }
    let mut relative = PathBuf::new();
    for part in value.split(['/', '\\']) {
        if part == "." {
            continue;
        }
        // Trailing dots and spaces can be normalized away by Windows.
        if part.is_empty() || part.ends_with(['.', ' ']) {
            return None;
        }
        relative.push(part);
    }
    (!relative.as_os_str().is_empty()).then_some(relative)
}

fn background(line: &str) -> Option<&str> {
    let mut event = line.splitn(3, ',');
    if !matches!(event.next()?.trim(), "0" | "Background") {
        return None;
    }
    event.next()?;
    let entry = event.next()?.trim_start();
    if let Some(quoted) = entry.strip_prefix('"') {
        let (name, rest) = quoted.split_once('"')?;
        if !rest.trim_start().starts_with(',') && !rest.trim().is_empty() {
            return None;
        }
        Some(name)
    } else {
        entry.split(',').next()
    }
}

fn invalid() -> io::Error {
    io::Error::new(
        ErrorKind::InvalidData,
        "invalid or incomplete beatmap metadata",
    )
}

/// Extract display fields and safe asset names without decoding hit objects or media.
///
/// The input must be UTF-8, optionally with a BOM. Read only the fields needed by
/// the index. Preserve colons inside values and commas in quoted background names.
/// A missing or unsafe media field leaves the other metadata available.
///
/// # Errors
///
/// Returns [ErrorKind::FileTooLarge] above [MAX_MAP_BYTES] or [ErrorKind::InvalidData]
/// for invalid encoding, unsupported headers (expected v1–14 or v128), missing title
/// and artist, invalid mode, or relevant fields exceeding 4096 bytes.
///
/// # Examples
///
/// ```
/// let map = osu_media::parse(b"osu file format v14\n[Metadata]\nTitle:Song\n")?;
/// assert_eq!(map.hash, "fd504c8ed931e77a3dcfce8330f23a40");
/// assert_eq!(map.mode, 0);
/// # Ok::<_, std::io::Error>(())
/// ```
pub fn parse(bytes: &[u8]) -> io::Result<Metadata> {
    if bytes.len() > MAX_MAP_BYTES {
        return Err(ErrorKind::FileTooLarge.into());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| invalid())?;
    let mut lines = text.trim_start_matches('\u{feff}').lines().map(str::trim);
    let header = lines
        .find(|s| !s.is_empty() && !s.starts_with("//"))
        .ok_or_else(invalid)?;
    let version = header
        .strip_prefix("osu file format v")
        .and_then(|v| v.split("//").next()?.trim().parse::<u8>().ok());
    if !matches!(version, Some(1..=14 | 128)) || text.contains('\0') {
        return Err(invalid());
    }

    let mut section = "";
    let mut mode = 0;
    let mut beatmap_id = None;
    let mut set_id = None;
    let (mut title, mut title_unicode, mut artist, mut artist_unicode) = (None, None, None, None);
    let (mut mapper, mut difficulty, mut audio, mut image) = (None, None, None, None);
    for line in lines {
        if line.starts_with('[') {
            section = line;
            continue;
        }
        if section == "[Events]" {
            if let Some(name) = background(line) {
                image = Some(name);
            }
            continue;
        }
        if !matches!(section, "[Metadata]" | "[General]") {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        let field = match (section, key.trim()) {
            ("[Metadata]", "Title") => &mut title,
            ("[Metadata]", "TitleUnicode") => &mut title_unicode,
            ("[Metadata]", "Artist") => &mut artist,
            ("[Metadata]", "ArtistUnicode") => &mut artist_unicode,
            ("[Metadata]", "Creator") => &mut mapper,
            ("[Metadata]", "Version") => &mut difficulty,
            ("[Metadata]", "BeatmapSetID") => {
                set_id = value.parse::<u32>().ok().filter(|id| *id > 0);
                continue;
            }
            ("[Metadata]", "BeatmapID") => {
                beatmap_id = value.parse::<u32>().ok().filter(|id| *id > 0);
                continue;
            }
            ("[General]", "AudioFilename") => &mut audio,
            ("[General]", "Mode") => {
                let [digit @ b'0'..=b'3'] = value.as_bytes() else {
                    return Err(invalid());
                };
                mode = digit - b'0';
                continue;
            }
            _ => continue,
        };
        if value.len() > MAX_FIELD_BYTES {
            return Err(invalid());
        }
        *field = (!value.is_empty()).then_some(value);
    }
    let display_title = title_unicode.or(title);
    let display_artist = artist_unicode.or(artist);
    if display_title.is_none() && display_artist.is_none() {
        return Err(invalid());
    }
    Ok(Metadata {
        hash: format!("{:x}", md5::compute(bytes)),
        beatmap_id,
        set_id,
        mode,
        title: display_title.unwrap_or_default().into(),
        artist: display_artist.unwrap_or_default().into(),
        title_romanized: title.map(String::from),
        artist_romanized: artist.map(String::from),
        difficulty: difficulty.unwrap_or_default().into(),
        mapper: mapper.unwrap_or_default().into(),
        audio: audio.and_then(relative_asset),
        background: image.and_then(relative_asset),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn exact_bytes_and_names_survive_unicode_and_quoted_commas() -> io::Result<()> {
        let fixture = "\u{feff}osu file format v14\r\n[General]\r\nMode:3\r\nAudioFilename:\"Samples\\song.ogg\"\r\n\
            [Metadata]\r\nTitle:Song\r\nTitleUnicode:曲\r\nArtist:Composer: Remix\r\nArtistUnicode:  \r\n\
            Version:Hard\r\nCreator:Designer\r\n[Events]\r\nBackground,0,\"art, day.jpg\",0,0\r\n\
            Video,0,\"night.mp4\"\r\n[HitObjects]\r\nTitle:ignored\r\n";
        let parsed = parse(fixture.as_bytes())?;

        assert_eq!(parsed.mode, 3);
        assert_eq!(parsed.title, "曲");
        assert_eq!(parsed.title_romanized.as_deref(), Some("Song"));
        assert_eq!(parsed.artist, "Composer: Remix");
        assert_eq!(parsed.artist_romanized.as_deref(), Some("Composer: Remix"));
        assert_eq!(parsed.difficulty, "Hard");
        assert_eq!(parsed.mapper, "Designer");
        assert_eq!(parsed.audio.as_deref(), Some(Path::new("Samples/song.ogg")));
        assert_eq!(
            parsed.background.as_deref(),
            Some(Path::new("art, day.jpg"))
        );
        let normalized = parse(fixture.replace("\r\n", "\n").as_bytes())?;
        assert_ne!(normalized.hash, parsed.hash);
        Ok(())
    }

    #[test]
    fn only_positive_metadata_difficulty_ids_are_online() -> io::Result<()> {
        for (value, expected) in [
            ("123", Some(123)),
            ("-1", None),
            ("0", None),
            ("invalid", None),
            ("4294967296", None),
        ] {
            let chart = format!(
                "osu file format v14\n[General]\nBeatmapID:42\n[Metadata]\nTitle:Song\nBeatmapSetID:7\nBeatmapID:{value}\n"
            );
            assert_eq!(parse(chart.as_bytes())?.beatmap_id, expected);
        }
        Ok(())
    }

    #[test]
    fn lazer_format_is_recognized_by_header_even_in_a_stable_folder() -> io::Result<()> {
        let data = b"osu file format v128\n[General]\nMode:3\nAudioFilename:audio.ogg\n\
                     [Metadata]\nTitle:Edit\nArtist:Example\nVersion:Another\n\
                     [HitObjects]\n163.25,128,1500.5,1,0\n";
        let map = parse(data)?;
        assert_eq!(map.mode, 3);
        assert_eq!(map.difficulty, "Another");
        assert_eq!(map.audio.as_deref(), Some(Path::new("audio.ogg")));
        assert_eq!(map.hash, format!("{:x}", md5::compute(data)));
        Ok(())
    }

    #[test]
    fn rejects_malformed_truncated_and_oversized_inputs() {
        for bytes in [
            b"".as_slice(),
            b"osu file format v",
            b"osu file format v14\n[Metadata]\nTitle:",
            b"osu file format v99\n[Metadata]\nTitle:unknown",
            b"osu file format v14\n[Metadata]\nTitle:\xff",
            b"osu file format v14\n[Metadata]\nTitle:bad\0name",
            b"osu file format v14\n[General]\nMode:4\n[Metadata]\nTitle:invalid",
            b"osu file format v14\n[General]\nMode:01\n[Metadata]\nTitle:invalid",
        ] {
            assert_eq!(
                parse(bytes).expect_err("malformed fixture").kind(),
                ErrorKind::InvalidData
            );
        }
        let large = format!(
            "osu file format v14\n[Metadata]\nTitle:{}",
            "a".repeat(MAX_FIELD_BYTES + 1)
        );
        assert!(parse(large.as_bytes()).is_err());
        assert_eq!(
            parse(&vec![0; MAX_MAP_BYTES + 1])
                .expect_err("oversized map")
                .kind(),
            ErrorKind::FileTooLarge
        );
    }

    #[test]
    fn invalid_references_never_become_asset_paths() -> io::Result<()> {
        for bad in [
            "",
            ".",
            "..",
            r"..\sibling",
            "folder/../x",
            "/abs",
            r"\\server\share",
            r"C:\song",
            "D:rel",
            "name:stream",
            "abc\0",
            "\"open",
            "a//b",
        ] {
            assert!(relative_asset(bad).is_none(), "accepted {bad:?}");
        }
        let bytes = b"osu file format v14\n[Metadata]\nTitle:Song\n[General]\nAudioFilename: ..\\private\n[Events]\n0,0,\"../private.jpg\",0,0";
        let parsed = parse(bytes)?;
        assert_eq!(parsed.title, "Song");
        assert!(parsed.audio.is_none());
        assert!(parsed.background.is_none());
        Ok(())
    }
}
