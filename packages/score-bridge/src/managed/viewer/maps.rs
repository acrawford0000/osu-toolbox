//! Session-only map grants. Recheck the revision before each map or media read.

use super::{MediaKind, Reply, archive, extension};
use std::path::{Path, PathBuf};

const MISMATCH: &str =
    "This file does not contain the exact beatmap revision recorded in the replay.";
const UNREADABLE: &str = "The selected beatmap is unavailable, damaged or too large.";
const MAX_ARCHIVE: u64 = 300 << 20;
const MAX_ENTRIES: usize = 10_000;
const MAX_MAPS: usize = 256;
const MAX_SEARCH_BYTES: usize = 64 << 20;
const COMPRESSED_LIMIT: &str =
    "The map search exceeds 64 MiB of compressed data. Locate the .osu file.";

#[derive(Clone)]
pub(super) struct Located {
    pub(super) hash: String,
    path: PathBuf,
    entry: Option<usize>,
}

impl Located {
    pub(super) fn choose(
        path: &Path,
        hash: &str,
        cancelled: impl Fn() -> bool,
    ) -> Reply<(Self, Vec<u8>)> {
        let parent = path
            .parent()
            .filter(|p| p.is_absolute())
            .ok_or(UNREADABLE)?;
        let path = osu_media::safe_file(parent, path).ok_or(UNREADABLE)?;
        let mut selected = Self {
            path,
            hash: hash.to_owned(),
            entry: None,
        };
        if extension(&selected.path, "osu") {
            let bytes = osu_media::read_map(&selected.path).map_err(|_| UNREADABLE)?;
            selected.check(&bytes)?;
            return Ok((selected, bytes));
        }
        if !extension(&selected.path, "osz") {
            return Err("Select an .osu or .osz file.");
        }
        let mut zip = archive::open(&selected.path, MAX_ARCHIVE, MAX_ENTRIES)?;
        let (index, bytes) = selected.find_map(&mut zip, MAX_SEARCH_BYTES, cancelled)?;
        selected.entry = Some(index);
        Ok((selected, bytes))
    }

    fn find_map(
        &self,
        zip: &mut archive::Archive,
        limit: usize,
        cancelled: impl Fn() -> bool,
    ) -> Reply<(usize, Vec<u8>)> {
        let mut remaining = limit;
        let mut compressed = limit as u64;
        let mut maps = 0;
        for index in 0..zip.len() {
            if cancelled() {
                return Err(super::CANCELLED);
            }
            let member = zip.by_index_raw(index).map_err(|_| UNREADABLE)?;
            if !member.is_file() || !extension(Path::new(member.name()), "osu") {
                continue;
            }
            compressed = compressed
                .checked_sub(member.compressed_size())
                .ok_or(COMPRESSED_LIMIT)?;
            drop(member);
            maps += 1;
            if maps > MAX_MAPS {
                return Err(
                    "Too many difficulties in this archive. Locate the matching .osu file.",
                );
            }
            let bytes = archive::read(zip, index, remaining.min(osu_media::MAX_MAP_BYTES))?;
            remaining -= bytes.len();
            if self.check(&bytes).is_ok() {
                return Ok((index, bytes));
            }
        }
        Err(MISMATCH)
    }

    fn check(&self, bytes: &[u8]) -> Reply<osu_media::Metadata> {
        let metadata = osu_media::parse(bytes).map_err(|_| UNREADABLE)?;
        if metadata.hash != self.hash {
            return Err(MISMATCH);
        }
        Ok(metadata)
    }

    // A selected path is never returned to the caller. If the map has been
    // replaced, do not read any newly referenced files from its directory.
    pub(super) fn read(&self, media: Option<MediaKind>) -> Reply<Vec<u8>> {
        let root = self
            .path
            .parent()
            .filter(|p| osu_media::pinned_directory(p))
            .ok_or(UNREADABLE)?;
        let (bytes, mut archive) = if let Some(index) = self.entry {
            let mut zip = archive::open(&self.path, MAX_ARCHIVE, MAX_ENTRIES)?;
            let bytes = archive::read(&mut zip, index, osu_media::MAX_MAP_BYTES)?;
            (bytes, Some((zip, index)))
        } else {
            let (bytes, _) =
                osu_media::read_indexed_map(root, &self.path).map_err(|_| UNREADABLE)?;
            (bytes, None)
        };
        let metadata = self.check(&bytes)?;
        let Some(kind) = media else { return Ok(bytes) };
        drop(bytes);
        let (relative, limit) = match kind {
            MediaKind::Audio => (metadata.audio, score_engine::MAX_TRACK_BYTES),
            MediaKind::Background => (metadata.background, 3 << 20),
        };
        let Some(asset) = relative else {
            return Ok(Vec::new());
        };
        if let Some((zip, index)) = archive.as_mut() {
            let map = zip.by_index_raw(*index).map_err(|_| UNREADABLE)?;
            let name = osu_media::relative_asset(map.name()).ok_or(UNREADABLE)?;
            drop(map);
            let target = name.parent().ok_or(UNREADABLE)?.join(asset);
            let Some(found) = media_index(zip, &target)? else {
                return Ok(Vec::new());
            };
            return archive::read(zip, found, limit);
        }
        let Some(path) = osu_media::safe_file(root, &asset) else {
            return Ok(Vec::new());
        };
        osu_media::read_file(&path, limit)
            .map_err(|_| "The selected media is missing or too large.")
    }
}

