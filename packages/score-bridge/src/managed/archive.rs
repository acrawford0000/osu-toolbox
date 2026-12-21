//! Bounded, read-only access to assets in native .osk and .osz selections.

use super::Reply;
use std::{
    borrow::Cow,
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use zip::{HasZipMetadata, read::ZipFile};

pub(super) type Archive = zip::ZipArchive<ArchiveReader>;
const INVALID: &str = "This archive is damaged, encrypted or unsupported.";
const LARGE: &str = "This archive has too many files or exceeds the size limit.";

// zip can backtrack to earlier EOCD markers if parsing a directory fails.
// During metadata discovery, mask everything before the validated directory.
// Restore the file data before inspecting entry headers or decoding members.
pub(super) struct ArchiveReader {
    file: BufReader<File>,
    directory_start: u64,
    metadata_only: Arc<AtomicBool>,
}

impl Read for ArchiveReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.metadata_only.load(Ordering::Relaxed) {
            let position = self.file.stream_position()?;
            if position < self.directory_start {
                let masked = (self.directory_start - position).min(buffer.len() as u64) as usize;
                buffer[..masked].fill(0);
                self.file.seek_relative(masked as i64)?;
                return Ok(masked);
            }
        }
        self.file.read(buffer)
    }
}

impl Seek for ArchiveReader {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.file.seek(position)
    }
}

// The only valid EOCD ends at EOF after a u16-sized comment. Signatures
// inside ordinary file data don't matter. A signature in the trailing
// comment could cause zip to parse a different directory, so reject it.
fn end_position(file: &mut File, len: u64) -> Reply<u64> {
    const EOCD: u64 = 22;
    let start = len.saturating_sub(EOCD + u64::from(u16::MAX));
    let mut buffer = vec![0; (len - start) as usize];
    file.seek(SeekFrom::Start(start)).map_err(|_| INVALID)?;
    file.read_exact(&mut buffer).map_err(|_| INVALID)?;
    let finder = memchr::memmem::Finder::new(b"PK\x05\x06");
    let mut end = None;
    for offset in finder.find_iter(&buffer) {
        if end.is_some() {
            return Err(INVALID);
        }
        let Some(header) = buffer.get(offset..offset + EOCD as usize) else {
            continue;
        };
        let comment = usize::from(u16::from_le_bytes([header[20], header[21]]));
        let size = u32::from_le_bytes(header[12..16].try_into().map_err(|_| INVALID)?);
        let index = u32::from_le_bytes(header[16..20].try_into().map_err(|_| INVALID)?);
        let absolute = start + offset as u64;
        if offset + EOCD as usize + comment == buffer.len()
            && u64::from(index) + u64::from(size) == absolute
        {
            end = Some(absolute);
        }
    }
    end.ok_or(INVALID)
}

// Check fixed ZIP32 fields and all variable-length regions before zip builds
// its directory. There must be exactly count headers, filling the whole span.
fn headers(mut bytes: &[u8], count: usize, directory_start: u64) -> Reply<()> {
    for _ in 0..count {
        let (header, tail) = bytes.split_at_checked(46).ok_or(INVALID)?;
        let word = |i: usize| usize::from(u16::from_le_bytes([header[i], header[i + 1]]));
        let dword =
            |i: usize| u32::from_le_bytes([header[i], header[i + 1], header[i + 2], header[i + 3]]);
        let (name, extra, comment) = (word(28), word(30), word(32));
        let (compressed, expanded, local) = (dword(20), dword(24), dword(42));
        if !header.starts_with(b"PK\x01\x02")
            || word(34) != 0
            || word(8) & 1 != 0
            || !(1..=4096).contains(&name)
            || expanded == u32::MAX
            || u64::from(local) + 30 + u64::from(compressed) > directory_start
        {
            return Err(INVALID);
        }
        // All three lengths are u16 and the containing directory is capped.
        let (fields, rest) = tail
            .split_at_checked(name + extra + comment)
            .ok_or(INVALID)?;
        let mut tags = &fields[name..name + extra];
        while !tags.is_empty() {
            let (tag, data) = tags.split_at_checked(4).ok_or(INVALID)?;
            if tag[..2] == [1, 0] {
                return Err(INVALID); // ZIP64 extended information
            }
            let size = usize::from(u16::from_le_bytes([tag[2], tag[3]]));
            tags = data.get(size..).ok_or(INVALID)?;
        }
        bytes = rest;
    }
    bytes.is_empty().then_some(()).ok_or(INVALID)
}