fn media_index(zip: &archive::Archive, target: &Path) -> Reply<Option<usize>> {
    let mut matches = zip.file_names().enumerate().filter_map(|(index, name)| {
        let path = osu_media::relative_asset(name)?;
        path.as_os_str()
            .eq_ignore_ascii_case(target.as_os_str())
            .then_some(index)
    });
    let index = matches.next();
    if matches.next().is_some() {
        return Err("This archive has conflicting media names.");
    }
    Ok(index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Write};

    const MAP: &[u8] = b"osu file format v14\n[General]\nAudioFilename: song.wav\n[Metadata]\nTitle: Test\n[Events]\n0,0,\"../outside.png\",0,0";
    const AUDIO: &[u8] = b"RIFF....WAVErecording";

    #[test]
    fn loose_map_requires_exact_bytes_and_confines_media() -> Result<(), Box<dyn std::error::Error>>
    {
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("set");
        fs::create_dir(&root)?;
        let path = root.join("test.osu");
        fs::write(&path, MAP)?;
        fs::write(root.join("song.wav"), AUDIO)?;
        fs::write(temp.path().join("outside.png"), b"private")?;
        assert!(Located::choose(&path, "00000000000000000000000000000000", || false).is_err());
        let (grant, bytes) = Located::choose(&path, &osu_media::parse(MAP)?.hash, || false)?;
        assert_eq!(bytes, MAP);
        assert_eq!(grant.read(Some(MediaKind::Audio))?, AUDIO);
        assert!(grant.read(Some(MediaKind::Background))?.is_empty());
        fs::write(path, [MAP, b"\n"].concat())?;
        assert_eq!(grant.read(Some(MediaKind::Audio)), Err(MISMATCH));
        Ok(())
    }

    #[test]
    fn archive_charges_compressed_work_even_when_output_is_tiny()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("tiny.osz");
        let mut writer = zip::ZipWriter::new(fs::File::create(&path)?);
        for name in ["one.osu", "two.osu"] {
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            writer.start_file(name, options)?;
            writer.write_all(b"x")?;
        }
        drop(writer.finish()?);
        let mut zip = archive::open(&path, MAX_ARCHIVE, MAX_ENTRIES)?;
        let limit = usize::try_from(zip.by_index_raw(0)?.compressed_size())?;
        assert!(limit >= 2);
        let map = Located {
            hash: "0".repeat(32),
            path,
            entry: None,
        };
        assert_eq!(
            map.find_map(&mut zip, limit, || false),
            Err(COMPRESSED_LIMIT)
        );
        Ok(())
    }

    #[test]
    fn archive_uses_only_matching_difficulty_and_sibling_media()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("set.osz");
        let mut writer = zip::ZipWriter::new(fs::File::create(&path)?);
        for (name, bytes) in [
            ("bad.osu", b"invalid".as_slice()),
            ("song.wav", b"wrong"),
            ("Set/Test.OSU", MAP),
            ("Set/Song.wav", AUDIO),
        ] {
            writer.start_file(name, zip::write::SimpleFileOptions::default())?;
            writer.write_all(bytes)?;
        }
        drop(writer.finish()?);
        let hash = osu_media::parse(MAP)?.hash;
        assert!(Located::choose(&path, &hash, || true).is_err());
        let (grant, bytes) = Located::choose(&path, &hash, || false)?;
        assert_eq!(bytes, MAP);
        assert_eq!(grant.read(None)?, MAP);
        assert_eq!(grant.read(Some(MediaKind::Audio))?, AUDIO);
        assert_eq!(fs::read_dir(temp.path())?.count(), 1);
        Ok(())
    }
}