fn directory(file: &mut File, limit: u64, entries: usize) -> Reply<(usize, u64)> {
    let len = file.metadata().map_err(|_| INVALID)?.len();
    if len > limit {
        return Err(LARGE);
    }
    let position = end_position(file, len)?;
    if let Some(locator) = position.checked_sub(20) {
        file.seek(SeekFrom::Start(locator)).map_err(|_| INVALID)?;
        let mut signature = [0; 4];
        file.read_exact(&mut signature).map_err(|_| INVALID)?;
        if signature == *b"PK\x06\x07" {
            return Err(INVALID);
        }
    }
    file.seek(SeekFrom::Start(position)).map_err(|_| INVALID)?;
    let mut end = [0; 22];
    file.read_exact(&mut end).map_err(|_| INVALID)?;
    if !end.starts_with(b"PK\x05\x06") || end[4..8] != [0; 4] || end[8..10] != end[10..12] {
        return Err(INVALID);
    }
    let count = usize::from(u16::from_le_bytes([end[10], end[11]]));
    let size = u32::from_le_bytes(end[12..16].try_into().map_err(|_| INVALID)?);
    let offset = u32::from_le_bytes(end[16..20].try_into().map_err(|_| INVALID)?);
    let comment = u64::from(u16::from_le_bytes([end[20], end[21]]));
    if position + 22 + comment != len || u64::from(offset) + u64::from(size) != position {
        return Err(INVALID);
    }
    if count > entries || count == usize::from(u16::MAX) || size > 8 << 20 {
        return Err(LARGE);
    }
    let start = u64::from(offset);
    file.seek(SeekFrom::Start(start)).map_err(|_| INVALID)?;
    let mut bytes = vec![0; size as usize];
    file.read_exact(&mut bytes).map_err(|_| INVALID)?;
    // A retry must not reinterpret a central-directory comment or extra
    // field as another EOCD. Member data is handled separately by the reader.
    if memchr::memmem::find(&bytes, b"PK\x05\x06").is_some() {
        return Err(INVALID);
    }
    headers(&bytes, count, start)?;
    Ok((count, start))
}

pub(super) fn open(path: &Path, limit: u64, entries: usize) -> Reply<Archive> {
    let file = osu_media::open_file(path).map_err(|_| "Could not open the selected archive.")?;
    open_file(file, limit, entries, false)
}

pub(super) fn open_skin(path: &Path, limit: u64, entries: usize) -> Reply<Archive> {
    let file = osu_media::open_file(path).map_err(|_| "Could not open the selected archive.")?;
    open_skin_file(file, limit, entries)
}

pub(super) fn open_skin_file(file: File, limit: u64, entries: usize) -> Reply<Archive> {
    open_file(file, limit, entries, true)
}

/// Stable .osk exports can use Windows-932 for filenames without the ZIP
/// UTF-8 flag. Respect explicit Unicode names before trying that fallback.
pub(super) fn skin_name<'a>(file: &'a ZipFile<'_, ArchiveReader>) -> Reply<Cow<'a, str>> {
    if file.get_metadata().is_utf8 {
        return std::str::from_utf8(file.name_raw())
            .map(Cow::Borrowed)
            .map_err(|_| INVALID);
    }
    if file.name_raw().is_ascii() {
        return Ok(Cow::Borrowed(file.name()));
    }
    Ok(encoding_rs::SHIFT_JIS
        .decode_without_bom_handling_and_without_replacement(file.name_raw())
        .unwrap_or_else(|| Cow::Borrowed(file.name())))
}

fn open_file(mut file: File, limit: u64, entries: usize, skin: bool) -> Reply<Archive> {
    let (count, start) = directory(&mut file, limit, entries)?;
    file.rewind().map_err(|_| INVALID)?;
    let metadata_only = Arc::new(AtomicBool::new(true));
    let mut archive = Archive::new(ArchiveReader {
        file: BufReader::new(file),
        directory_start: start,
        metadata_only: Arc::clone(&metadata_only),
    })
    .map_err(|_| INVALID)?;
    metadata_only.store(false, Ordering::Relaxed);
    if count != archive.len() || start != archive.central_directory_start() {
        return Err(INVALID);
    }
    for i in 0..count {
        let entry = archive.by_index_raw(i).map_err(|_| INVALID)?;
        let logical = if skin {
            skin_name(&entry)?
        } else {
            Cow::Borrowed(entry.name())
        };
        let name = logical.trim_end_matches(['/', '\\']);
        let enclosed = if skin {
            !name
                .split(['/', '\\'])
                .any(|part| matches!(part, "." | ".."))
        } else {
            entry.enclosed_name().is_some()
        };
        if entry
            .data_start()
            .checked_add(entry.compressed_size())
            .is_none_or(|end| end > start)
            || entry.is_symlink()
            || !enclosed
            || osu_media::relative_asset(name).is_none()
        {
            return Err("This archive contains an unsafe path or link.");
        }
    }
    Ok(archive)
}

// Callers also bound aggregate expansion across their selected entries.
pub(super) fn read(archive: &mut Archive, index: usize, limit: usize) -> Reply<Vec<u8>> {
    read_member(archive, index, limit, false)
}

pub(super) fn read_skin(archive: &mut Archive, index: usize, limit: usize) -> Reply<Vec<u8>> {
    read_member(archive, index, limit, true)
}

fn read_member(archive: &mut Archive, index: usize, limit: usize, skin: bool) -> Reply<Vec<u8>> {
    let file = archive.by_index(index).map_err(|_| INVALID)?;
    let regular = if skin {
        !skin_name(&file)?.ends_with(['/', '\\']) && !file.is_symlink()
    } else {
        file.is_file()
    };
    if !regular || file.size() > limit as u64 || file.compressed_size() > 64 << 20 {
        return Err(LARGE);
    }
    let declared = usize::try_from(file.size()).map_err(|_| LARGE)?;
    let mut bytes = Vec::with_capacity(declared);
    file.take(declared as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    if bytes.len() != declared {
        return Err(INVALID);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        io::{Cursor, Write},
    };

    #[test]
    fn rejects_competing_end_records_and_zip64_locators_before_parsing()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("fixture.osz");
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        writer.start_file(
            "0123456789abcdef.osu",
            zip::write::SimpleFileOptions::default(),
        )?;
        writer.write_all(b"sample")?;
        let bytes = writer.finish()?.into_inner();
        let mut changed = bytes.clone();
        let end = bytes.len() - 22;
        changed[end - 20..end - 16].copy_from_slice(b"PK\x06\x07");
        fs::write(&path, changed)?;
        assert!(directory(&mut File::open(&path)?, 1000, 10).is_err());

        // Prepending bytes invalidates the absolute directory offset.
        let mut double = vec![0; (128 << 10) - 2];
        double.extend_from_slice(b"PK\x05\x06");
        double.resize(256 << 10, 0);
        double.extend_from_slice(&bytes);
        fs::write(&path, &double)?;
        assert!(end_position(&mut File::open(&path)?, double.len() as u64).is_err());

        // A candidate in the EOCD comment would be seen by zip before the
        // verified EOCD. The archive is intentionally rejected.
        let mut ambiguous = bytes;
        let end = ambiguous.len() - 22;
        ambiguous[end + 20..end + 22].copy_from_slice(&4_u16.to_le_bytes());
        ambiguous.extend_from_slice(b"PK\x05\x06");
        fs::write(&path, &ambiguous)?;
        assert!(open(&path, 1000, 10).is_err());
        Ok(())
    }

    #[test]
    fn central_headers_must_exactly_fill_the_preflighted_directory() -> Reply<()> {
        let mut entry = [0u8; 47];
        entry[..4].copy_from_slice(b"PK\x01\x02");
        entry[28] = 1;
        entry[46] = b'a';
        headers(&entry, 1, 40)?;
        assert!(headers(&entry, 2, 40).is_err());
        assert!(headers(&entry, 0, 40).is_err());
        for index in [28, 30, 32, 34, 42] {
            let mut bad = entry;
            bad[index] = 255;
            assert!(headers(&bad, 1, 40).is_err());
        }
        Ok(())
    }

    #[test]
    fn limits_directory_and_member_sizes_and_rejects_unsafe_names()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("map.osz");
        for name in ["map.osu", "../hidden.osu", "C:\\private.osu"] {
            let mut writer = zip::ZipWriter::new(File::create(&path)?);
            writer.start_file(name, zip::write::SimpleFileOptions::default())?;
            writer.write_all(b"abcde")?;
            drop(writer.finish()?);
            assert!(open(&path, 1, 10).is_err());
            assert!(open(&path, 1000, 0).is_err());
            if name == "map.osu" {
                let mut archive = open(&path, 1000, 1)?;
                assert!(read(&mut archive, 0, 4).is_err());
                assert_eq!(read(&mut archive, 0, 5)?, b"abcde");
            } else {
                assert!(open(&path, 1000, 1).is_err());
            }
        }
        Ok(())
    }
}
